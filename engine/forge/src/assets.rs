//! Recherche et téléchargement borné de médias réutilisables depuis Wikimedia Commons.

use crate::util;
use anyhow::{anyhow, bail, Context, Result};
use reqwest::blocking::{Client, Response};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::time::Duration;
use url::Url;

const COMMONS_API: &str = "https://commons.wikimedia.org/w/api.php";
const USER_AGENT: &str = "ForgeGameGenerator/0.2 (licensed asset fetcher)";
const TIMEOUT: Duration = Duration::from_secs(10);
const MAX_SEARCH_RESULTS: usize = 6;
const MAX_DOWNLOAD_ATTEMPTS: usize = 3;
const MAX_IMAGE_BYTES: usize = 4 * 1024 * 1024;
const MAX_AUDIO_BYTES: usize = 6 * 1024 * 1024;

#[derive(Clone, Serialize, Deserialize)]
struct Media {
    path: String,
    title: String,
    artist: String,
    license: String,
    license_url: String,
    page_url: String,
    #[serde(skip)]
    bytes: Vec<u8>,
}

pub struct OnlineAssets {
    background: Media,
    soundtrack: Media,
}

impl OnlineAssets {
    pub fn chercher(description: &str) -> Result<Self> {
        let client = Client::builder()
            .user_agent(USER_AGENT)
            .timeout(TIMEOUT)
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                if attempt.previous().len() >= 3 || !url_wikimedia_autorisee(attempt.url()) {
                    attempt.stop()
                } else {
                    attempt.follow()
                }
            }))
            .build()
            .context("création du client Wikimedia impossible")?;
        let requete = requete_courte(description);
        println!("Recherche d'images et de sons librement réutilisables...");

        std::thread::scope(|scope| {
            let client_image = client.clone();
            let requetes_image = [
                format!("{requete} game background filetype:bitmap"),
                "game background CC0 filetype:bitmap".to_string(),
            ];
            let image = scope
                .spawn(move || chercher_media(&client_image, &requetes_image, TypeMedia::Image));

            let client_audio = client.clone();
            let requetes_audio = [
                format!("{requete} game ambience filetype:audio"),
                "ambient music CC0 filetype:audio".to_string(),
            ];
            let audio = scope
                .spawn(move || chercher_media(&client_audio, &requetes_audio, TypeMedia::Audio));

            let background = image
                .join()
                .map_err(|_| anyhow!("recherche d'image interrompue"))??;
            let soundtrack = audio
                .join()
                .map_err(|_| anyhow!("recherche audio interrompue"))??;
            Ok(Self {
                background,
                soundtrack,
            })
        })
    }

    pub fn prompt_bevy(&self) -> String {
        format!(
            "- Image téléchargée : `{}`
  Charge-la avec `AssetServer` et affiche-la comme arrière-plan ou élément visuel.
- Audio téléchargé : `{}`
  Charge-le avec `AudioPlayer::new(asset_server.load(...))` et joue-le avec `PlaybackSettings`.
Les deux fichiers sont déjà dans `assets/`; utilise réellement les deux et n'ajoute pas d'autres dépendances.",
            self.background.path, self.soundtrack.path
        )
    }

    pub fn chemin_image(&self) -> &str {
        &self.background.path
    }

    pub fn chemin_audio(&self) -> &str {
        &self.soundtrack.path
    }

    /// Métadonnées des médias téléchargés, pour l'historique.
    pub fn infos(&self) -> (InfoMedia, InfoMedia) {
        (
            self.background.to_info(),
            self.soundtrack.to_info(),
        )
    }

    #[cfg(test)]
    pub fn pour_test(image: &str, audio: &str) -> Self {
        let media = |path: &str, title: &str| Media {
            path: path.to_string(),
            title: title.to_string(),
            artist: "Test".to_string(),
            license: "CC0 1.0".to_string(),
            license_url: "https://creativecommons.org/publicdomain/zero/1.0/".to_string(),
            page_url: "https://commons.wikimedia.org/wiki/File:Test".to_string(),
            bytes: Vec::new(),
        };
        Self {
            background: media(image, "image-test"),
            soundtrack: media(audio, "audio-test"),
        }
    }

    pub fn prompt_godot(&self) -> String {
        format!(
            "- Image à utiliser : `res://assets/{}`
- Son à utiliser : `res://assets/{}`
Les deux chemins sont déjà présents dans le projet. Charge-les avec `load()` et utilise-les réellement.",
            self.background.path, self.soundtrack.path
        )
    }

    pub fn ecrire_dans(&self, projet: &Path) -> Result<()> {
        fs::create_dir_all(projet)
            .with_context(|| format!("création de {} impossible", projet.display()))?;
        for media in [&self.background, &self.soundtrack] {
            let chemin = util::destination_sortie(projet, &format!("assets/{}", media.path))?;
            if let Some(parent) = chemin.parent() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("création de {} impossible", parent.display()))?;
            }
            fs::write(&chemin, &media.bytes)
                .with_context(|| format!("écriture de {} impossible", chemin.display()))?;
        }

        let credits = format!(
            "Médias provenant de Wikimedia Commons; licences vérifiées lors du téléchargement.\n\
             Image: {}\nAuteur: {}\nLicence: {} ({})\nSource: {}\n\n\
             Audio: {}\nAuteur: {}\nLicence: {} ({})\nSource: {}\n",
            self.background.title,
            self.background.artist,
            self.background.license,
            self.background.license_url,
            self.background.page_url,
            self.soundtrack.title,
            self.soundtrack.artist,
            self.soundtrack.license,
            self.soundtrack.license_url,
            self.soundtrack.page_url
        );
        let chemin = util::destination_sortie(projet, "ASSET_CREDITS.txt")?;
        fs::write(&chemin, credits)
            .with_context(|| format!("écriture de {} impossible", chemin.display()))?;
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum TypeMedia {
    Image,
    Audio,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct InfoMedia {
    pub chemin: String,
    pub titre: String,
    pub auteur: String,
    pub licence: String,
    pub url_licence: String,
    pub url_page: String,
}

impl Media {
    fn to_info(&self) -> InfoMedia {
        InfoMedia {
            chemin: self.path.clone(),
            titre: self.title.clone(),
            auteur: self.artist.clone(),
            licence: self.license.clone(),
            url_licence: self.license_url.clone(),
            url_page: self.page_url.clone(),
        }
    }
}

struct Candidat {
    title: String,
    media_url: String,
    page_url: String,
    mime: String,
    license: String,
    license_url: String,
    artist: String,
}

fn chercher_media(client: &Client, requetes: &[String], type_media: TypeMedia) -> Result<Media> {
    let mut telechargements_echoues = Vec::new();
    let mut tentatives = 0;
    for requete in requetes {
        if tentatives >= MAX_DOWNLOAD_ATTEMPTS {
            break;
        }
        let reponse = client
            .get(COMMONS_API)
            .query(&[
                ("action", "query"),
                ("generator", "search"),
                ("gsrsearch", requete.as_str()),
                ("gsrnamespace", "6"),
                ("gsrlimit", "6"),
                ("prop", "imageinfo"),
                ("iiprop", "url|mime|extmetadata"),
                ("iiurlwidth", "512"),
                ("format", "json"),
                ("formatversion", "2"),
            ])
            .send()
            .and_then(|reponse| reponse.error_for_status())
            .and_then(|reponse| reponse.json::<Value>())
            .context("recherche Wikimedia Commons impossible");
        let reponse = match reponse {
            Ok(reponse) => reponse,
            Err(erreur) => {
                telechargements_echoues.push(util::tronquer(&erreur.to_string(), 160));
                continue;
            }
        };
        let Some(pages) = reponse.pointer("/query/pages").and_then(Value::as_array) else {
            continue;
        };
        for candidat in pages.iter().take(MAX_SEARCH_RESULTS).filter_map(|page| {
            candidat(page, type_media)
                .filter(|candidat| licence_reutilisable(&candidat.license, &candidat.license_url))
        }) {
            let Some(extension) = extension_valide(&candidat.mime, &candidat.title, type_media)
            else {
                continue;
            };
            if tentatives >= MAX_DOWNLOAD_ATTEMPTS {
                break;
            }
            tentatives += 1;
            let max_octets = match type_media {
                TypeMedia::Image => MAX_IMAGE_BYTES,
                TypeMedia::Audio => MAX_AUDIO_BYTES,
            };
            match telecharger(client, &candidat.media_url, extension, max_octets) {
                Ok(bytes) => {
                    if !signature_valide(&bytes, extension) {
                        telechargements_echoues.push(format!(
                            "{} : signature de fichier invalide",
                            candidat.title
                        ));
                        continue;
                    }
                    let chemin = match type_media {
                        TypeMedia::Image => format!("forge/background.{extension}"),
                        TypeMedia::Audio => format!("forge/soundtrack.{extension}"),
                    };
                    println!("Média Commons sélectionné : {}", candidat.title);
                    return Ok(Media {
                        path: chemin,
                        title: candidat.title,
                        artist: candidat.artist,
                        license: candidat.license,
                        license_url: candidat.license_url,
                        page_url: candidat.page_url,
                        bytes,
                    });
                }
                Err(erreur) => telechargements_echoues.push(format!(
                    "{} : {}",
                    candidat.title,
                    util::tronquer(&erreur.to_string(), 160)
                )),
            }
        }
    }

    let type_texte = match type_media {
        TypeMedia::Image => "image",
        TypeMedia::Audio => "son",
    };
    let details = if telechargements_echoues.is_empty() {
        "aucun résultat libre et compatible".to_string()
    } else {
        telechargements_echoues.join("; ")
    };
    bail!("impossible de trouver un {type_texte} Commons réutilisable : {details}")
}

fn candidat(page: &Value, type_media: TypeMedia) -> Option<Candidat> {
    let info = page.get("imageinfo")?.as_array()?.first()?;
    let metadata = info.get("extmetadata")?;
    let title = page.get("title")?.as_str()?.to_string();
    let mime = info.get("mime")?.as_str()?.to_ascii_lowercase();
    let raw_url = match type_media {
        TypeMedia::Image => info
            .get("thumburl")
            .and_then(Value::as_str)
            .or_else(|| info.get("url").and_then(Value::as_str))?,
        TypeMedia::Audio => info.get("url")?.as_str()?,
    };
    let page_url = info.get("descriptionurl")?.as_str()?;
    if !licence_reelle(page_url) {
        return None;
    }
    let license = metadata
        .pointer("/LicenseShortName/value")
        .and_then(Value::as_str)?
        .to_string();
    let license_url = metadata
        .pointer("/LicenseUrl/value")
        .and_then(Value::as_str)
        .and_then(lien_licence_securise)?;
    let artist = metadata
        .pointer("/Artist/value")
        .and_then(Value::as_str)
        .map(texte_sans_html)
        .unwrap_or_else(|| "Auteur non indiqué".to_string());

    Some(Candidat {
        title,
        media_url: raw_url.to_string(),
        page_url: page_url.to_string(),
        mime,
        license,
        license_url,
        artist,
    })
}

fn licence_reutilisable(nom: &str, url: &str) -> bool {
    let Ok(adresse) = Url::parse(url) else {
        return false;
    };
    if adresse.scheme() != "https"
        || adresse.host_str() != Some("creativecommons.org")
        || !adresse.username().is_empty()
        || adresse.password().is_some()
        || adresse.port_or_known_default() != Some(443)
    {
        return false;
    }
    let chemin = adresse.path().to_ascii_lowercase();
    let nom = nom.to_ascii_lowercase();
    let segments = chemin
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect::<Vec<_>>();
    let base = if segments.len() == 4 && segments[3].starts_with("deed.") {
        &segments[..3]
    } else {
        &segments[..]
    };
    (base.len() == 3
        && base[0] == "publicdomain"
        && base[1] == "zero"
        && base[2] == "1.0"
        && nom.contains("cc0"))
        || (base.len() == 3
            && base[0] == "licenses"
            && base[1] == "by"
            && matches!(base[2], "1.0" | "2.0" | "2.5" | "3.0" | "4.0")
            && nom.starts_with("cc by ")
            && !nom.contains("sa")
            && !nom.contains("nc")
            && !nom.contains("nd"))
}

fn lien_licence_securise(url: &str) -> Option<String> {
    let mut adresse = Url::parse(url).ok()?;
    let port_valide = match adresse.scheme() {
        "http" => adresse.port_or_known_default() == Some(80),
        "https" => adresse.port_or_known_default() == Some(443),
        _ => false,
    };
    if adresse.host_str() != Some("creativecommons.org")
        || !adresse.username().is_empty()
        || adresse.password().is_some()
        || !port_valide
    {
        return None;
    }
    adresse.set_scheme("https").ok()?;
    Some(adresse.to_string())
}

fn extension_valide(mime: &str, title: &str, type_media: TypeMedia) -> Option<&'static str> {
    match type_media {
        TypeMedia::Image if mime == "image/jpeg" => Some("jpg"),
        TypeMedia::Image if mime == "image/png" => Some("png"),
        TypeMedia::Audio
            if (mime == "audio/ogg" || mime == "application/ogg")
                && title.to_ascii_lowercase().ends_with(".ogg") =>
        {
            Some("ogg")
        }
        TypeMedia::Audio
            if (mime == "audio/wav" || mime == "audio/x-wav")
                && title.to_ascii_lowercase().ends_with(".wav") =>
        {
            Some("wav")
        }
        _ => None,
    }
}

