//! Générateur de jeux 2D jouables en Rust avec Bevy, propulsé par le modèle local qwen2.5-coder.

mod assets;
mod bevy_agent;
mod bevy_builder;
mod bevy_cheatsheet;
mod bevy_verify;
mod concept;
mod diagnostic;
mod godot;
mod llm;
mod memoire;
mod search;
mod util;

use anyhow::{bail, Context};
use clap::Parser;
use std::path::PathBuf;

const MAX_DESCRIPTION_CARACTERES: usize = 4000;

#[derive(Parser)]
#[command(name = "forge", version)]
struct Arguments {
    /// Description du jeu 2D à créer.
    description: String,

    /// Dossier du projet Rust/Bevy généré.
    #[arg(short, long, default_value = "template_bevy")]
    sortie: PathBuf,

    /// Modèle local à utiliser (défaut : qwen2.5-coder:7b).
    #[arg(long)]
    modele: Option<String>,

    /// Recherche aussi de la documentation DuckDuckGo; les médias Commons sont toujours recherchés.
    #[arg(long)]
    web: bool,

    /// Exécute le jeu Bevy après ses validations.
    #[arg(long)]
    lancer: bool,

    /// Génère une adaptation Godot séparée et la valide en mode headless après Bevy.
    #[arg(long)]
    valider_avec_godot: bool,

    /// Dossier du projet Godot de validation.
    #[arg(long, default_value = "jeu_godot")]
    sortie_godot: PathBuf,

    /// Exécutable Godot 4 (par défaut : godot sur le PATH).
    #[arg(long)]
    godot_bin: Option<PathBuf>,

    /// Dossier de mémoire et cache du générateur.
    #[arg(long, default_value = ".forge")]
    memoire: PathBuf,

    /// Fichier de journaux d'erreur Forge à diagnostiquer au lieu de générer un jeu.
    #[arg(long)]
    erreurs: Option<PathBuf>,
}

fn main() -> anyhow::Result<()> {
    let arguments = Arguments::parse();
    if arguments.description.trim().is_empty() {
        bail!("la description du jeu ne peut pas être vide");
    }
    if arguments.description.chars().count() > MAX_DESCRIPTION_CARACTERES {
        bail!("la description dépasse {MAX_DESCRIPTION_CARACTERES} caractères");
    }
    if arguments.valider_avec_godot {
        godot::verifier_installation(arguments.godot_bin.as_deref())?;
    }

    let memoire = memoire::Memoire::ouvrir(&arguments.memoire)?;
    llm::configurer(arguments.modele, Some(memoire.dossier_cache()));
    let modeles = llm::lister_modeles()?;
    let modele = llm::modele_utilise();
    let modele_present = modeles.iter().any(|disponible| {
        disponible == modele || (!modele.contains(':') && disponible == &format!("{modele}:latest"))
    });
    if !modele_present {
        bail!(
            "modèle Ollama « {modele} » absent. Modèles installés : {}",
            if modeles.is_empty() {
                "(aucun)".to_string()
            } else {
                modeles.join(", ")
            }
        );
    }

    if let Some(chemin_erreurs) = &arguments.erreurs {
        let journaux = std::fs::read_to_string(chemin_erreurs)
            .with_context(|| format!("lecture des journaux d'erreur impossible : {}", chemin_erreurs.display()))?;
        let diagnostic = crate::diagnostic::diagnostiquer(&journaux)?;
        println!("{diagnostic}");
        return Ok(());
    }

    bevy_agent::construire(
        bevy_agent::OptionsGeneration {
            description: &arguments.description,
            sortie: &arguments.sortie,
            utiliser_web: arguments.web,
            lancer: arguments.lancer,
            valider_avec_godot: arguments.valider_avec_godot,
            sortie_godot: &arguments.sortie_godot,
            godot_bin: arguments.godot_bin.as_deref(),
        },
        memoire,
    )?;
    println!("Projet Rust/Bevy prêt dans {}", arguments.sortie.display());
    Ok(())
}
