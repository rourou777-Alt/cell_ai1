//! Contrôle statique, compilation Cargo et test de lancement du jeu généré.

use crate::assets::OnlineAssets;
use anyhow::{anyhow, bail, Context, Result};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const LIMITE_ERREURS_CARACTERES: usize = 1500;
const DUREE_TEST_LANCEMENT: Duration = Duration::from_secs(2);
const INTERVALLE_SONDAGE: Duration = Duration::from_millis(40);
const TOKENS_INTERDITS: [&str; 8] = [
    "unsafe",
    "std::fs",
    "std::process",
    "std::net",
    "command::new",
    "include!",
    "include_str!",
    "include_bytes!",
];
const API_INCOMPATIBLES: [(&str, &str, &str); 7] = [
    (
        "spritebundle",
        "SpriteBundle",
        "Sprite::from_color(...) avec Transform",
    ),
    ("camera2dbundle", "Camera2dBundle", "Camera2d"),
    (
        "textbundle",
        "TextBundle",
        "Text::new, TextFont, TextColor et Node",
    ),
    ("textstyle", "TextStyle", "TextFont et TextColor"),
    ("nodestyle", "NodeStyle", "Node"),
    (
        "commands.query",
        "commands.query",
        "un paramètre Query<...> du système",
    ),
    ("text.sections", "text.sections", "*text = Text::new(...)"),
];
const ENTITES_JEU: [(&[&str], &[&str], &str); 5] = [
    (
        &["chat", "chats", "cat", "cats"],
        &["chat", "cat", "joueur", "player"],
        "chat",
    ),
    (
        &["obstacle", "obstacles"],
        &["obstacle", "hazard", "danger"],
        "obstacle",
    ),
    (
        &[
            "humain",
            "humains",
            "personne",
            "personnes",
            "human",
            "humans",
            "people",
        ],
        &["humain", "human", "personne", "pedestrian"],
        "humain",
    ),
    (
        &["chien", "chiens", "dog", "dogs"],
        &["chien", "dog"],
        "chien",
    ),
    (&["lac", "lacs", "lake", "lakes"], &["lac", "lake"], "lac"),
];

pub fn verifier_avec_cargo(projet: &Path) -> Result<String> {
    let source = fs::read_to_string(projet.join("src").join("main.rs"))
        .context("lecture du code généré impossible")?;
    let source_minuscule = source.to_lowercase();
    if source_minuscule.contains("rand::")
        || source_minuscule.lines().any(|ligne| {
            let ligne = ligne.trim_start();
            ligne.starts_with("use rand ") || ligne.starts_with("use rand::")
        })
    {
        return Ok(
            "Dépendance externe `rand` non déclarée : ne l'ajoute pas; remplace son usage par des positions calculées sans crate externe."
                .to_string(),
        );
    }
    if let Some(token) = TOKENS_INTERDITS
        .iter()
        .find(|token| source_minuscule.contains(**token))
    {
        return Ok(format!(
            "Code refusé par le contrôle de sécurité : token interdit `{token}`."
        ));
    }

    let erreurs_api = erreurs_api_incompatibles(&source_minuscule);
    if !erreurs_api.is_empty() {
        return Ok(format!(
            "API Bevy 0.19 incompatibles détectées :\n{}",
            erreurs_api.join("\n")
        ));
    }

    let sortie = commande_cargo("check", projet)
        .arg("--color")
        .arg("never")
        .output()
        .context("Cargo introuvable pendant la vérification du jeu")?;
    if sortie.status.success() {
        return Ok(String::new());
    }

    let texte = format!(
        "{}\n{}",
        String::from_utf8_lossy(&sortie.stderr),
        String::from_utf8_lossy(&sortie.stdout)
    );
    if texte.contains("no matching package named")
        || texte.contains("failed to download")
        || texte.contains("failed to get")
    {
        bail!(
            "dépendances Bevy indisponibles pour cargo check :\n{}",
            tronquer_diagnostics(&texte, LIMITE_ERREURS_CARACTERES)
        );
    }
    Ok(tronquer_diagnostics(&texte, LIMITE_ERREURS_CARACTERES))
}

