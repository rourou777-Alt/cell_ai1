//! Génération, compilation et lancement explicite de jeux Rust/Bevy.

use crate::{
    assets::OnlineAssets,
    bevy_builder, bevy_verify,
    concept::{self, Concept},
    llm::{self, Options},
    memoire::Memoire,
    search, util,
};
use anyhow::{bail, Context, Result};
use std::fs;
use std::path::Path;
use std::time::Instant;

const PREFIXE_REQUETE_WEB: &str = "Rust Bevy 0.19 2D game design";
const MAX_RESULTATS_WEB: usize = 4;
const MAX_CONTEXTE_WEB: usize = 2000;
const MAX_TOURS_CORRECTION: usize = 2;
const TAILLE_CONTEXTE_GENERATION: u32 = 8192;

pub struct OptionsGeneration<'a> {
    pub description: &'a str,
    pub sortie: &'a Path,
    pub utiliser_web: bool,
    pub lancer: bool,
    pub valider_avec_godot: bool,
    pub sortie_godot: &'a Path,
    pub godot_bin: Option<&'a Path>,
}

pub fn construire(options: OptionsGeneration<'_>, mut memoire: Memoire) -> Result<()> {
    let OptionsGeneration {
        description,
        sortie,
        utiliser_web,
        lancer,
        valider_avec_godot,
        sortie_godot,
        godot_bin,
    } = options;
    bevy_builder::verifier_manifeste(sortie)?;
    let debut = Instant::now();
    let debut_recherche = Instant::now();
    let (contexte_web, medias) = std::thread::scope(|scope| {
        let recherche_web = scope.spawn(|| {
            if utiliser_web {
                chercher_contexte(description)
            } else {
                String::new()
            }
        });
        let recherche_medias = scope.spawn(|| OnlineAssets::chercher(description));
        let contexte_web = recherche_web
            .join()
            .map_err(|_| anyhow::anyhow!("recherche documentaire interrompue"))?;
        let medias = recherche_medias
            .join()
            .map_err(|_| anyhow::anyhow!("recherche de médias interrompue"))??;
        Ok::<_, anyhow::Error>((contexte_web, medias))
    })?;
    println!(
        "Recherche documentaire et médias terminée en {:.1}s.",
        debut_recherche.elapsed().as_secs_f64()
    );
    if utiliser_web && !contexte_web.is_empty() {
        memoire.stats.recherches_web = memoire.stats.recherches_web.saturating_add(1);
    }
    medias.ecrire_dans(sortie)?;
    println!(
        "Médias téléchargés dans {}",
        sortie.join("assets").display()
    );
    let mut hasard = util::Hasard::new(util::maintenant_nanos());
    let jeu = concept::creer_concept(description, &contexte_web, &mut hasard, true);
    println!("Concept Bevy : {}", jeu.resume());

    let debut_bevy = Instant::now();
    let resultat = construire_projet(
        description,
        sortie,
        &jeu,
        &contexte_web,
        &medias,
        &mut memoire,
    );
    println!(
        "Génération et validation Bevy : {:.1}s.",
        debut_bevy.elapsed().as_secs_f64()
    );
    let jeu_valide = resultat.is_ok();
    memoire.stats.jeux_generes = memoire.stats.jeux_generes.saturating_add(1);
    if jeu_valide {
        memoire.stats.jeux_reussis = memoire.stats.jeux_reussis.saturating_add(1);
    }
    let code_bevy = if resultat.is_ok() {
        let code = fs::read_to_string(util::destination_sortie(sortie, "src/main.rs")?)?;
        Some(code)
    } else {
        None
    };
    if jeu_valide {
        let (image_info, audio_info) = medias.infos();
        let date = util::date_iso();
        memoire.enregistrer_medias(description, image_info, audio_info, &date);
    }
    memoire.stats.duree_totale_secondes = memoire
        .stats
        .duree_totale_secondes
        .saturating_add(debut.elapsed().as_secs());
    let sauvegarde = memoire.sauvegarder();
    if let Err(erreur_generation) = resultat {
        return match sauvegarde {
            Ok(()) => Err(erreur_generation),
            Err(erreur_sauvegarde) => Err(erreur_generation
                .context(format!("échec de sauvegarde mémoire : {erreur_sauvegarde}"))),
        };
    }
    sauvegarde?;

    println!("{}", memoire.rapport());
    if valider_avec_godot {
        let source_bevy = code_bevy
            .as_deref()
            .context("le code Bevy compilé est requis pour son portage vers Godot")?;
        crate::godot::generer_et_verifier(
            description,
            &jeu,
            source_bevy,
            &medias,
            sortie_godot,
            godot_bin,
        )?;
    }
    if lancer {
        eprintln!("Le jeu Rust généré va être exécuté. Ferme sa fenêtre pour revenir au terminal.");
        bevy_verify::lancer(sortie)?;
    } else {
        println!(
            "Projet Bevy compilé dans {}. Lance-le avec `cargo run` dans ce dossier.",
            sortie.display()
        );
    }
    Ok(())
}

