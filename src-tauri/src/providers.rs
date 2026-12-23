//! Fournisseurs de métadonnées supplémentaires : bibliothèques locales de Heroic et Lutris,
//! puis IGDB et GOG en ligne. Chacun répond à la même question : « quel est ce jeu ? »
//! à partir d'un préfixe Wine, d'un numéro Steam ou d'un nom approximatif.

use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde_json::Value;

use crate::meta::best_match;

/// Une image : adresse web ou fichier déjà sur le disque.
#[derive(Clone, Debug)]
pub enum Image {
    Url(String),
    File(PathBuf),
}

#[derive(Clone, Debug, Default)]
pub struct Found {
    pub name: String,
    pub steam_id: Option<u32>,
    pub cover: Option<Image>,
    pub hero: Option<Image>,
}

pub struct Query<'a> {
    pub steam_id: Option<u32>,
    pub name: &'a str,
    /// Préfixe Wine du jeu, quand on le connaît (jeux non reconnus).
    pub prefix: Option<&'a Path>,
}

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_default()
}

fn same_dir(a: &Path, b: &Path) -> bool {
    let canon = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    canon(a) == canon(b)
}

// --- Heroic (local) ---------------------------------------------------------

fn heroic_dirs() -> Vec<PathBuf> {
    let h = home();
    [h.join(".config/heroic"), h.join(".var/app/com.heroicgameslauncher.hgl/config/heroic")]
        .into_iter()
        .filter(|d| d.is_dir())
        .collect()
}

/// Jeux des caches de bibliothèque de Heroic (Epic, GOG, Amazon) : objets qui ont `app_name` et `title`.
fn heroic_library(dir: &Path) -> Vec<Value> {
    fn collect(v: &Value, out: &mut Vec<Value>) {
        match v {
            Value::Object(map) => {
                if map.get("app_name").is_some_and(Value::is_string) && map.get("title").is_some_and(Value::is_string) {
                    out.push(v.clone());
                } else {
                    map.values().for_each(|x| collect(x, out));
                }
            }
            Value::Array(items) => items.iter().for_each(|x| collect(x, out)),
            _ => {}
        }
    }
    let mut out = vec![];
    for sub in ["store_cache", "gog_store", "legendaryConfig/legendary", "nile_config"] {
        let Ok(entries) = std::fs::read_dir(dir.join(sub)) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "json")
                && let Ok(text) = std::fs::read_to_string(&path)
                && let Ok(json) = serde_json::from_str::<Value>(&text)
            {
                collect(&json, &mut out);
            }
        }
    }
    out
}

/// Préfixe Wine de chaque jeu Heroic, d'après GamesConfig/<app_name>.json.
fn heroic_prefix(dir: &Path, app_name: &str) -> Option<PathBuf> {
    let text = std::fs::read_to_string(dir.join(format!("GamesConfig/{app_name}.json"))).ok()?;
    let json: Value = serde_json::from_str(&text).ok()?;
    json.get(app_name)?.get("winePrefix")?.as_str().map(PathBuf::from)
}

fn heroic_found(game: &Value) -> Found {
    let url = |k: &str| game.get(k).and_then(Value::as_str).filter(|s| s.starts_with("http")).map(|s| Image::Url(s.to_string()));
    Found {
        name: game["title"].as_str().unwrap_or_default().to_string(),
        steam_id: None,
        cover: url("art_square").or_else(|| url("art_cover")),
        hero: url("art_background").or_else(|| url("art_cover")),
    }
}

pub fn heroic(q: &Query) -> Option<Found> {
    for dir in heroic_dirs() {
        let library = heroic_library(&dir);
        // Correspondance exacte par préfixe d'abord.
        if let Some(prefix) = q.prefix {
            for game in &library {
                let app = game["app_name"].as_str().unwrap_or_default();
                if heroic_prefix(&dir, app).is_some_and(|p| same_dir(&p, prefix)) {
                    return Some(heroic_found(game));
                }
            }
        }
        let titles: Vec<String> = library.iter().map(|g| g["title"].as_str().unwrap_or_default().to_string()).collect();
        if let Some(i) = best_match(q.name, &titles) {
            return Some(heroic_found(&library[i]));
        }
    }
    None
}