pub fn verifier_gameplay(source: &str, description: &str) -> String {
    let demande = normaliser_texte(description);
    let code = source.to_ascii_lowercase();
    let appels_spawn = extraire_appels_spawn(source);
    let mut erreurs = Vec::new();

    for (termes, composants, nom) in ENTITES_JEU {
        if contient_un_terme(&demande, termes)
            && !appels_spawn.iter().any(|appel| {
                composants
                    .iter()
                    .any(|composant| contient_identifiant(appel, composant))
            })
        {
            erreurs.push(format!(
                "Entité demandée absente du démarrage : fais apparaître un composant {nom} avec `commands.spawn(...)`; une déclaration seule ne suffit pas."
            ));
        }
    }

    if contient_un_terme(
        &demande,
        &[
            "plateforme",
            "platformer",
            "platform",
            "saut",
            "sauter",
            "jump",
        ],
    ) && !a_un_saut_jouable(&code)
    {
        erreurs.push(
            "Le jeu de plateforme doit avoir une commande de saut et un mouvement vertical."
                .to_string(),
        );
    }

    if contient_un_terme(
        &demande,
        &["eviter", "evite", "avoid", "dodge", "esquiver", "esquive"],
    ) && !a_une_detection_collision(&code)
    {
        erreurs.push(
            "L'action « éviter » doit avoir une détection de collision ou de chevauchement."
                .to_string(),
        );
    }

    let peche_visible = code.contains("fish") || code.contains("poisson");
    let peche_a_un_effet = [
        "score",
        "caught",
        "catch",
        "fish_count",
        "fishcaught",
        "fish_caught",
        "poisson_attrape",
    ]
    .iter()
    .any(|terme| code.contains(terme));
    if contient_un_terme(&demande, &["pecher", "peche", "fishing", "fish"])
        && (!peche_visible || !peche_a_un_effet)
    {
        erreurs.push(
            "L'action de pêche doit produire un effet mesurable, par exemple un poisson attrapé et un score mis à jour."
                .to_string(),
        );
    }

    erreurs.join("\n")
}

pub fn verifier_api(projet: &Path) -> Result<String> {
    let source = fs::read_to_string(projet.join("src").join("main.rs"))
        .context("lecture du code généré impossible pendant le contrôle des API")?;
    let erreurs = erreurs_api_incompatibles(&source);
    if erreurs.is_empty() {
        Ok(String::new())
    } else {
        Ok(format!(
            "API Bevy 0.19 incompatibles détectées :\n{}",
            erreurs.join("\n")
        ))
    }
}

pub fn verifier_medias(projet: &Path, medias: &OnlineAssets) -> Result<String> {
    let source = fs::read_to_string(projet.join("src").join("main.rs"))
        .context("lecture du code généré impossible pendant la vérification des médias")?;
    let source = source
        .to_ascii_lowercase()
        .chars()
        .filter(|caractere| !caractere.is_whitespace())
        .collect::<String>();
    let erreurs =
        verifier_chargements_autorises(&source, medias.chemin_image(), medias.chemin_audio());
    Ok(erreurs.unwrap_or_default())
}

fn verifier_chargements_autorises(code: &str, image: &str, audio: &str) -> Option<String> {
    let mut reste = code;
    let mut image_chargee = false;
    let mut audio_charge = false;
    while let Some(debut) = reste.find("load(") {
        if !reste[..debut].ends_with("asset_server.") {
            return Some("seuls les appels aux deux médias fournis sont autorisés.".to_string());
        }
        reste = &reste[debut + "load(".len()..];
        let Some(fin) = reste.find('"') else {
            return Some("AssetServer.load doit recevoir un chemin littéral autorisé.".to_string());
        };
        if fin != 0 {
            return Some("AssetServer.load doit recevoir un chemin littéral autorisé.".to_string());
        }
        reste = &reste[1..];
        let Some(fin) = reste.find('"') else {
            return Some("chemin AssetServer.load non terminé.".to_string());
        };
        let chemin = &reste[..fin];
        reste = &reste[fin + 1..];
        if !reste.starts_with(')') {
            return Some("AssetServer.load n'accepte que le chemin littéral seul.".to_string());
        }
        reste = &reste[1..];
        if chemin == image {
            image_chargee = true;
        } else if chemin == audio {
            audio_charge = true;
        } else {
            return Some(format!("chemin AssetServer.load non autorisé : {chemin}"));
        }
    }
    if !image_chargee || !audio_charge {
        return Some(
            "le jeu doit charger l'image et le son fournis avec AssetServer.load.".to_string(),
        );
    }
    None
}

