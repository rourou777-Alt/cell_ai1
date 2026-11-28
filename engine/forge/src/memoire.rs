//! Mémoire persistante des statistiques et corrections de compilation validées.

use crate::assets::InfoMedia;
use crate::util;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

const FICHIER_MEMOIRE: &str = "memoire.json";
const FICHIER_CORROMPU: &str = "memoire.corrompue.json";
const DOSSIER_CACHE: &str = "cache";
const MAX_LECONS: usize = 200;
const MAX_MEDIAS_HISTORIQUE: usize = 100;
const MAX_MEMOIRE_OCTETS: usize = 4 * 1024 * 1024;
const MAX_LECONS_AFFICHEES: usize = 5;
const MAX_MEDIAS_AFFICHES: usize = 5;

/// Une correction qui a résolu une erreur de compilation Rust.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LeconCorrection {
    pub cle: String,
    pub message: String,
    pub avant: String,
    pub apres: String,
    pub reussites: u32,
}

/// Média téléchargé puis supprimé après génération; on garde seulement les liens.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct EntreeHistoriqueMedia {
    pub description_jeu: String,
    pub image: InfoMedia,
    pub audio: InfoMedia,
    pub date: String,
}

/// Compteurs cumulés sur toutes les générations.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Statistiques {
    pub jeux_generes: u64,
    pub jeux_reussis: u64,
    pub corrections_acceptees: u64,
    pub corrections_refusees: u64,
    pub reparations_automatiques: u64,
    pub recherches_web: u64,
    pub duree_totale_secondes: u64,
    pub medias_telecharges: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Contenu {
    lecons: Vec<LeconCorrection>,
    statistiques: Statistiques,
    #[serde(default)]
    historique_medias: Vec<EntreeHistoriqueMedia>,
}

/// Mémoire d'apprentissage chargée depuis un dossier.
pub struct Memoire {
    dossier: PathBuf,
    contenu: Contenu,
    pub stats: Statistiques,
}

impl Memoire {
    /// Charge (ou crée) la mémoire du dossier. Un fichier corrompu est mis de côté sans bloquer.
    pub fn ouvrir(dossier: &Path) -> Result<Self> {
        fs::create_dir_all(dossier)
            .with_context(|| format!("création de {}", dossier.display()))?;
        let fichier = dossier.join(FICHIER_MEMOIRE);

        let texte = match fs::File::open(&fichier) {
            Ok(fichier_ouvert) => {
                let mut octets = Vec::new();
                fichier_ouvert
                    .take(MAX_MEMOIRE_OCTETS.saturating_add(1) as u64)
                    .read_to_end(&mut octets)
                    .with_context(|| format!("lecture de {}", fichier.display()))?;
                if octets.len() > MAX_MEMOIRE_OCTETS {
                    anyhow::bail!("le fichier mémoire dépasse {MAX_MEMOIRE_OCTETS} octets");
                }
                Some(String::from_utf8(octets).with_context(|| {
                    format!(
                        "la mémoire n'est pas un fichier UTF-8 valide : {}",
                        fichier.display()
                    )
                })?)
            }
            Err(erreur) if erreur.kind() == std::io::ErrorKind::NotFound => None,
            Err(erreur) => {
                return Err(erreur).with_context(|| format!("lecture de {}", fichier.display()));
            }
        };
        let contenu = match texte {
            Some(texte) => match serde_json::from_str::<Contenu>(&texte) {
                Ok(contenu) => contenu,
                Err(erreur) => {
                    eprintln!("Mémoire illisible ({erreur}) : sauvegardée en {FICHIER_CORROMPU}, nouvelle mémoire créée");
                    fs::rename(&fichier, dossier.join(FICHIER_CORROMPU)).with_context(|| {
                        format!(
                            "mise à l'écart de la mémoire corrompue {}",
                            fichier.display()
                        )
                    })?;
                    Contenu::default()
                }
            },
            None => Contenu::default(),
        };

        let stats = contenu.statistiques.clone();
        Ok(Self {
            dossier: dossier.to_path_buf(),
            contenu,
            stats,
        })
    }

    /// Écrit la mémoire sur disque (écriture atomique).
    pub fn sauvegarder(&mut self) -> Result<()> {
        self.contenu.statistiques = self.stats.clone();
        let texte = serde_json::to_string_pretty(&self.contenu)?;
        util::ecrire_atomique(&self.dossier.join(FICHIER_MEMOIRE), &texte)
    }

    /// Dossier où le cache des réponses du modèle est rangé.
    pub fn dossier_cache(&self) -> PathBuf {
        self.dossier.join(DOSSIER_CACHE)
    }

