//! Analyse des journaux d'erreur Forge : explique la cause et propose des correctifs via l'IA.

use crate::llm;
use anyhow::{Context, Result};

const PROMPT_DIAGNOSTIC: &str = r#"Tu es un expert Rust/Bevy 0.19. Analyse ces journaux d'erreur du générateur de jeux Forge.
Identifie la cause principale de chaque erreur et propose un correctif concret.

JOURNAUX D'ERREUR :
{JOURNAUX}

Réponds en français, au format suivant :
## Cause probable
(une ou deux phrases expliquant la cause)

## Correctif proposé
(les étapes concrètes ou le code à modifier)

## Sévérité
(bloquant / important / mineur)
"#;

const MAX_JOURNAUX_CARACTERES: usize = 6000;

/// Analyse des journaux d'erreur et renvoie un diagnostic lisible.
pub fn diagnostiquer(journaux: &str) -> Result<String> {
    let journaux = if journaux.chars().count() > MAX_JOURNAUX_CARACTERES {
        let debut: String = journaux.chars().take(MAX_JOURNAUX_CARACTERES * 2 / 3).collect();
        let fin: String = journaux
            .chars()
            .skip(journaux.chars().count() - MAX_JOURNAUX_CARACTERES / 3)
            .collect();
        format!("{debut}\n\n[... journaux tronqués ...]\n\n{fin}")
    } else {
        journaux.to_string()
    };

    let prompt = PROMPT_DIAGNOSTIC.replace("{JOURNAUX}", &journaux);
    let options = llm::Options::CODE.sans_cache();
    llm::demander_avec(&prompt, options)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn journaux_courts_passent_tels_quels() {
        let court = "error: cannot find Camera2dBundle";
        let prompt = PROMPT_DIAGNOSTIC.replace("{JOURNAUX}", court);
        assert!(prompt.contains("Camera2dBundle"));
        assert!(!prompt.contains("tronqués"));
    }

    #[test]
    fn journaux_longs_sont_tronques() {
        let long = "x".repeat(10_000);
        let tronque = if long.chars().count() > MAX_JOURNAUX_CARACTERES {
            let debut: String = long.chars().take(MAX_JOURNAUX_CARACTERES * 2 / 3).collect();
            let fin: String = long.chars().skip(long.chars().count() - MAX_JOURNAUX_CARACTERES / 3).collect();
            format!("{debut}\n\n[... journaux tronqués ...]\n\n{fin}")
        } else {
            long.clone()
        };
        assert!(tronque.contains("tronqués"));
        assert!(tronque.chars().count() < long.len());
    }
}