fn erreurs_api_incompatibles(source: &str) -> Vec<String> {
    let source_minuscule = source.to_lowercase();
    let source_compacte = source_minuscule
        .chars()
        .filter(|caractere| !caractere.is_whitespace())
        .collect::<String>();
    let mut erreurs_api = API_INCOMPATIBLES
        .iter()
        .filter(|(api, _, _)| source_compacte.contains(api))
        .map(|(_, nom, remplacement)| {
            format!("- `{nom}` est incompatible; utilise {remplacement}.")
        })
        .collect::<Vec<_>>();
    if contient_struct_litteral(&source_minuscule, "style") {
        erreurs_api.push("- `Style { ... }` est incompatible; utilise `Node { ... }`.".to_string());
    }
    erreurs_api
}

fn extraire_appels_spawn(source: &str) -> Vec<String> {
    let mut appels = Vec::new();
    let mut position = 0;
    while let Some(relative) = source[position..].find(".spawn(") {
        let debut = position + relative + ".spawn(".len();
        let mut profondeur = 1usize;
        let mut dans_chaine = false;
        let mut echappe = false;
        let mut fin_appel = None;

        for (offset, caractere) in source[debut..].char_indices() {
            if dans_chaine {
                if echappe {
                    echappe = false;
                } else if caractere == '\\' {
                    echappe = true;
                } else if caractere == '"' {
                    dans_chaine = false;
                }
                continue;
            }

            match caractere {
                '"' => dans_chaine = true,
                '(' => profondeur += 1,
                ')' => {
                    profondeur -= 1;
                    if profondeur == 0 {
                        fin_appel = Some(debut + offset);
                        break;
                    }
                }
                _ => {}
            }
        }

        let Some(fin) = fin_appel else {
            break;
        };
        appels.push(source[debut..fin].to_ascii_lowercase());
        position = fin + 1;
    }
    appels
}

fn contient_identifiant(source: &str, identifiant: &str) -> bool {
    source
        .split(|caractere: char| !caractere.is_ascii_alphanumeric() && caractere != '_')
        .any(|mot| mot.eq_ignore_ascii_case(identifiant))
}

fn normaliser_texte(texte: &str) -> String {
    texte
        .to_lowercase()
        .chars()
        .map(|caractere| match caractere {
            'à' | 'á' | 'â' | 'ä' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ò' | 'ó' | 'ô' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            autre => autre,
        })
        .collect()
}

fn contient_un_terme(texte: &str, termes: &[&str]) -> bool {
    texte
        .split(|caractere: char| !caractere.is_alphanumeric())
        .any(|mot| termes.contains(&mot))
}

fn a_un_saut_jouable(code: &str) -> bool {
    let touche_saut = [
        "keycode::space",
        "keycode::arrowup",
        "keycode::keyw",
        "keycode::keyz",
        "keycode::up",
    ]
    .iter()
    .any(|touche| code.contains(touche));
    let entree = code.contains("just_pressed(") || code.contains("pressed(");
    let mouvement_vertical = code.contains("translation.y")
        || code.contains("vertical_velocity")
        || code.contains("gravity");
    touche_saut && entree && mouvement_vertical
}

fn a_une_detection_collision(code: &str) -> bool {
    [
        "collid",
        "overlap",
        "intersect",
        "length_squared",
        "distance_squared",
        "distance(",
    ]
    .iter()
    .any(|terme| code.contains(terme))
}

pub fn verifier_runtime(projet: &Path) -> Result<String> {
    let sortie_build = commande_cargo("build", projet)
        .arg("--color")
        .arg("never")
        .output()
        .context("Cargo introuvable pendant la préparation du test runtime")?;
    let diagnostics = format!(
        "{}\n{}",
        String::from_utf8_lossy(&sortie_build.stderr),
        String::from_utf8_lossy(&sortie_build.stdout)
    );
    if !sortie_build.status.success() {
        let texte = diagnostics.to_lowercase();
        if texte.contains("link.exe` not found")
            || texte.contains("linker") && texte.contains("not found")
        {
            bail!(
                "le test runtime nécessite `link.exe` et le Windows SDK (Visual Studio Build Tools, charge de travail « Développement Desktop en C++ »). Installe-les puis relance Forge; échec de `cargo build` :\n{}",
                tronquer_diagnostics(&diagnostics, LIMITE_ERREURS_CARACTERES)
            );
        }
        return Ok(tronquer_diagnostics(
            &diagnostics,
            LIMITE_ERREURS_CARACTERES,
        ));
    }

    let executable = chemin_executable()?;
    if !executable.is_file() {
        bail!(
            "cargo build a réussi mais l'exécutable attendu est absent : {}",
            executable.display()
        );
    }
    executer_borne(&executable, DUREE_TEST_LANCEMENT)
}

