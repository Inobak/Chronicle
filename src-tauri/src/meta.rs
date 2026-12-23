//! Fournisseurs de métadonnées : d'où viennent le nom et les images d'un jeu.
//! L'ordre et l'activation se règlent dans l'interface (Apparence › Métadonnées).
//! Aucun ne sait où un jeu range ses sauvegardes : ils ne servent qu'à nommer et illustrer.

use serde_json::{Value, json};

use crate::settings::{self, ProviderSetting};

pub const STEAM: &str = "steam";
pub const STEAMGRIDDB: &str = "steamgriddb";
pub const VNDB: &str = "vndb";

pub fn default_providers() -> Vec<ProviderSetting> {
    vec![
        ProviderSetting { id: STEAM.into(), enabled: true },
        ProviderSetting { id: STEAMGRIDDB.into(), enabled: true },
        ProviderSetting { id: VNDB.into(), enabled: false },
    ]
}

/// Fournisseurs actifs, dans l'ordre choisi. Un fournisseur inconnu est ignoré,
/// un fournisseur ajouté dans une version plus récente arrive désactivé à la fin.
pub fn enabled() -> Vec<String> {
    let mut list = settings::read_ui_settings().providers;
    for d in default_providers() {
        if !list.iter().any(|p| p.id == d.id) {
            list.push(ProviderSetting { enabled: false, ..d });
        }
    }
    list.into_iter().filter(|p| p.enabled).map(|p| p.id).collect()
}

fn normalize(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Un résultat de recherche par nom n'est retenu que s'il ressemble au nom cherché,
/// pour ne pas baptiser un dossier avec le premier jeu venu.
pub fn similar(query: &str, found: &str) -> bool {
    let (a, b) = (normalize(query), normalize(found));
    !a.is_empty() && !b.is_empty() && (a == b || (a.len() >= 5 && b.contains(&a)) || (b.len() >= 5 && a.contains(&b)))
}

pub fn steamgriddb_search(client: &reqwest::blocking::Client, key: &str, name: &str) -> Option<(u64, String)> {
    let url = format!("https://www.steamgriddb.com/api/v2/search/autocomplete/{}", crate::art::urlencode(name));
    let resp = client.get(url).bearer_auth(key).send().ok()?;
    let body: Value = resp.status().is_success().then(|| resp.json().ok()).flatten()?;
    let first = body["data"].as_array()?.first()?;
    Some((first["id"].as_u64()?, first["name"].as_str()?.to_string()))
}

/// VNDB (visual novels) : titre et image de couverture.
pub fn vndb_search(client: &reqwest::blocking::Client, name: &str) -> Option<(String, Option<String>)> {
    let body = json!({ "filters": ["search", "=", name], "fields": "title, image.url", "results": 1 });
    let resp = client.post("https://api.vndb.org/kana/vn").json(&body).send().ok()?;
    let body: Value = resp.status().is_success().then(|| resp.json().ok()).flatten()?;
    let first = body["results"].as_array()?.first()?;
    Some((first["title"].as_str()?.to_string(), first["image"]["url"].as_str().map(String::from)))
}

/// Nom d'un jeu hors Steam à partir d'un nom de dossier, selon les fournisseurs actifs.
/// Rend le nom trouvé et le fournisseur qui l'a donné.
pub fn name_from_folder(guess: &str) -> Option<(String, &'static str)> {
    let client = crate::art::client()?;
    let key = settings::read_ui_settings().steam_grid_db_key;
    for provider in enabled() {
        match provider.as_str() {
            STEAMGRIDDB if !key.trim().is_empty() => {
                if let Some((_, name)) = steamgriddb_search(&client, key.trim(), guess).filter(|(_, n)| similar(guess, n)) {
                    return Some((name, STEAMGRIDDB));
                }
            }
            VNDB => {
                if let Some((name, _)) = vndb_search(&client, guess).filter(|(n, _)| similar(guess, n)) {
                    return Some((name, VNDB));
                }
            }
            _ => {}
        }
    }
    None
}
