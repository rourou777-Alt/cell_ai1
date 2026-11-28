//! Appels à Ollama : génération en flux, cache disque, JSON robuste, recherche web à la demande.

use crate::{search, util};
use anyhow::{bail, Context, Result};
use serde::de::DeserializeOwned;
use serde_json::json;
use std::collections::HashSet;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

const MODELE_PAR_DEFAUT: &str = "qwen2.5-coder:7b";
const URL_GENERATION: &str = "http://localhost:11434/api/generate";
const URL_MODELES: &str = "http://localhost:11434/api/tags";
/// Limite les attentes sur chaque appel au modèle; les appels à la compilation restent distincts.
const DELAI_MAX_SECONDES: u64 = 300;
const DELAI_ETIQUETTES_SECONDES: u64 = 10;
/// Sans `num_ctx`, Ollama tronque silencieusement les longs prompts.
const TAILLE_CONTEXTE: u32 = 8192;
const MAX_TOKENS_REPONSE: i32 = 6144;
const PENALITE_REPETITION: f64 = 1.1;
const DUREE_MAINTIEN: &str = "30m";
const TEMPERATURE_CODE: f64 = 0.2;
const TEMPERATURE_CREATIVE: f64 = 0.9;
const TEMPERATURE_MAX: f64 = 1.0;
const PAS_TEMPERATURE_ESSAI: f64 = 0.15;
const SEUIL_CACHE_TEMPERATURE: f64 = 0.3;
const MORCEAUX_PAR_POINT: usize = 40;
const MODULO_GRAINE: u64 = 2_147_483_647;
const PREFIXE_RECHERCHE: &str = "RECHERCHE:";
const MAX_LIGNES_REQUETE_RECHERCHE: usize = 3;
const BALISE_CODE: &str = "```";
const REFLEXION_OUVRANTE: &str = "<think>";
const REFLEXION_FERMANTE: &str = "</think>";
const MAX_RESULTATS_RECHERCHE: usize = 4;
const CARACTERES_RECHERCHE: usize = 1800;

const CONSIGNE_RECHERCHE: &str = "OPTION : si une information précise sur l'API Rust/Bevy 0.19 te manque, réponds UNIQUEMENT \
par une ligne `RECHERCHE: <requête courte en anglais>` (exemple : `RECHERCHE: Bevy 0.19 Camera2d Sprite from_color`). \
Tu recevras des résultats web puis tu pourras répondre. Sinon, réponds directement au format demandé.";

struct Configuration {
    modele: String,
    dossier_cache: Option<PathBuf>,
}

static CONFIGURATION: OnceLock<Configuration> = OnceLock::new();

/// Fixe le modèle local et le dossier de cache disque. À appeler une fois.
pub fn configurer(modele: Option<String>, dossier_cache: Option<PathBuf>) {
    let _ = CONFIGURATION.set(Configuration {
        modele: modele.unwrap_or_else(|| MODELE_PAR_DEFAUT.to_string()),
        dossier_cache,
    });
}

/// Nom du modèle Ollama utilisé pour cette session.
pub fn modele_utilise() -> &'static str {
    CONFIGURATION
        .get()
        .map(|c| c.modele.as_str())
        .unwrap_or(MODELE_PAR_DEFAUT)
}

/// Réglages d'un appel au modèle.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub temperature: f64,
    pub graine: Option<u64>,
    pub cache: bool,
    pub taille_contexte: u32,
}

impl Options {
    /// Génération de code : peu de hasard, résultat mis en cache.
    pub const CODE: Options = Options {
        temperature: TEMPERATURE_CODE,
        graine: None,
        cache: true,
        taille_contexte: TAILLE_CONTEXTE,
    };
    /// Génération d'idées : beaucoup de hasard, jamais de cache.
    pub const CREATIVE: Options = Options {
        temperature: TEMPERATURE_CREATIVE,
        graine: None,
        cache: false,
        taille_contexte: TAILLE_CONTEXTE,
    };

    /// Même réglages avec une autre température (bornée à 1.0).
    pub fn avec_temperature(mut self, temperature: f64) -> Self {
        self.temperature = temperature.clamp(0.0, TEMPERATURE_MAX);
        self
    }