fn chemin_executable() -> Result<PathBuf> {
    let cible = match std::env::var_os("CARGO_TARGET_DIR") {
        Some(cible) => {
            let cible = PathBuf::from(cible);
            if cible.is_absolute() {
                cible
            } else {
                std::env::current_dir()?.join(cible)
            }
        }
        None => Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .context("le manifeste Forge doit être dans le dossier du projet")?
            .join("target"),
    };
    Ok(cible
        .join("debug")
        .join(format!("jeu_bevy{}", std::env::consts::EXE_SUFFIX)))
}

fn executer_borne(executable: &Path, duree: Duration) -> Result<String> {
    let mut enfant = Command::new(executable)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("démarrage de {} impossible", executable.display()))?;
    let stdout = match enfant.stdout.take() {
        Some(stdout) => stdout,
        None => {
            let _ = enfant.kill();
            let _ = enfant.wait();
            bail!("capture stdout du jeu impossible");
        }
    };
    let stderr = match enfant.stderr.take() {
        Some(stderr) => stderr,
        None => {
            let _ = enfant.kill();
            let _ = enfant.wait();
            bail!("capture stderr du jeu impossible");
        }
    };
    let lecteur_stdout = match demarrer_lecture(stdout, "forge-runtime-stdout") {
        Ok(lecteur) => lecteur,
        Err(erreur) => {
            let _ = enfant.kill();
            let _ = enfant.wait();
            return Err(erreur);
        }
    };
    let lecteur_stderr = match demarrer_lecture(stderr, "forge-runtime-stderr") {
        Ok(lecteur) => lecteur,
        Err(erreur) => {
            let _ = enfant.kill();
            let _ = enfant.wait();
            return Err(erreur);
        }
    };
    let debut = Instant::now();

    loop {
        let statut = match enfant.try_wait() {
            Ok(statut) => statut,
            Err(erreur) => {
                let _ = enfant.kill();
                let _ = enfant.wait();
                return Err(erreur).context("surveillance du jeu impossible");
            }
        };
        if let Some(statut) = statut {
            let diagnostics = joindre_sorties(lecteur_stdout, lecteur_stderr)?;
            return Ok(tronquer_diagnostics(
                &format!("Le jeu s'est arrêté avant {duree:?} (code {statut}).\n{diagnostics}"),
                LIMITE_ERREURS_CARACTERES,
            ));
        }
        if debut.elapsed() >= duree {
            if let Err(erreur) = enfant.kill() {
                if enfant
                    .try_wait()
                    .context("surveillance du jeu après tentative d'arrêt impossible")?
                    .is_none()
                {
                    return Err(erreur).context("arrêt du jeu après le test impossible");
                }
            }
            enfant
                .wait()
                .context("attente de l'arrêt du jeu impossible")?;
            let diagnostics = joindre_sorties(lecteur_stdout, lecteur_stderr)?;
            if contient_panique(&diagnostics) {
                return Ok(tronquer_diagnostics(
                    &format!("Panique détectée pendant le test runtime.\n{diagnostics}"),
                    LIMITE_ERREURS_CARACTERES,
                ));
            }
            println!("Test runtime réussi : le jeu est resté actif pendant {duree:?}.");
            return Ok(String::new());
        }
        thread::sleep(INTERVALLE_SONDAGE);
    }
}

fn demarrer_lecture<R: Read + Send + 'static>(
    mut lecteur: R,
    nom: &'static str,
) -> Result<JoinHandle<std::io::Result<Vec<u8>>>> {
    Ok(thread::Builder::new()
        .name(nom.to_string())
        .spawn(move || {
            let mut octets = Vec::new();
            lecteur.read_to_end(&mut octets)?;
            Ok(octets)
        })?)
}

fn joindre_sorties(
    stdout: JoinHandle<std::io::Result<Vec<u8>>>,
    stderr: JoinHandle<std::io::Result<Vec<u8>>>,
) -> Result<String> {
    let stdout = stdout
        .join()
        .map_err(|_| anyhow!("thread de capture stdout interrompu"))??;
    let stderr = stderr
        .join()
        .map_err(|_| anyhow!("thread de capture stderr interrompu"))??;
    Ok(format!(
        "{}\n{}",
        String::from_utf8_lossy(&stderr),
        String::from_utf8_lossy(&stdout)
    ))
}