// --- Lutris (local) ---------------------------------------------------------

fn lutris_data_dirs() -> Vec<PathBuf> {
    let h = home();
    [h.join(".local/share/lutris"), h.join(".var/app/net.lutris.Lutris/data/lutris")]
        .into_iter()
        .filter(|d| d.join("pga.db").is_file())
        .collect()
}

fn lutris_prefix(data: &Path, configpath: &str) -> Option<PathBuf> {
    let h = home();
    let candidates = [
        h.join(format!(".config/lutris/games/{configpath}.yml")),
        data.join(format!("games/{configpath}.yml")),
        h.join(format!(".var/app/net.lutris.Lutris/config/lutris/games/{configpath}.yml")),
    ];
    for file in candidates {
        if let Ok(text) = std::fs::read_to_string(&file)
            && let Ok(yaml) = serde_yaml::from_str::<serde_yaml::Value>(&text)
            && let Some(prefix) = yaml.get("game").and_then(|g| g.get("prefix")).and_then(|p| p.as_str())
        {
            return Some(PathBuf::from(prefix.replace('~', &h.to_string_lossy())));
        }
    }
    None
}

fn lutris_image(data: &Path, slug: &str, hero: bool) -> Option<Image> {
    let h = home();
    let dirs = if hero {
        vec![data.join("banners"), h.join(".cache/lutris/banners")]
    } else {
        vec![data.join("coverart"), h.join(".cache/lutris/coverart")]
    };
    dirs.into_iter()
        .flat_map(|d| ["jpg", "png"].map(|ext| d.join(format!("{slug}.{ext}"))))
        .find(|p| p.is_file())
        .map(Image::File)
}

