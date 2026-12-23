//! Jaquettes et bannières.
//!
//! Ordre de recherche, avec un cache disque persistant (~/.cache/ludusavi-ui/art) :
//! 1. le cache disque ;
//! 2. le cache local de Steam (appcache/librarycache) ;
//! 3. SteamGridDB, si une clé d'API est configurée (marche aussi pour les jeux hors Steam) ;
//! 4. le CDN public de Steam.

use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use base64::Engine;
use serde_json::Value;

use crate::{CmdResult, blocking, err, settings};

const MISS_TTL: Duration = Duration::from_secs(7 * 24 * 3600);

fn cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("ludusavi-ui/art")
}

fn slug(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    s.split('-').filter(|x| !x.is_empty()).collect::<Vec<_>>().join("-")
}

fn data_uri(bytes: &[u8]) -> String {
    let mime = if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.len() > 12 && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "image/jpeg"
    };
    format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes))
}

fn is_image(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\xFF\xD8") || bytes.starts_with(b"\x89PNG") || (bytes.len() > 12 && &bytes[8..12] == b"WEBP")
}

fn steam_cache_roots() -> Vec<PathBuf> {
    let Some(home) = dirs::home_dir() else { return vec![] };
    let mut roots: Vec<PathBuf> = [
        ".local/share/Steam/appcache/librarycache",
        ".steam/steam/appcache/librarycache",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam/appcache/librarycache",
        "Library/Application Support/Steam/appcache/librarycache",
    ]
    .iter()
    .map(|p| home.join(p))
    .collect();
    if cfg!(windows) {
        roots.push(PathBuf::from(r"C:\Program Files (x86)\Steam\appcache\librarycache"));
    }
    // Dossiers Steam déclarés dans la config (installation ailleurs que par défaut).
    if let Ok(config) = crate::load_config() {
        for root in &config.roots {
            if let (ludusavi::resource::config::Root::Steam(_), Ok(p)) = (root, root.path().interpret()) {
                roots.push(PathBuf::from(p).join("appcache/librarycache"));
            }
        }
    }
    roots.retain(|p| p.is_dir());
    roots.dedup();
    roots
}

fn find_named(dir: &Path, names: &[&str], depth: u8) -> Option<PathBuf> {
    for name in names {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    if depth == 0 {
        return None;
    }
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        if entry.path().is_dir()
            && let Some(found) = find_named(&entry.path(), names, depth - 1)
        {
            return Some(found);
        }
    }
    None
}

pub(crate) fn client() -> Option<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent("chronicle")
        .build()
        .ok()
}

fn download(client: &reqwest::blocking::Client, url: &str) -> Option<Vec<u8>> {
    let resp = client.get(url).send().ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let bytes = resp.bytes().ok()?.to_vec();
    is_image(&bytes).then_some(bytes)
}

fn steamgriddb(client: &reqwest::blocking::Client, key: &str, steam_id: Option<u32>, name: &str, hero: bool) -> Option<Vec<u8>> {
    let api = "https://www.steamgriddb.com/api/v2";
    let get = |url: String| -> Option<Value> {
        let resp = client.get(url).bearer_auth(key).send().ok()?;
        resp.status().is_success().then(|| resp.json::<Value>().ok()).flatten()
    };
    let target = match steam_id {
        Some(id) => format!("steam/{id}"),
        None => {
            let (id, found) = crate::meta::steamgriddb_search(client, key, name)?;
            if !crate::meta::similar(name, &found) {
                return None;
            }
            format!("game/{id}")
        }
    };
    let query = if hero {
        format!("{api}/heroes/{target}?dimensions=1920x620,3840x1240")
    } else {
        format!("{api}/grids/{target}?dimensions=600x900&types=static")
    };
    let found = get(query)?;
    let url = found["data"].as_array()?.first()?["url"].as_str()?.to_string();
    download(client, &url)
}

pub(crate) fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn steam_local(steam_id: u32, hero: bool) -> Option<Vec<u8>> {
    let names: &[&str] = if hero { &["library_hero.jpg"] } else { &["library_600x900.jpg", "library_capsule.jpg"] };
    steam_cache_roots()
        .into_iter()
        .find_map(|root| find_named(&root.join(steam_id.to_string()), names, 1).and_then(|p| std::fs::read(p).ok()))
}