fn contient_panique(diagnostics: &str) -> bool {
    let minuscules = diagnostics.to_lowercase();
    minuscules.contains("panicked at") || minuscules.contains("thread 'main' panicked")
}

#[cfg(test)]
mod diagnostics_tests {
    use super::*;

    #[test]
    fn gameplay_refuse_les_entites_demandees_non_instanciees_et_le_saut_absent() {
        let source = r#"
            #[derive(Component)] struct Chat;
            #[derive(Component)] struct Obstacle;
            #[derive(Component)] struct Humain;
            #[derive(Component)] struct Chien;
            #[derive(Component)] struct Lac;
            fn setup(mut commands: Commands) {
                commands.spawn((Chat,));
            }
            fn update() {
                let _ = (Obstacle, Humain, Chien, Lac);
                println!("Caught a fish");
            }
        "#;
        let description = "Jeu de plateforme : un chat évite les obstacles, les humains et les chiens, puis rejoint un lac pour pêcher.";

        let erreurs = verifier_gameplay(source, description);

        assert!(erreurs.contains("obstacle"));
        assert!(erreurs.contains("humain"));
        assert!(erreurs.contains("chien"));
        assert!(erreurs.contains("lac"));
        assert!(erreurs.contains("saut"));
    }

    #[test]
    fn gameplay_accepte_les_entites_spawn_et_actions_demandees() {
        let source = r#"
            fn setup(mut commands: Commands) {
                commands.spawn((Chat,));
                commands.spawn((Obstacle,));
                commands.spawn((Humain,));
                commands.spawn((Chien,));
                commands.spawn((Lac,));
            }
            fn update(input: Res<ButtonInput<KeyCode>>, mut transform: Query<&mut Transform>) {
                if input.just_pressed(KeyCode::ArrowUp) {
                    transform.translation.y += 1.0;
                }
                let _collision = 1.0_f32.length_squared();
                println!("Caught a fish");
                score.0 += 1;
            }
        "#;
        let description = "Jeu de plateforme : un chat évite les obstacles, les humains et les chiens, puis rejoint un lac pour pêcher.";

        assert!(verifier_gameplay(source, description).is_empty());
    }

    #[test]
    fn medias_bevy_sont_limites_aux_deux_chemins_fournis() {
        let code = r#"fn setup(asset_server: Res<AssetServer>) {
            asset_server.load("forge/background.jpg");
            asset_server.load("forge/soundtrack.ogg");
        }"#;
        let compact = code
            .to_ascii_lowercase()
            .chars()
            .filter(|caractere| !caractere.is_whitespace())
            .collect::<String>();
        assert_eq!(
            verifier_chargements_autorises(
                &compact,
                "forge/background.jpg",
                "forge/soundtrack.ogg",
            ),
            None
        );
        assert!(verifier_chargements_autorises(
            r#"asset_server.load("forge/unknown.png")"#,
            "forge/background.jpg",
            "forge/soundtrack.ogg",
        )
        .is_some());
    }

    #[test]
    fn tronquage_conserve_debut_et_suggestions_finales() {
        let texte = format!("error: {}\nhelp: use Query here", "x".repeat(2000));

        let tronque = tronquer_diagnostics(&texte, LIMITE_ERREURS_CARACTERES);

        assert!(tronque.chars().count() <= LIMITE_ERREURS_CARACTERES);
        assert!(tronque.starts_with("error:"));
        assert!(tronque.contains("help: use Query here"));
    }

    #[test]
    fn detecte_une_panique_runtime() {
        assert!(contient_panique(
            "thread 'main' panicked at src/main.rs:1:1"
        ));
        assert!(!contient_panique("Bevy app started"));
    }
}

fn tronquer_diagnostics(texte: &str, limite: usize) -> String {
    let longueur = texte.chars().count();
    if longueur <= limite {
        return texte.to_string();
    }

    let marqueur = "\n[... sortie tronquée; début et fin conservés ...]\n";
    let budget = limite.saturating_sub(marqueur.chars().count());
    let debut = budget * 2 / 3;
    let fin = budget - debut;
    let prefixe = texte.chars().take(debut).collect::<String>();
    let suffixe = texte
        .chars()
        .skip(longueur.saturating_sub(fin))
        .collect::<String>();
    format!("{prefixe}{marqueur}{suffixe}")
}