fn construire_projet(
    description: &str,
    sortie: &Path,
    jeu: &Concept,
    contexte_web: &str,
    medias: &OnlineAssets,
    memoire: &mut Memoire,
) -> Result<()> {
    let prompt = bevy_builder::prompt_jeu(description, jeu, contexte_web, medias);
    let options = Options::CODE.avec_taille_contexte(TAILLE_CONTEXTE_GENERATION);
    let reponse = match llm::demander_avec(&prompt, options.sans_cache()) {
        Ok(reponse) => reponse,
        Err(erreur) => {
            return Err(erreur).context("génération IA indisponible");
        }
    };
    let mut code = llm::extraire_code(&reponse);
    bevy_builder::ecrire_projet(sortie, &code)?;

    let mut corrections_en_attente: Vec<(String, String, String, String)> = Vec::new();
    for tour in 0..=MAX_TOURS_CORRECTION {
        let source = fs::read_to_string(util::destination_sortie(sortie, "src/main.rs")?)?;
        let erreurs_preliminaires = [
            bevy_verify::verifier_medias(sortie, medias)?,
            bevy_verify::verifier_gameplay(&source, description),
            bevy_verify::verifier_api(sortie)?,
        ]
        .into_iter()
        .filter(|erreur| !erreur.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n");
        let erreurs_cargo = if erreurs_preliminaires.is_empty() {
            bevy_verify::verifier_avec_cargo(sortie)?
        } else {
            erreurs_preliminaires
        };
        let erreurs = if erreurs_cargo.trim().is_empty() {
            println!("cargo check réussi (tour {tour}); test de lancement...");
            bevy_verify::verifier_runtime(sortie)?
        } else {
            erreurs_cargo
        };
        if erreurs.trim().is_empty() {
            println!("cargo check et test runtime réussis (tour {tour}).");
            for (cle, message, avant, apres) in corrections_en_attente {
                memoire.enregistrer_lecon(&cle, &message, &avant, &apres);
                memoire.stats.corrections_acceptees =
                    memoire.stats.corrections_acceptees.saturating_add(1);
            }
            return Ok(());
        }
        if tour == MAX_TOURS_CORRECTION {
            memoire.stats.corrections_refusees = memoire
                .stats
                .corrections_refusees
                .saturating_add(corrections_en_attente.len() as u64);
            bail!("le code généré échoue après {MAX_TOURS_CORRECTION} corrections :\n{erreurs}");
        }

        println!(
            "Erreur de vérification, correction {}/{}...",
            tour + 1,
            MAX_TOURS_CORRECTION
        );
        let cle = cle_erreur(&erreurs);
        let lecons = memoire.lecons_pour(std::slice::from_ref(&cle), 2);
        let consigne =
            bevy_builder::prompt_correction(description, jeu, &erreurs, &code, medias, &lecons);
        let options_correction = options.avec_temperature(0.1).sans_cache();
        let reponse = match llm::demander_avec(&consigne, options_correction) {
            Ok(reponse) => reponse,
            Err(erreur) => {
                return Err(erreur).context("correction IA indisponible");
            }
        };
        let code_corrige = llm::extraire_code(&reponse);
        let (avant, apres) = util::diff_court(&code, &code_corrige, 8);
        corrections_en_attente.push((cle, erreurs, avant, apres));
        code = code_corrige;
        bevy_builder::ecrire_projet(sortie, &code)
            .context("écriture de la correction Rust échouée")?;
    }
    unreachable!("la boucle retourne un résultat à chaque tour")
}

fn cle_erreur(erreurs: &str) -> String {
    let termes = util::mots_cles(erreurs)
        .into_iter()
        .filter(|terme| {
            !matches!(
                terme.as_str(),
                "error"
                    | "warning"
                    | "couldnt"
                    | "cannot"
                    | "found"
                    | "find"
                    | "scope"
                    | "method"
                    | "struct"
                    | "variant"
                    | "union"
                    | "type"
                    | "argument"
                    | "arguments"
                    | "supplied"
                    | "named"
                    | "this"
                    | "function"
            )
        })
        .take(8)
        .collect::<Vec<_>>();
    if termes.is_empty() {
        "erreur compilation rust".to_string()
    } else {
        termes.join(" ")
    }
}

fn chercher_contexte(description: &str) -> String {
    println!("Recherche web DuckDuckGo...");
    let requete = format!("{PREFIXE_REQUETE_WEB} {}", util::tronquer(description, 240));
    match search::contexte_web(&requete, MAX_RESULTATS_WEB, MAX_CONTEXTE_WEB) {
        Ok(contexte) => contexte,
        Err(erreur) => {
            eprintln!("Recherche web ignorée : {erreur}");
            String::new()
        }
    }
}