pub fn lutris(q: &Query) -> Option<Found> {
    for data in lutris_data_dirs() {
        let Ok(db) = rusqlite::Connection::open_with_flags(data.join("pga.db"), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY) else {
            continue;
        };
        let Ok(mut stmt) = db.prepare("SELECT name, slug, COALESCE(configpath, '') FROM games") else { continue };
        let rows: Vec<(String, String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map(|it| it.flatten().collect())
            .unwrap_or_default();
        let found = |(name, slug, _): &(String, String, String)| Found {
            name: name.clone(),
            steam_id: None,
            cover: lutris_image(&data, slug, false),
            hero: lutris_image(&data, slug, true),
        };
        if let Some(prefix) = q.prefix
            && let Some(row) = rows.iter().find(|(_, _, cfg)| !cfg.is_empty() && lutris_prefix(&data, cfg).is_some_and(|p| same_dir(&p, prefix)))
        {
            return Some(found(row));
        }
        let names: Vec<String> = rows.iter().map(|r| r.0.clone()).collect();
        if let Some(i) = best_match(q.name, &names) {
            return Some(found(&rows[i]));
        }
    }
    None
}

// --- IGDB (en ligne, application Twitch) -----------------------------------

fn token_path() -> PathBuf {
    dirs::cache_dir().unwrap_or_else(|| home().join(".cache")).join("ludusavi-ui/igdb-token.json")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Jeton d'accès Twitch (identifiants client), gardé en cache jusqu'à expiration.
fn igdb_token(client: &reqwest::blocking::Client, id: &str, secret: &str) -> Option<String> {
    if let Ok(text) = std::fs::read_to_string(token_path())
        && let Ok(cached) = serde_json::from_str::<Value>(&text)
        && cached["clientId"].as_str() == Some(id)
        && cached["expiresAt"].as_u64().is_some_and(|t| t > now() + 3600)
    {
        return cached["token"].as_str().map(String::from);
    }
    let resp = client
        .post("https://id.twitch.tv/oauth2/token")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(format!(
            "client_id={}&client_secret={}&grant_type=client_credentials",
            crate::art::urlencode(id),
            crate::art::urlencode(secret)
        ))
        .send()
        .ok()?;
    let body: Value = resp.status().is_success().then(|| resp.json().ok()).flatten()?;
    let token = body["access_token"].as_str()?.to_string();
    let expires = now() + body["expires_in"].as_u64().unwrap_or(3600);
    let path = token_path();
    let _ = std::fs::create_dir_all(path.parent().unwrap());
    let _ = std::fs::write(&path, serde_json::json!({ "clientId": id, "token": token, "expiresAt": expires }).to_string());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Some(token)
}

/// Vérifie les identifiants IGDB saisis dans les réglages.
pub fn igdb_check(id: &str, secret: &str) -> bool {
    let _ = std::fs::remove_file(token_path());
    crate::art::client().is_some_and(|c| igdb_token(&c, id, secret).is_some())
}

fn igdb_image(image_id: Option<&str>, size: &str) -> Option<Image> {
    image_id.map(|id| Image::Url(format!("https://images.igdb.com/igdb/image/upload/{size}/{id}.jpg")))
}

fn igdb_found(game: &Value) -> Found {
    // Numéro Steam parmi les identifiants externes (source 1 = Steam).
    let steam_id = game["external_games"].as_array().and_then(|list| {
        list.iter()
            .find(|e| e["external_game_source"].as_u64() == Some(1) || e["category"].as_u64() == Some(1))
            .and_then(|e| e["uid"].as_str()?.parse().ok())
    });
    let art = game["artworks"].as_array().and_then(|a| a.first()).or_else(|| game["screenshots"].as_array().and_then(|a| a.first()));
    Found {
        name: game["name"].as_str().unwrap_or_default().to_string(),
        steam_id,
        cover: igdb_image(game["cover"]["image_id"].as_str(), "t_cover_big_2x"),
        hero: igdb_image(art.and_then(|a| a["image_id"].as_str()), "t_1080p"),
    }
}

const IGDB_FIELDS: &str = "name, cover.image_id, artworks.image_id, screenshots.image_id, external_games.uid, external_games.category, external_games.external_game_source";

pub fn igdb(q: &Query) -> Option<Found> {
    let ui = crate::settings::read_ui_settings();
    let (id, secret) = (ui.igdb_client_id.trim().to_string(), ui.igdb_client_secret.trim().to_string());
    if id.is_empty() || secret.is_empty() {
        return None;
    }
    let client = crate::art::client()?;
    let token = igdb_token(&client, &id, &secret)?;
    let post = |endpoint: &str, body: String| -> Option<Vec<Value>> {
        let resp = client
            .post(format!("https://api.igdb.com/v4/{endpoint}"))
            .header("Client-ID", &id)
            .bearer_auth(&token)
            .body(body)
            .timeout(Duration::from_secs(10))
            .send()
            .ok()?;
        resp.status().is_success().then(|| resp.json::<Vec<Value>>().ok()).flatten()
    };

    if let Some(steam) = q.steam_id {
        let body = format!("fields {}; where uid = \"{steam}\" & external_game_source = 1; limit 1;", IGDB_FIELDS.split(", ").map(|f| format!("game.{f}")).collect::<Vec<_>>().join(", "));
        if let Some(game) = post("external_games", body).and_then(|r| r.into_iter().next()).and_then(|e| e.get("game").cloned()) {
            let mut found = igdb_found(&game);
            found.steam_id = Some(steam);
            return Some(found);
        }
    }
    let query = q.name.replace('"', " ");
    let results = post("games", format!("search \"{query}\"; fields {IGDB_FIELDS}; limit 10;"))?;
    let names: Vec<String> = results.iter().map(|g| g["name"].as_str().unwrap_or_default().to_string()).collect();
    best_match(q.name, &names).map(|i| igdb_found(&results[i]))
}

// --- GOG (en ligne, sans clé) -----------------------------------------------

pub fn gog(q: &Query) -> Option<Found> {
    let client = crate::art::client()?;
    let url = format!(
        "https://catalog.gog.com/v1/catalog?limit=10&productType=in:game,pack&query=like:{}",
        crate::art::urlencode(q.name)
    );
    let body: Value = client.get(url).send().ok()?.json().ok()?;
    let products = body["products"].as_array()?;
    let names: Vec<String> = products.iter().map(|p| p["title"].as_str().unwrap_or_default().to_string()).collect();
    let product = &products[best_match(q.name, &names)?];
    let id = product["id"].as_str().map(String::from).or_else(|| product["id"].as_u64().map(|n| n.to_string()))?;
    // La fiche produit donne l'image de fond, pour la bannière.
    let hero = client
        .get(format!("https://api.gog.com/products/{id}"))
        .send()
        .ok()
        .and_then(|r| r.json::<Value>().ok())
        .and_then(|d| d["images"]["background"].as_str().map(|s| format!("https:{s}")))
        .map(Image::Url);
    Some(Found {
        name: product["title"].as_str()?.to_string(),
        steam_id: None,
        cover: product["coverVertical"].as_str().map(|s| Image::Url(s.to_string())),
        hero,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Faux dossier personnel avec une bibliothèque Heroic et une base Lutris.
    fn fake_home() -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        let h = home.path();
        let heroic = h.join(".config/heroic");
        std::fs::create_dir_all(heroic.join("store_cache")).unwrap();
        std::fs::create_dir_all(heroic.join("GamesConfig")).unwrap();
        std::fs::write(
            heroic.join("store_cache/legendary_library.json"),
            r#"{"library":[{"app_name":"Fennec","title":"Rocket Fennec","art_square":"https://x/sq.jpg","art_cover":"https://x/cover.jpg"}]}"#,
        )
        .unwrap();
        let prefix = h.join("Games/Heroic/Prefixes/default/Rocket Fennec");
        std::fs::create_dir_all(&prefix).unwrap();
        std::fs::write(
            heroic.join("GamesConfig/Fennec.json"),
            format!(r#"{{"Fennec":{{"winePrefix":"{}"}}}}"#, prefix.display()),
        )
        .unwrap();

        let lutris = h.join(".local/share/lutris");
        std::fs::create_dir_all(lutris.join("coverart")).unwrap();
        std::fs::write(lutris.join("coverart/hollow-knight.jpg"), b"jpg").unwrap();
        let db = rusqlite::Connection::open(lutris.join("pga.db")).unwrap();
        db.execute_batch(
            "CREATE TABLE games (name TEXT, slug TEXT, configpath TEXT);
             INSERT INTO games VALUES ('Hollow Knight', 'hollow-knight', 'hollow-knight-123');",
        )
        .unwrap();
        std::fs::create_dir_all(h.join(".config/lutris/games")).unwrap();
        std::fs::write(h.join(".config/lutris/games/hollow-knight-123.yml"), "game:\n  prefix: ~/Games/hollow-knight\n").unwrap();
        std::fs::create_dir_all(h.join("Games/hollow-knight")).unwrap();
        home
    }

    #[test]
    fn local_libraries() {
        let home = fake_home();
        // SAFETY: test isolé, un seul fil lit HOME ici.
        unsafe { std::env::set_var("HOME", home.path()) };
        let h = home.path();

        let by_prefix = heroic(&Query { steam_id: None, name: "zzz", prefix: Some(&h.join("Games/Heroic/Prefixes/default/Rocket Fennec")) }).unwrap();
        assert_eq!(by_prefix.name, "Rocket Fennec");
        assert!(matches!(by_prefix.cover, Some(Image::Url(ref u)) if u.ends_with("sq.jpg")));
        assert_eq!(heroic(&Query { steam_id: None, name: "RocketFennec", prefix: None }).unwrap().name, "Rocket Fennec");

        let by_prefix = lutris(&Query { steam_id: None, name: "zzz", prefix: Some(&h.join("Games/hollow-knight")) }).unwrap();
        assert_eq!(by_prefix.name, "Hollow Knight");
        assert!(matches!(by_prefix.cover, Some(Image::File(_))));
        assert!(lutris(&Query { steam_id: None, name: "Silksong", prefix: None }).is_none());
    }

    #[test]
    #[ignore = "réseau"]
    fn gog_online() {
        let found = gog(&Query { steam_id: None, name: "Disco Elysium", prefix: None }).unwrap();
        assert!(found.name.starts_with("Disco Elysium"), "{}", found.name);
        assert!(found.cover.is_some() && found.hero.is_some());
    }
}