fn contient_struct_litteral(source: &str, nom: &str) -> bool {
    let mut debut_recherche = 0;
    while let Some(position) = source[debut_recherche..].find(nom) {
        let debut = debut_recherche + position;
        let caractere_precedent = source[..debut].chars().next_back();
        let nom_isole = caractere_precedent
            .map(|caractere| !caractere.is_ascii_alphanumeric() && caractere != '_')
            .unwrap_or(true);
        let apres_nom = debut + nom.len();
        if nom_isole && source[apres_nom..].trim_start().starts_with('{') {
            return true;
        }
        debut_recherche = apres_nom;
    }
    false
}

pub fn lancer(projet: &Path) -> Result<()> {
    let statut = commande_cargo("run", projet)
        .status()
        .context("lancement impossible : Cargo est introuvable")?;
    if !statut.success() {
        bail!("le jeu Bevy s'est arrêté avec le code {statut}");
    }
    Ok(())
}

fn commande_cargo(action: &str, projet: &Path) -> Command {
    let mut commande = Command::new("cargo");
    commande
        .arg(action)
        .arg("--manifest-path")
        .arg(projet.join("Cargo.toml"));
    if std::env::var_os("CARGO_TARGET_DIR").is_none() {
        let forge = Path::new(env!("CARGO_MANIFEST_DIR"));
        let racine = forge
            .parent()
            .expect("le manifeste Forge doit être dans le dossier du projet");
        commande.env("CARGO_TARGET_DIR", racine.join("target"));
    }
    commande
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_les_operations_sensibles_avant_la_compilation() {
        let projet = std::env::temp_dir().join(format!(
            "forge_bevy_securite_{}",
            crate::util::maintenant_nanos()
        ));
        fs::create_dir_all(projet.join("src")).unwrap();
        fs::write(
            projet.join("src").join("main.rs"),
            "fn main() { let _ = std::process::Command::new(\"cmd\"); }",
        )
        .unwrap();

        let resultat = verifier_avec_cargo(&projet).unwrap();
        assert!(resultat.contains("token interdit"));
        let _ = fs::remove_dir_all(projet);
    }

    #[test]
    fn refuse_rand_sans_lancer_cargo() {
        let projet = std::env::temp_dir().join(format!(
            "forge_bevy_rand_{}",
            crate::util::maintenant_nanos()
        ));
        fs::create_dir_all(projet.join("src")).unwrap();
        fs::write(
            projet.join("src").join("main.rs"),
            "fn main() { let _ = rand::random::<f32>(); }",
        )
        .unwrap();

        let resultat = verifier_avec_cargo(&projet).unwrap();
        assert!(resultat.contains("Dépendance externe `rand` non déclarée"));
        let _ = fs::remove_dir_all(projet);
    }

    #[test]
    fn detecte_les_api_obsoletes_avant_de_demarrer_cargo() {
        let projet = std::env::temp_dir().join(format!(
            "forge_bevy_api_ancienne_{}",
            crate::util::maintenant_nanos()
        ));
        fs::create_dir_all(projet.join("src")).unwrap();
        fs::write(
            projet.join("src").join("main.rs"),
            "fn main() { let _ = Camera2dBundle::default(); }",
        )
        .unwrap();

        let resultat = verifier_avec_cargo(&projet).unwrap();

        assert!(resultat.contains("API Bevy 0.19 incompatibles détectées"));
        let _ = fs::remove_dir_all(projet);
    }

    #[test]
    fn signale_les_api_bevy_obsoletes_avec_leur_remplacement() {
        let erreurs = erreurs_api_incompatibles(
            "fn update(mut commands: Commands) { commands.query::<&Transform>(); let _ = (Style {}, TextBundle {}, TextStyle {}); text.sections; }",
        );

        assert!(erreurs
            .iter()
            .any(|erreur| erreur.contains("paramètre Query")));
        assert!(erreurs.iter().any(|erreur| erreur.contains("TextBundle")));
        assert!(erreurs.iter().any(|erreur| erreur.contains("TextFont")));
        assert!(erreurs.iter().any(|erreur| erreur.contains("Text::new")));
        assert!(erreurs.iter().any(|erreur| erreur.contains("Node")));
    }
}