    /// Retient qu'un changement a fait disparaître une erreur ; le compteur monte si la leçon se répète.
    pub fn enregistrer_lecon(&mut self, cle: &str, message: &str, avant: &str, apres: &str) {
        if avant.is_empty() && apres.is_empty() {
            return;
        }
        if let Some(lecon) = self
            .contenu
            .lecons
            .iter_mut()
            .find(|l| l.cle == cle && l.apres == apres)
        {
            lecon.reussites += 1;
            return;
        }
        self.contenu.lecons.push(LeconCorrection {
            cle: cle.to_string(),
            message: message.to_string(),
            avant: avant.to_string(),
            apres: apres.to_string(),
            reussites: 1,
        });
        if self.contenu.lecons.len() > MAX_LECONS {
            if let Some(position) = self
                .contenu
                .lecons
                .iter()
                .enumerate()
                .min_by_key(|(_, l)| l.reussites)
                .map(|(i, _)| i)
            {
                self.contenu.lecons.remove(position);
            }
        }
    }

    /// Enregistre les liens des médias téléchargés (bytes déjà supprimés après génération).
    pub fn enregistrer_medias(
        &mut self,
        description: &str,
        image: InfoMedia,
        audio: InfoMedia,
        date: &str,
    ) {
        self.contenu.historique_medias.push(EntreeHistoriqueMedia {
            description_jeu: util::tronquer(description, 200),
            image,
            audio,
            date: date.to_string(),
        });
        if self.contenu.historique_medias.len() > MAX_MEDIAS_HISTORIQUE {
            self.contenu.historique_medias.remove(0);
        }
        self.stats.medias_telecharges = self.stats.medias_telecharges.saturating_add(1);
    }

