//! Utilitaires partagés : empreintes, noms, hasard reproductible, gabarits, écriture atomique.

use anyhow::{Context, Result};
use serde::{Deserialize, Deserializer};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const FNV_DEPART: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_MULTIPLICATEUR: u64 = 0x0000_0100_0000_01b3;
const LONGUEUR_MIN_MOT_CLE: usize = 4;
const LONGUEUR_MAX_CLE_GABARIT: usize = 24;
const SPLITMIX_INCREMENT: u64 = 0x9E37_79B9_7F4A_7C15;
const SPLITMIX_MULTIPLICATEUR_1: u64 = 0xBF58_476D_1CE4_E5B9;
const SPLITMIX_MULTIPLICATEUR_2: u64 = 0x94D0_49BB_1331_11EB;
const XORSHIFT_MULTIPLICATEUR: u64 = 0x2545_F491_4F6C_DD1D;
static COMPTEUR_TEMPORAIRE: AtomicU64 = AtomicU64::new(0);

/// Empreinte FNV-1a 64 bits : stable d'une exécution à l'autre (sert de clé de cache).
pub fn empreinte(texte: &str) -> u64 {
    texte.bytes().fold(FNV_DEPART, |hachage, octet| {
        (hachage ^ u64::from(octet)).wrapping_mul(FNV_MULTIPLICATEUR)
    })
}

/// Garde au plus `max_caracteres` caractères (et non octets) du texte.
pub fn tronquer(texte: &str, max_caracteres: usize) -> String {
    texte.chars().take(max_caracteres).collect()
}

/// Mots significatifs (minuscules, 4 lettres ou plus, sans doublon) d'un texte.
pub fn mots_cles(texte: &str) -> Vec<String> {
    let mut mots: Vec<String> = Vec::new();
    for mot in texte.split(|c: char| !c.is_alphanumeric()) {
        let mot = mot.to_lowercase();
        if mot.chars().count() >= LONGUEUR_MIN_MOT_CLE && !mots.contains(&mot) {
            mots.push(mot);
        }
    }
    mots
}

/// Similarité de Jaccard entre deux ensembles de mots (0.0 à 1.0).
pub fn similarite(a: &[String], b: &[String]) -> f64 {
    let communs = a.iter().filter(|mot| b.contains(mot)).count();
    let union = a.len() + b.len() - communs;
    if union == 0 {
        0.0
    } else {
        communs as f64 / union as f64
    }
}

/// Nombre de nanosecondes depuis l'époque Unix (graine par défaut).
pub fn maintenant_nanos() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duree| duree.as_nanos() as u64)
        .unwrap_or(1)
}

/// Date UTC au format ISO 8601 (YYYY-MM-DD).
pub fn date_iso() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (annee, mois, jour) = jours_vers_date(secs / 86400);
    format!("{annee:04}-{mois:02}-{jour:02}")
}