    /// Même réglages avec une graine précise pour l'échantillonnage.
    pub fn avec_graine(mut self, graine: u64) -> Self {
        self.graine = Some(graine);
        self
    }

    /// Même réglages sans lecture ni écriture du cache.
    pub fn sans_cache(mut self) -> Self {
        self.cache = false;
        self
    }

    /// Augmente la fenêtre de contexte pour les prompts qui incluent du code source.
    pub fn avec_taille_contexte(mut self, taille_contexte: u32) -> Self {
        self.taille_contexte = taille_contexte.max(TAILLE_CONTEXTE);
        self
    }
}

/// Interroge Ollama (cache compris) et renvoie le texte complet de la réponse.
pub fn demander_avec(prompt: &str, options: Options) -> Result<String> {
    let cache_actif = options.cache && options.temperature <= SEUIL_CACHE_TEMPERATURE;
    let fichier_cache = if cache_actif {
        chemin_cache(prompt, options)
    } else {
        None
    };

    if let Some(chemin) = &fichier_cache {
        if let Ok(reponse) = fs::read_to_string(chemin) {
            println!("  (réponse du cache)");
            return Ok(reponse);
        }
    }

    let reponse = generer_en_flux(prompt, options)?;
    if let Some(chemin) = fichier_cache {
        // Le cache est facultatif : une erreur d'écriture ne doit pas interrompre la génération.
        let _ = util::ecrire_atomique(&chemin, &reponse);
    }
    Ok(reponse)
}

/// Comme `demander_avec`, mais le modèle peut réclamer des recherches DuckDuckGo en répondant
/// `RECHERCHE: <requête>` ; les résultats lui sont renvoyés puis il répond (au plus `max_recherches`).
pub fn demander_avec_recherche(
    prompt: &str,
    options: Options,
    max_recherches: usize,
) -> Result<String> {
    if max_recherches == 0 {
        return demander_avec(prompt, options);
    }

    let mut prompt_courant = format!("{prompt}\n\n{CONSIGNE_RECHERCHE}");
    let mut deja_faites: HashSet<String> = HashSet::new();
    let mut recherches_effectuees = 0;

    for _ in 0..max_recherches + 2 {
        let reponse = demander_avec(&prompt_courant, options)?;
        let Some(requete) = extraire_requete(&reponse) else {
            return Ok(reponse);
        };

        let autorisee =
            recherches_effectuees < max_recherches && deja_faites.insert(requete.to_lowercase());
        if autorisee {
            println!("  recherche web demandée par le modèle : {requete}");
            recherches_effectuees += 1;
            match search::recherche_enrichie(&requete, MAX_RESULTATS_RECHERCHE, CARACTERES_RECHERCHE) {
                Ok(resultats) if !resultats.is_empty() => prompt_courant.push_str(&format!(
                    "\n\nRÉSULTATS DE LA RECHERCHE « {requete} » :\n{resultats}\n\nUtilise ces informations puis réponds maintenant au format demandé.\n"
                )),
                Ok(_) => prompt_courant.push_str("\n\nLa recherche n'a rien trouvé. Réponds maintenant au format demandé.\n"),
                Err(erreur) => prompt_courant.push_str(&format!(
                    "\n\nLa recherche a échoué ({erreur}). Réponds maintenant au format demandé.\n"
                )),
            }
        } else {
            prompt_courant.push_str("\n\nAucune recherche supplémentaire n'est possible. Réponds maintenant directement, sans ligne RECHERCHE.\n");
        }
    }
    bail!("le modèle continue de réclamer des recherches sans répondre")
}

/// Demande une réponse JSON et la désérialise ; réessaie avec plus de hasard si elle est invalide.
pub fn demander_json<T: DeserializeOwned>(
    prompt: &str,
    options: Options,
    max_essais: usize,
    max_recherches: usize,
) -> Result<T> {
    let mut derniere_erreur = String::from("aucun essai");
    for essai in 0..max_essais {
        // Pas de cache : une réponse invalide mise en cache serait rejouée à l'identique.
        let options_essai = options
            .sans_cache()
            .avec_temperature(options.temperature + PAS_TEMPERATURE_ESSAI * essai as f64);
        let reponse = demander_avec_recherche(prompt, options_essai, max_recherches)?;
        let analyse = extraire_json(&reponse)
            .context("aucun JSON dans la réponse")
            .and_then(|json| serde_json::from_str::<T>(json).map_err(anyhow::Error::from));
        match analyse {
            Ok(valeur) => return Ok(valeur),
            Err(erreur) => {
                eprintln!(
                    "  JSON invalide (essai {}/{max_essais}) : {erreur}",
                    essai + 1
                );
                derniere_erreur = erreur.to_string();
            }
        }
    }
    bail!("réponse JSON inexploitable après {max_essais} essais : {derniere_erreur}")
}

