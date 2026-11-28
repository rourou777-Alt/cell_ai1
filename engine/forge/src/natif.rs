//! Accélérateurs natifs : C++ quand l'option `natif` est active (défaut), repli Rust sinon.
//! Les deux implémentations suivent les mêmes règles et sont testées l'une contre l'autre.

/// Nombre maximal d'erreurs distinctes gardées pour un prompt de correction.
pub const MAX_BLOCS_ERREUR: usize = 6;

/// Condense un journal cargo/rustc : erreurs uniques (numéros de ligne ignorés), sans avertissements.
/// Sans erreur rustc reconnue, renvoie les 40 dernières lignes du journal.
pub fn resumer_erreurs(journal: &str, max_blocs: usize) -> String {
    #[cfg(feature = "natif")]
    {
        ffi::resumer_erreurs(journal, max_blocs)
    }
    #[cfg(not(feature = "natif"))]
    {
        rust::resumer_erreurs(journal, max_blocs)
    }
}

/// Similarité de Jaccard (0.0 à 1.0) entre les mots-clés de deux textes.
pub fn similarite(a: &str, b: &str) -> f64 {
    #[cfg(feature = "natif")]
    {
        ffi::similarite(a, b)
    }
    #[cfg(not(feature = "natif"))]
    {
        rust::similarite(a, b)
    }
}

#[cfg(feature = "natif")]
mod ffi {
    use std::os::raw::c_char;

    extern "C" {
        fn forge_resumer_erreurs(
            entree: *const c_char,
            longueur: usize,
            sortie: *mut c_char,
            capacite: usize,
            max_blocs: usize,
        ) -> usize;
        fn forge_similarite(a: *const c_char, la: usize, b: *const c_char, lb: usize) -> f64;
    }

    pub fn resumer_erreurs(journal: &str, max_blocs: usize) -> String {
        let mut tampon = vec![0u8; journal.len().min(64 * 1024) + 64];
        loop {
            // SAFETY : pointeurs et longueurs valides ; le C++ n'écrit jamais au-delà de `capacite`.
            let taille = unsafe {
                forge_resumer_erreurs(
                    journal.as_ptr().cast(),
                    journal.len(),
                    tampon.as_mut_ptr().cast(),
                    tampon.len(),
                    max_blocs,
                )
            };
            if taille <= tampon.len() {
                tampon.truncate(taille);
                return String::from_utf8_lossy(&tampon).into_owned();
            }
            tampon.resize(taille, 0);
        }
    }

    pub fn similarite(a: &str, b: &str) -> f64 {
        // SAFETY : lecture seule de tranches valides.
        unsafe { forge_similarite(a.as_ptr().cast(), a.len(), b.as_ptr().cast(), b.len()) }
    }
}

#[cfg_attr(feature = "natif", allow(dead_code))]
mod rust {
    use std::collections::HashSet;

    const LIGNES_MAX_PAR_BLOC: usize = 14;
    const AUTRES_BLOCS: [&str; 9] = [
        "warning",
        "note:",
        "help:",
        "For more information",
        "Some errors",
        "   Compiling",
        "    Checking",
        "    Finished",
        "    Blocking",
    ];

    fn debut_erreur(ligne: &str) -> bool {
        ligne.starts_with("error[") || ligne.starts_with("error:")
    }

    pub fn resumer_erreurs(journal: &str, max_blocs: usize) -> String {
        let lignes: Vec<&str> = journal.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
        let mut vues = HashSet::new();
        let mut resume = String::new();
        let mut blocs = 0;
        for (i, ligne) in lignes.iter().enumerate() {
            if blocs >= max_blocs {
                break;
            }
            if !debut_erreur(ligne)
                || ligne.starts_with("error: could not compile")
                || ligne.starts_with("error: aborting")
            {
                continue;
            }
            let cle: String = ligne.chars().filter(|c| !c.is_ascii_digit()).collect();
            if !vues.insert(cle) {
                continue;
            }
            for (j, suivante) in lignes.iter().enumerate().skip(i).take(LIGNES_MAX_PAR_BLOC) {
                if j > i && (debut_erreur(suivante) || AUTRES_BLOCS.iter().any(|p| suivante.starts_with(p))) {
                    break;
                }
                resume.push_str(suivante);
                resume.push('\n');
            }
            resume.push('\n');
            blocs += 1;
        }
        if blocs == 0 {
            for ligne in &lignes[lignes.len().saturating_sub(40)..] {
                resume.push_str(ligne);
                resume.push('\n');
            }
        }
        resume.trim_end_matches(['\n', ' ']).to_string()
    }

    fn mots(texte: &str) -> HashSet<String> {
        texte
            .split(|c: char| c.is_ascii() && !c.is_ascii_alphanumeric())
            .map(str::to_ascii_lowercase)
            .filter(|m| m.chars().count() >= 4)
            .collect()
    }

    pub fn similarite(a: &str, b: &str) -> f64 {
        let (ma, mb) = (mots(a), mots(b));
        let communs = ma.intersection(&mb).count();
        let union = ma.len() + mb.len() - communs;
        if union == 0 {
            0.0
        } else {
            communs as f64 / union as f64
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JOURNAL: &str = "    Checking jeu v0.1.0\n\
warning: unused variable: `x`\n --> src/main.rs:3:9\n\n\
error[E0425]: cannot find value `vitesse` in this scope\n --> src/main.rs:12:5\n   |\n12 |     vitesse += 1.0;\n   |     ^^^^^^^ not found\n\n\
error[E0425]: cannot find value `vitesse` in this scope\n --> src/main.rs:40:5\n\n\
error[E0308]: mismatched types\n --> src/main.rs:20:9\n\n\
error: could not compile `jeu` (bin \"jeu\") due to 3 previous errors\n";

    #[test]
    fn resume_garde_les_erreurs_uniques_sans_avertissements() {
        let resume = resumer_erreurs(JOURNAL, MAX_BLOCS_ERREUR);
        assert_eq!(resume.matches("E0425").count(), 1);
        assert!(resume.contains("E0308"));
        assert!(!resume.contains("warning"));
        assert!(!resume.contains("could not compile"));
    }

    #[test]
    fn resume_respecte_le_nombre_max_de_blocs() {
        let resume = resumer_erreurs(JOURNAL, 1);
        assert!(resume.contains("E0425") && !resume.contains("E0308"));
    }

    #[test]
    fn sans_erreur_rustc_renvoie_la_fin_du_journal() {
        assert_eq!(resumer_erreurs("thread 'main' panicked at x", 6), "thread 'main' panicked at x");
    }

    #[test]
    fn natif_et_rust_donnent_le_meme_resultat() {
        assert_eq!(resumer_erreurs(JOURNAL, 6), rust::resumer_erreurs(JOURNAL, 6));
        let (a, b) = ("Bevy sprite collision joueur", "collision du joueur avec un sprite");
        assert!((similarite(a, b) - rust::similarite(a, b)).abs() < 1e-9);
        assert!((similarite(a, b) - 0.6).abs() < 1e-9);
        assert_eq!(similarite("", ""), 0.0);
    }
}