fn telecharger(client: &Client, url: &str, extension: &str, max_octets: usize) -> Result<Vec<u8>> {
    let url = Url::parse(url).context("URL de média Commons invalide")?;
    if !url_media_autorisee(&url) {
        bail!("hôte de média non autorisé");
    }
    let reponse = client
        .get(url)
        .send()
        .context("téléchargement du média Commons impossible")?
        .error_for_status()
        .context("le serveur a refusé le média Commons")?;
    if reponse
        .content_length()
        .is_some_and(|taille| taille > max_octets as u64)
    {
        bail!("le média dépasse la limite de {max_octets} octets");
    }
    let content_type = reponse
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|valeur| valeur.to_str().ok())
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    let content_type_valide = match extension {
        "jpg" => content_type == "image/jpeg",
        "png" => content_type == "image/png",
        "ogg" => content_type == "audio/ogg" || content_type == "application/ogg",
        "wav" => content_type == "audio/wav" || content_type == "audio/x-wav",
        _ => false,
    };
    if !content_type_valide {
        bail!("type de contenu distant inattendu : {content_type}");
    }

    lire_octets_bornes(reponse, max_octets)
}

fn url_wikimedia_autorisee(url: &Url) -> bool {
    url.scheme() == "https"
        && matches!(
            url.host_str(),
            Some("commons.wikimedia.org" | "upload.wikimedia.org" | "thumb.wikimedia.org")
        )
        && url.username().is_empty()
        && url.password().is_none()
        && url.port_or_known_default() == Some(443)
}