/// Liste les modèles déjà téléchargés dans Ollama (sert aussi à vérifier qu'il tourne).
pub fn lister_modeles() -> Result<Vec<String>> {
    let reponse: serde_json::Value = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(DELAI_ETIQUETTES_SECONDES))
        .build()?
        .get(URL_MODELES)
        .send()
        .context("Ollama injoignable sur localhost:11434 (est-il lancé ?)")?
        .json()
        .context("réponse Ollama illisible")?;

    Ok(reponse["models"]
        .as_array()
        .map(|modeles| {
            modeles
                .iter()
                .filter_map(|modele| modele["name"].as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default())
}

/// Retire les balises ``` et les blocs de réflexion qui entourent souvent le code des modèles.
pub fn extraire_code(reponse: &str) -> String {
    let reponse = retirer_reflexion(reponse);
    if let Some(debut_balise) = reponse.find(BALISE_CODE) {
        let apres_balise = &reponse[debut_balise + BALISE_CODE.len()..];
        // Saute le nom du langage (ex. « gdscript ») jusqu'à la fin de la ligne.
        let contenu = match apres_balise.find('\n') {
            Some(fin_ligne) => &apres_balise[fin_ligne + 1..],
            None => apres_balise,
        };
        let contenu = match contenu.find(BALISE_CODE) {
            Some(fin) => &contenu[..fin],
            None => contenu,
        };
        return contenu.trim().to_string();
    }
    reponse.trim().to_string()
}

/// Isole le premier objet ou tableau JSON d'une réponse (du premier `{`/`[` au dernier `}`/`]`).
pub fn extraire_json(reponse: &str) -> Option<&str> {
    let debut = reponse.find(['{', '['])?;
    let fermant = if reponse[debut..].starts_with('{') {
        '}'
    } else {
        ']'
    };
    let fin = reponse.rfind(fermant)?;
    (fin > debut).then(|| &reponse[debut..=fin])
}

fn extraire_requete(reponse: &str) -> Option<String> {
    let texte = reponse.trim();
    if texte.lines().count() > MAX_LIGNES_REQUETE_RECHERCHE {
        return None;
    }
    let premiere_ligne = texte
        .lines()
        .map(str::trim)
        .find(|ligne| !ligne.is_empty())?;
    let debut = premiere_ligne.get(..PREFIXE_RECHERCHE.len())?;
    if !debut.eq_ignore_ascii_case(PREFIXE_RECHERCHE) {
        return None;
    }
    let requete = premiere_ligne[PREFIXE_RECHERCHE.len()..]
        .trim()
        .trim_matches(|c| c == '`' || c == '"');
    (!requete.is_empty()).then(|| requete.to_string())
}

fn retirer_reflexion(texte: &str) -> String {
    let mut resultat = String::new();
    let mut reste = texte;
    while let Some(debut) = reste.find(REFLEXION_OUVRANTE) {
        resultat.push_str(&reste[..debut]);
        match reste[debut..].find(REFLEXION_FERMANTE) {
            Some(fin) => reste = &reste[debut + fin + REFLEXION_FERMANTE.len()..],
            // Bloc jamais refermé (réponse coupée) : tout le reste est de la réflexion.
            None => return resultat,
        }
    }
    resultat.push_str(reste);
    resultat
}

fn chemin_cache(prompt: &str, options: Options) -> Option<PathBuf> {
    let dossier = CONFIGURATION.get()?.dossier_cache.as_ref()?;
    let cle = format!(
        "{}|{}|{:?}|{}|{}|{prompt}",
        modele_utilise(),
        options.temperature.to_bits(),
        options.graine,
        MAX_TOKENS_REPONSE,
        options.taille_contexte
    );
    Some(dossier.join(format!("{:016x}.txt", util::empreinte(&cle))))
}

fn generer_en_flux(prompt: &str, options: Options) -> Result<String> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(DELAI_MAX_SECONDES))
        .build()?;

    let mut corps = json!({
        "model": modele_utilise(),
        "prompt": prompt,
        "stream": true,
        "keep_alive": DUREE_MAINTIEN,
        "options": {
            "temperature": options.temperature,
            "num_ctx": options.taille_contexte,
            "num_predict": MAX_TOKENS_REPONSE,
            "repeat_penalty": PENALITE_REPETITION
        }
    });
    if let Some(graine) = options.graine {
        corps["options"]["seed"] = json!(graine % MODULO_GRAINE);
    }

    let reponse = client
        .post(URL_GENERATION)
        .json(&corps)
        .send()
        .context("Ollama injoignable sur localhost:11434 (est-il lancé ?)")?;
    if !reponse.status().is_success() {
        let statut = reponse.status();
        let detail = reponse.text().unwrap_or_default();
        bail!("Ollama a répondu {statut} : {detail}");
    }

    let mut texte = String::new();
    let mut morceaux = 0usize;
    for ligne in BufReader::new(reponse).lines() {
        let ligne = ligne.context("flux Ollama interrompu")?;
        if ligne.trim().is_empty() {
            continue;
        }
        let valeur: serde_json::Value =
            serde_json::from_str(&ligne).context("ligne Ollama illisible")?;
        if let Some(erreur) = valeur["error"].as_str() {
            bail!("Ollama a renvoyé une erreur : {erreur}");
        }
        if let Some(morceau) = valeur["response"].as_str() {
            texte.push_str(morceau);
            morceaux += 1;
            if morceaux.is_multiple_of(MORCEAUX_PAR_POINT) {
                eprint!(".");
                let _ = std::io::stderr().flush();
            }
        }
        if valeur["done"].as_bool().unwrap_or(false) {
            break;
        }
    }
    if morceaux >= MORCEAUX_PAR_POINT {
        eprintln!();
    }

    let texte = retirer_reflexion(&texte);
    if texte.trim().is_empty() {
        bail!("le modèle a renvoyé une réponse vide");
    }
    Ok(texte)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extraire_code_retire_les_balises() {
        assert_eq!(
            extraire_code("Voici :\n```gdscript\nextends Node\n```\nFin"),
            "extends Node"
        );
        assert_eq!(extraire_code("  extends Node  "), "extends Node");
    }

    #[test]
    fn extraire_code_retire_la_reflexion() {
        assert_eq!(
            extraire_code("<think>hmm</think>extends Node"),
            "extends Node"
        );
        assert_eq!(
            extraire_code("extends Node<think>jamais fermé"),
            "extends Node"
        );
    }

    #[test]
    fn extraire_json_trouve_objets_et_tableaux() {
        assert_eq!(extraire_json("texte {\"a\": 1} fin"), Some("{\"a\": 1}"));
        assert_eq!(extraire_json("x [1, 2] y"), Some("[1, 2]"));
        assert_eq!(extraire_json("rien"), None);
    }

    #[test]
    fn extraire_requete_detecte_la_demande_de_recherche() {
        assert_eq!(
            extraire_requete("RECHERCHE: godot 4 Timer"),
            Some("godot 4 Timer".to_string())
        );
        assert_eq!(extraire_requete("recherche: `x`"), Some("x".to_string()));
        assert_eq!(
            extraire_requete("extends Node\nfunc a():\n    pass\n# RECHERCHE: x"),
            None
        );
        assert_eq!(extraire_requete("é"), None);
    }

    #[test]
    fn options_bornent_la_temperature() {
        assert_eq!(
            Options::CODE.avec_temperature(5.0).temperature,
            TEMPERATURE_MAX
        );
        assert!(!Options::CODE.sans_cache().cache);
        assert_eq!(Options::CODE.avec_graine(7).graine, Some(7));
        assert_eq!(
            Options::CODE.avec_taille_contexte(12_288).taille_contexte,
            12_288
        );
        assert_eq!(
            Options::CODE.avec_taille_contexte(1024).taille_contexte,
            TAILLE_CONTEXTE
        );
    }
}