fn steam_store_image(client: &reqwest::blocking::Client, id: u32, hero: bool) -> Option<Vec<u8>> {
    let url = format!("https://store.steampowered.com/api/appdetails?appids={id}");
    let body: Value = client.get(url).send().ok()?.json().ok()?;
    let data = body.get(id.to_string())?.get("data")?;
    let field = if hero { "background_raw" } else { "header_image" };
    let image = data.get(field).or_else(|| data.get("header_image"))?.as_str()?;
    download(client, image)
}

fn fetch(client: &reqwest::blocking::Client, image: Option<crate::providers::Image>) -> Option<Vec<u8>> {
    match image? {
        crate::providers::Image::Url(url) => download(client, &url),
        crate::providers::Image::File(path) => std::fs::read(path).ok().filter(|b| is_image(b)),
    }
}

/// Consulte les fournisseurs actifs dans l'ordre choisi. Le cache local de Steam passe
/// toujours en premier : il ne coûte rien et ne sort pas de la machine.
fn lookup(steam_id: Option<u32>, name: &str, hero: bool) -> Option<Vec<u8>> {
    if let Some(id) = steam_id
        && let Some(bytes) = steam_local(id, hero)
    {
        return Some(bytes);
    }
    let client = client()?;
    let key = settings::read_ui_settings().steam_grid_db_key;
    let query = crate::providers::Query { steam_id, name, prefix: None };
    for provider in crate::meta::enabled() {
        let found = match provider.as_str() {
            crate::meta::STEAM => steam_id.and_then(|id| {
                let file = if hero { "library_hero.jpg" } else { "library_600x900.jpg" };
                download(&client, &format!("https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/{id}/{file}"))
                    // Jeux récents : les images de bibliothèque n'ont pas d'adresse fixe ; la boutique donne la bannière.
                    .or_else(|| steam_store_image(&client, id, hero))
            }),
            crate::meta::STEAMGRIDDB if !key.trim().is_empty() => steamgriddb(&client, key.trim(), steam_id, name, hero),
            // Recherches par nom : seulement pour les jeux sans numéro Steam, sauf IGDB qui sait chercher par numéro.
            crate::meta::IGDB => crate::meta::ask(&provider, &query).and_then(|f| fetch(&client, if hero { f.hero } else { f.cover })),
            p if steam_id.is_none() => crate::meta::ask(p, &query).and_then(|f| fetch(&client, if hero { f.hero } else { f.cover })),
            _ => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

#[tauri::command]
pub async fn artwork(steam_id: Option<u32>, name: String, kind: String) -> CmdResult<Option<String>> {
    blocking(move || {
        let hero = kind == "hero";
        let key = match steam_id {
            Some(id) => format!("steam-{id}"),
            None => format!("name-{}", slug(&name)),
        };
        let dir = cache_dir();
        let file = dir.join(format!("{key}-{}.img", if hero { "hero" } else { "cover" }));
        let miss = file.with_extension("miss");

        if let Ok(bytes) = std::fs::read(&file) {
            return Ok(Some(data_uri(&bytes)));
        }
        if let Ok(meta) = std::fs::metadata(&miss)
            && meta
                .modified()
                .ok()
                .and_then(|m| SystemTime::now().duration_since(m).ok())
                .is_some_and(|age| age < MISS_TTL)
        {
            return Ok(None);
        }

        let _ = std::fs::create_dir_all(&dir);
        match lookup(steam_id, &name, hero) {
            Some(bytes) => {
                let _ = std::fs::write(&file, &bytes);
                let _ = std::fs::remove_file(&miss);
                Ok(Some(data_uri(&bytes)))
            }
            None => {
                let _ = std::fs::write(&miss, b"");
                Ok(None)
            }
        }
    })
    .await
}

#[tauri::command]
pub async fn clear_artwork_cache() -> CmdResult<()> {
    blocking(|| {
        let dir = cache_dir();
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(err)?;
        }
        Ok(())
    })
    .await
}