fn url_media_autorisee(url: &Url) -> bool {
    url_wikimedia_autorisee(url)
        && matches!(
            url.host_str(),
            Some("upload.wikimedia.org" | "thumb.wikimedia.org")
        )
}

fn lire_octets_bornes(reponse: Response, max_octets: usize) -> Result<Vec<u8>> {
    let mut octets = Vec::new();
    reponse
        .take(max_octets.saturating_add(1) as u64)
        .read_to_end(&mut octets)
        .context("lecture du média impossible")?;
    if octets.len() > max_octets {
        bail!("le média dépasse la limite de {max_octets} octets");
    }
    Ok(octets)
}

fn signature_valide(octets: &[u8], extension: &str) -> bool {
    match extension {
        "jpg" => octets.starts_with(&[0xff, 0xd8, 0xff]),
        "png" => octets.starts_with(b"\x89PNG\r\n\x1a\n"),
        "ogg" => octets.starts_with(b"OggS"),
        "wav" => octets.len() >= 12 && &octets[..4] == b"RIFF" && &octets[8..12] == b"WAVE",
        _ => false,
    }
}

fn licence_reelle(url: &str) -> bool {
    Url::parse(url).is_ok_and(|adresse| {
        adresse.scheme() == "https"
            && adresse.host_str() == Some("commons.wikimedia.org")
            && adresse.username().is_empty()
            && adresse.password().is_none()
            && adresse.port_or_known_default() == Some(443)
    })
}