/// Convertit un nombre de jours depuis 1970-01-01 en (année, mois, jour) grégororien.
fn jours_vers_date(jours: u64) -> (u64, u64, u64) {
    let mut annee = 1970u64;
    let mut reste = jours;
    loop {
        let bissextile = (annee % 4 == 0 && annee % 100 != 0) || annee % 400 == 0;
        let dans_annee = if bissextile { 366 } else { 365 };
        if reste < dans_annee {
            break;
        }
        reste -= dans_annee;
        annee += 1;
    }
    let bissextile = (annee % 4 == 0 && annee % 100 != 0) || annee % 400 == 0;
    let longueurs = [31u64, if bissextile { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let mut mois = 1u64;
    for &l in &longueurs {
        if reste < l {
            return (annee, mois, reste + 1);
        }
        reste -= l;
        mois += 1;
    }
    (annee, 12, reste + 1)
}

/// Écrit un fichier de façon atomique (fichier temporaire puis renommage) en créant les dossiers.
pub fn ecrire_atomique(chemin: &Path, contenu: &str) -> Result<()> {
    if let Some(parent) = chemin.parent() {
        fs::create_dir_all(parent).with_context(|| format!("création de {}", parent.display()))?;
    }
    let temporaire = chemin.with_file_name(format!(
        ".forge-{}-{}-{}.tmp",
        std::process::id(),
        maintenant_nanos(),
        COMPTEUR_TEMPORAIRE.fetch_add(1, Ordering::Relaxed)
    ));
    let mut fichier = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporaire)
        .with_context(|| format!("création de {}", temporaire.display()))?;
    if let Err(erreur) = fichier
        .write_all(contenu.as_bytes())
        .and_then(|()| fichier.sync_all())
    {
        let _ = fs::remove_file(&temporaire);
        return Err(erreur).with_context(|| format!("écriture de {}", temporaire.display()));
    }
    drop(fichier);
    if let Err(erreur) = fs::rename(&temporaire, chemin) {
        let _ = fs::remove_file(&temporaire);
        return Err(erreur).with_context(|| format!("renommage vers {}", chemin.display()));
    }
    Ok(())
}

/// Résout un chemin relatif dans le dossier de sortie, en refusant les traversées et liens symboliques.
pub fn destination_sortie(sortie: &Path, relatif: &str) -> Result<PathBuf> {
    let relatif_path = Path::new(relatif);
    if !relatif_path.is_relative()
        || relatif_path
            .components()
            .any(|composant| !matches!(composant, Component::Normal(_)))
    {
        anyhow::bail!("chemin de sortie non sûr : {relatif}");
    }

    let racine = fs::canonicalize(sortie)
        .with_context(|| format!("dossier de sortie introuvable : {}", sortie.display()))?;
    let destination = sortie.join(relatif_path);
    let parent = destination
        .parent()
        .context("chemin de sortie sans dossier parent")?;
    fs::create_dir_all(parent).with_context(|| format!("création de {}", parent.display()))?;
    let parent = fs::canonicalize(parent)?;
    if !parent.starts_with(&racine) {
        anyhow::bail!("le chemin de sortie sort du dossier autorisé : {relatif}");
    }

    let nom = destination
        .file_name()
        .context("nom de fichier de sortie absent")?;
    let destination = parent.join(nom);
    match fs::symlink_metadata(&destination) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            anyhow::bail!(
                "refus d'utiliser un lien symbolique : {}",
                destination.display()
            );
        }
        Ok(_) => {}
        Err(erreur) if erreur.kind() == std::io::ErrorKind::NotFound => {}
        Err(erreur) => return Err(erreur.into()),
    }
    Ok(destination)
}

/// Remplace les `{CLE}` d'un gabarit en une seule passe : une valeur insérée n'est jamais re-scannée,
/// et les accolades du code (Rust, JSON) qui ne sont pas des clés connues restent intactes.
pub fn remplir_modele(modele: &str, valeurs: &[(&str, &str)]) -> String {
    let mut resultat = String::with_capacity(modele.len());
    let mut reste = modele;
    while let Some(debut) = reste.find('{') {
        resultat.push_str(&reste[..debut]);
        let apres = &reste[debut + 1..];
        let substitution = apres
            .find('}')
            .filter(|&fin| fin <= LONGUEUR_MAX_CLE_GABARIT)
            .and_then(|fin| {
                let cle = &apres[..fin];
                valeurs
                    .iter()
                    .find(|(nom, _)| *nom == cle)
                    .map(|(_, valeur)| (fin, *valeur))
            });
        match substitution {
            Some((fin, valeur)) => {
                resultat.push_str(valeur);
                reste = &apres[fin + 1..];
            }
            None => {
                resultat.push('{');
                reste = apres;
            }
        }
    }
    resultat.push_str(reste);
    resultat
}

/// Lignes (nettoyées) retirées et ajoutées entre deux versions d'un code : un diff très compact.
pub fn diff_court(avant: &str, apres: &str, max_lignes: usize) -> (String, String) {
    let lignes_avant: Vec<&str> = avant.lines().map(str::trim).collect();
    let lignes_apres: Vec<&str> = apres.lines().map(str::trim).collect();
    let retirees: Vec<&str> = lignes_avant
        .iter()
        .copied()
        .filter(|ligne| !ligne.is_empty() && !lignes_apres.contains(ligne))
        .take(max_lignes)
        .collect();
    let ajoutees: Vec<&str> = lignes_apres
        .iter()
        .copied()
        .filter(|ligne| !ligne.is_empty() && !lignes_avant.contains(ligne))
        .take(max_lignes)
        .collect();
    (retirees.join("\n"), ajoutees.join("\n"))
}

#[derive(Deserialize)]
#[serde(untagged)]
enum UnOuPlusieurs {
    Rien(()),
    Un(String),
    Plusieurs(Vec<String>),
}

/// Désérialise une liste de textes, même si le modèle renvoie un texte seul ou `null`.
pub fn lire_liste<'de, D: Deserializer<'de>>(
    deserialiseur: D,
) -> std::result::Result<Vec<String>, D::Error> {
    Ok(match UnOuPlusieurs::deserialize(deserialiseur)? {
        UnOuPlusieurs::Rien(()) => Vec::new(),
        UnOuPlusieurs::Un(texte) => vec![texte],
        UnOuPlusieurs::Plusieurs(liste) => liste,
    })
}