    /// Les corrections validées les plus pertinentes pour des erreurs identiques ou proches.
    pub fn lecons_pour(&self, cles: &[String], max: usize) -> Vec<&LeconCorrection> {
        let mots_recherche = util::mots_cles(&cles.join(" "));
        let mut trouvees: Vec<(bool, f64, u32, &LeconCorrection)> = self
            .contenu
            .lecons
            .iter()
            .filter_map(|lecon| {
                let mots_lecon = util::mots_cles(&format!("{} {}", lecon.cle, lecon.message));
                let similarite = util::similarite(&mots_recherche, &mots_lecon);
                let exacte = cles.contains(&lecon.cle);
                (exacte || similarite > 0.0).then_some((exacte, similarite, lecon.reussites, lecon))
            })
            .collect();
        trouvees.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.total_cmp(&a.1))
                .then_with(|| b.2.cmp(&a.2))
        });
        trouvees.truncate(max);
        trouvees.into_iter().map(|(_, _, _, lecon)| lecon).collect()
    }

    /// Résumé lisible : statistiques et leçons les plus utiles.
    pub fn rapport(&self) -> String {
        let s = &self.stats;
        let taux = if s.jeux_generes == 0 {
            0.0
        } else {
            s.jeux_reussis as f64 * 100.0 / s.jeux_generes as f64
        };
        let mut texte = format!(
            "Jeux générés : {} (réussis : {}, {taux:.0} %)\n\
             Corrections du modèle acceptées / refusées : {} / {}\n\
             Réparations automatiques (sans IA) : {}\n\
             Recherches web : {}\n\
             Médias téléchargés : {}\n\
             Temps total : {} min\n\
             Leçons de correction : {}\n",
            s.jeux_generes,
            s.jeux_reussis,
            s.corrections_acceptees,
            s.corrections_refusees,
            s.reparations_automatiques,
            s.recherches_web,
            s.medias_telecharges,
            s.duree_totale_secondes / 60,
            self.contenu.lecons.len(),
        );

        let mut lecons: Vec<&LeconCorrection> = self.contenu.lecons.iter().collect();
        lecons.sort_by_key(|a| Reverse(a.reussites));
        for lecon in lecons.into_iter().take(MAX_LECONS_AFFICHEES) {
            texte.push_str(&format!("  x{} {}\n", lecon.reussites, lecon.message));
        }

        if !self.contenu.historique_medias.is_empty() {
            texte.push_str("Derniers médias utilisés :\n");
            for entree in self
                .contenu
                .historique_medias
                .iter()
                .rev()
                .take(MAX_MEDIAS_AFFICHES)
            {
                texte.push_str(&format!(
                    "  [{}] {} → image: {} | son: {}\n",
                    entree.date,
                    util::tronquer(&entree.description_jeu, 60),
                    entree.image.url_page,
                    entree.audio.url_page
                ));
            }
        }
        texte
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dossier_test(nom: &str) -> PathBuf {
        let dossier =
            std::env::temp_dir().join(format!("forge_test_{nom}_{}", util::maintenant_nanos()));
        let _ = fs::remove_dir_all(&dossier);
        dossier
    }

    #[test]
    fn memoire_persiste_stats_et_lecons() {
        let dossier = dossier_test("persistance");
        let mut memoire = Memoire::ouvrir(&dossier).unwrap();
        memoire.stats.jeux_generes = 3;
        memoire.enregistrer_lecon("cle", "message", "avant", "apres");
        memoire.sauvegarder().unwrap();
        memoire.stats.jeux_generes = 4;
        memoire.sauvegarder().unwrap();

        let rouverte = Memoire::ouvrir(&dossier).unwrap();
        assert_eq!(rouverte.stats.jeux_generes, 4);
        assert_eq!(rouverte.contenu.lecons.len(), 1);
        let _ = fs::remove_dir_all(&dossier);
    }

    #[test]
    fn supprime_les_anciens_catalogues_de_jeux_et_exemples_a_la_sauvegarde() {
        let dossier = dossier_test("anciens_catalogues");
        fs::create_dir_all(&dossier).unwrap();
        fs::write(
            dossier.join(FICHIER_MEMOIRE),
            r#"{"jeux":[{"titre":"ancien"}],"exemples":[{"code":"ancien code"}],"lecons":[],"statistiques":{}}"#,
        )
        .unwrap();

        let mut memoire = Memoire::ouvrir(&dossier).unwrap();
        memoire.sauvegarder().unwrap();
        let texte = fs::read_to_string(dossier.join(FICHIER_MEMOIRE)).unwrap();

        assert!(!texte.contains("\"jeux\""));
        assert!(!texte.contains("\"exemples\""));
        assert!(!texte.contains("ancien code"));
        let _ = fs::remove_dir_all(&dossier);
    }

    #[test]
    fn memoire_corrompue_est_mise_de_cote() {
        let dossier = dossier_test("corrompue");
        fs::create_dir_all(&dossier).unwrap();
        fs::write(dossier.join(FICHIER_MEMOIRE), "{ pas du json").unwrap();
        let memoire = Memoire::ouvrir(&dossier).unwrap();
        assert!(dossier.join(FICHIER_CORROMPU).exists());
        assert!(memoire.contenu.lecons.is_empty());
        let _ = fs::remove_dir_all(&dossier);
    }

    #[test]
    fn lecons_se_cumulent_et_se_retrouvent() {
        let dossier = dossier_test("lecons");
        let mut memoire = Memoire::ouvrir(&dossier).unwrap();
        memoire.enregistrer_lecon("cle", "message", "a", "b");
        memoire.enregistrer_lecon("cle", "message", "a", "b");
        memoire.enregistrer_lecon("vide", "m", "", "");
        let trouvees = memoire.lecons_pour(&["cle".to_string(), "vide".to_string()], 5);
        assert_eq!(trouvees.len(), 1);
        assert_eq!(trouvees[0].reussites, 2);
        let _ = fs::remove_dir_all(&dossier);
    }

    #[test]
    fn lecons_retrouvent_une_erreur_proche_meme_si_la_cle_change() {
        let dossier = dossier_test("lecons_proches");
        let mut memoire = Memoire::ouvrir(&dossier).unwrap();
        memoire.enregistrer_lecon(
            "textbundle textstyle",
            "cannot find TextBundle or TextStyle in scope",
            "TextBundle { text: Text::new(...) }",
            "Text::new(...) avec TextFont et TextColor",
        );

        let trouvees = memoire.lecons_pour(&["textbundle style".to_string()], 2);

        assert_eq!(trouvees.len(), 1);
        assert!(trouvees[0].apres.contains("TextFont"));
        let _ = fs::remove_dir_all(&dossier);
    }

    #[test]
    fn historique_medias_persiste_et_compte() {
        let dossier = dossier_test("historique_medias");
        let mut memoire = Memoire::ouvrir(&dossier).unwrap();
        let image = InfoMedia {
            chemin: "forge/background.jpg".into(),
            titre: "Test Image".into(),
            auteur: "A".into(),
            licence: "CC0".into(),
            url_licence: "https://creativecommons.org/publicdomain/zero/1.0/".into(),
            url_page: "https://commons.wikimedia.org/wiki/File:Test".into(),
        };
        let audio = InfoMedia {
            chemin: "forge/soundtrack.ogg".into(),
            titre: "Test Audio".into(),
            auteur: "B".into(),
            licence: "CC0".into(),
            url_licence: "https://creativecommons.org/publicdomain/zero/1.0/".into(),
            url_page: "https://commons.wikimedia.org/wiki/File:Audio".into(),
        };
        memoire.enregistrer_medias("un vaisseau évite des astéroïdes", image, audio, "2026-01-01");
        memoire.sauvegarder().unwrap();

        let rouverte = Memoire::ouvrir(&dossier).unwrap();
        assert_eq!(rouverte.stats.medias_telecharges, 1);
        assert_eq!(rouverte.contenu.historique_medias.len(), 1);
        assert_eq!(rouverte.contenu.historique_medias[0].image.titre, "Test Image");
        assert!(rouverte.rapport().contains("Derniers médias utilisés"));
        let _ = fs::remove_dir_all(&dossier);
    }
}