fn texte_sans_html(html: &str) -> String {
    let texte = scraper::Html::parse_fragment(html)
        .root_element()
        .text()
        .collect::<Vec<_>>()
        .join(" ");
    let texte = texte.split_whitespace().collect::<Vec<_>>().join(" ");
    util::tronquer(&texte, 200)
}

fn requete_courte(description: &str) -> String {
    let mots = description
        .split_whitespace()
        .take(10)
        .collect::<Vec<_>>()
        .join(" ");
    util::tronquer(&mots, 120)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepte_seulement_cc0_et_cc_by_sans_restrictions() {
        assert!(licence_reutilisable(
            "CC0 1.0",
            "https://creativecommons.org/publicdomain/zero/1.0/"
        ));
        assert!(licence_reutilisable(
            "CC0",
            "https://creativecommons.org/publicdomain/zero/1.0/deed.en"
        ));
        assert!(licence_reutilisable(
            "CC BY 4.0",
            "https://creativecommons.org/licenses/by/4.0/"
        ));
        assert!(licence_reutilisable(
            "CC BY 3.0",
            "https://creativecommons.org/licenses/by/3.0"
        ));
        assert!(!licence_reutilisable(
            "CC BY-SA 4.0",
            "https://creativecommons.org/licenses/by-sa/4.0/"
        ));
        assert!(!licence_reutilisable(
            "CC BY-NC 4.0",
            "https://creativecommons.org/licenses/by-nc/4.0/"
        ));
        assert!(!licence_reutilisable(
            "CC BY 4.0",
            "https://evil.example/?next=https://creativecommons.org/licenses/by/4.0/"
        ));
        assert_eq!(
            lien_licence_securise("http://creativecommons.org/publicdomain/zero/1.0/deed.en"),
            Some("https://creativecommons.org/publicdomain/zero/1.0/deed.en".to_string())
        );
    }

    #[test]
    fn autorise_uniquement_les_formats_et_signatures_attendus() {
        assert_eq!(
            extension_valide("image/jpeg", "art.jpg", TypeMedia::Image),
            Some("jpg")
        );
        assert_eq!(
            extension_valide("application/ogg", "music.ogg", TypeMedia::Audio),
            Some("ogg")
        );
        assert_eq!(
            extension_valide("application/ogg", "music.opus", TypeMedia::Audio),
            None
        );
        assert!(signature_valide(b"OggS\0", "ogg"));
        assert!(!signature_valide(b"not audio", "ogg"));
    }

    #[test]
    fn limite_les_liens_de_credit_a_commons() {
        assert!(licence_reelle(
            "https://commons.wikimedia.org/wiki/File:sample.ogg"
        ));
        assert!(!licence_reelle("https://example.com/license"));
    }

    #[test]
    fn les_media_restent_sur_les_hotes_https_commons_autorises() {
        assert!(
            Url::parse("https://thumb.wikimedia.org/wikipedia/commons/thumb/file.png")
                .is_ok_and(|url| url_media_autorisee(&url))
        );
        assert!(
            !Url::parse("https://example.com/file.png").is_ok_and(|url| url_media_autorisee(&url))
        );
        assert!(!Url::parse("http://upload.wikimedia.org/file.png")
            .is_ok_and(|url| url_media_autorisee(&url)));
    }

    #[test]
    fn copie_les_medias_et_leurs_credits_dans_le_projet() {
        let projet =
            std::env::temp_dir().join(format!("forge_media_test_{}", util::maintenant_nanos()));
        OnlineAssets::pour_test("forge/background.jpg", "forge/soundtrack.ogg")
            .ecrire_dans(&projet)
            .unwrap();

        assert!(projet.join("assets/forge/background.jpg").is_file());
        assert!(projet.join("assets/forge/soundtrack.ogg").is_file());
        assert!(fs::read_to_string(projet.join("ASSET_CREDITS.txt"))
            .unwrap()
            .contains("https://commons.wikimedia.org/wiki/File:Test"));
        let _ = fs::remove_dir_all(projet);
    }
}