/// Générateur pseudo-aléatoire reproductible (SplitMix64 pour la graine, xorshift64* ensuite).
pub struct Hasard {
    etat: u64,
}

impl Hasard {
    /// Crée un générateur à partir d'une graine quelconque (même 0).
    pub fn new(graine: u64) -> Self {
        let mut etat = graine.wrapping_add(SPLITMIX_INCREMENT);
        etat = (etat ^ (etat >> 30)).wrapping_mul(SPLITMIX_MULTIPLICATEUR_1);
        etat = (etat ^ (etat >> 27)).wrapping_mul(SPLITMIX_MULTIPLICATEUR_2);
        etat ^= etat >> 31;
        Self {
            etat: if etat == 0 { 1 } else { etat },
        }
    }

    /// Valeur 64 bits suivante.
    pub fn suivant(&mut self) -> u64 {
        let mut x = self.etat;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.etat = x;
        x.wrapping_mul(XORSHIFT_MULTIPLICATEUR)
    }

    /// Entier dans `0..borne_exclusive` (0 si la borne vaut 0).
    pub fn entier(&mut self, borne_exclusive: usize) -> usize {
        if borne_exclusive == 0 {
            0
        } else {
            (self.suivant() % borne_exclusive as u64) as usize
        }
    }

    /// Choisit un élément d'une liste non vide.
    pub fn choisir<'a, T>(&mut self, elements: &'a [T]) -> &'a T {
        &elements[self.entier(elements.len())]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn remplir_modele_ignore_les_accolades_inconnues() {
        let sortie = remplir_modele("a {X} b {\"k\": 1} {Y}", &[("X", "{Y}"), ("Y", "fin")]);
        assert_eq!(sortie, "a {Y} b {\"k\": 1} fin");
    }

    #[test]
    fn hasard_est_reproductible() {
        let mut a = Hasard::new(42);
        let mut b = Hasard::new(42);
        assert_eq!(a.suivant(), b.suivant());
        assert!(a.entier(5) < 5);
        assert_eq!(a.entier(0), 0);
    }

    #[test]
    fn similarite_mesure_le_recouvrement() {
        let a = vec!["lune".to_string(), "chat".to_string()];
        let b = vec!["lune".to_string(), "chien".to_string()];
        assert!((similarite(&a, &b) - 1.0 / 3.0).abs() < 1e-9);
        assert_eq!(similarite(&[], &[]), 0.0);
    }

    #[test]
    fn diff_court_liste_les_lignes_changees() {
        let (avant, apres) = diff_court("a\nb\nc", "a\nB\nc", 3);
        assert_eq!(avant, "b");
        assert_eq!(apres, "B");
    }

    #[test]
    fn mots_cles_filtre_les_mots_courts() {
        let attendu: Vec<String> = ["chat", "très", "rapide"]
            .iter()
            .map(|m| m.to_string())
            .collect();
        assert_eq!(mots_cles("Un chat très rapide, chat!"), attendu);
    }

    #[test]
    fn destination_sortie_refuse_les_traversees_et_cree_les_dossiers() {
        let dossier =
            std::env::temp_dir().join(format!("forge_test_chemin_{}", maintenant_nanos()));
        fs::create_dir_all(&dossier).unwrap();
        assert!(destination_sortie(&dossier, "../hors.gd").is_err());
        assert!(destination_sortie(&dossier, "C:\\hors.gd").is_err());
        let fichier = destination_sortie(&dossier, "scripts/main.gd").unwrap();
        assert!(fichier.starts_with(fs::canonicalize(&dossier).unwrap()));
        assert!(fichier.parent().unwrap().exists());
        let _ = fs::remove_dir_all(dossier);
    }

    #[test]
    fn date_iso_a_le_bon_format() {
        let date = date_iso();
        assert_eq!(date.len(), 10);
        assert!(date.starts_with("20"));
        assert_eq!(date.chars().filter(|c| *c == '-').count(), 2);
    }

    #[test]
    fn jours_vers_date_epoque_est_1970_01_01() {
        assert_eq!(jours_vers_date(0), (1970, 1, 1));
    }

    #[test]
    fn jours_vers_date_1_janvier_2024() {
        // 2024-01-01 = 19723 jours après 1970-01-01
        assert_eq!(jours_vers_date(19723), (2024, 1, 1));
    }

    #[test]
    fn jours_vers_date_bissextile_29_fevrier_2024() {
        // 2024-02-29 = 19723 + 31 + 28 = 19782
        assert_eq!(jours_vers_date(19782), (2024, 2, 29));
    }
}
