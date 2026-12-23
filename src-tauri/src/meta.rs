//! Fournisseurs de métadonnées : d'où viennent le nom et les images d'un jeu.
//! L'ordre et l'activation se règlent dans l'interface (Apparence › Métadonnées).
//! Aucun ne sait où un jeu range ses sauvegardes : ils ne servent qu'à nommer et illustrer.

use serde_json::{Value, json};

use crate::{
    providers::{self, Found, Image, Query},
    settings::{self, ProviderSetting},
};

pub const STEAM: &str = "steam";
pub const HEROIC: &str = "heroic";
pub const LUTRIS: &str = "lutris";
pub const IGDB: &str = "igdb";
pub const GOG: &str = "gog";
pub const STEAMGRIDDB: &str = "steamgriddb";
pub const VNDB: &str = "vndb";

/// Ordre conseillé : sources locales et exactes d'abord, recherches par nom ensuite.
pub fn default_providers() -> Vec<ProviderSetting> {
    [(STEAM, true), (HEROIC, true), (LUTRIS, true), (IGDB, false), (GOG, true), (STEAMGRIDDB, true), (VNDB, false)]
        .into_iter()
        .map(|(id, enabled)| ProviderSetting { id: id.into(), enabled })
        .collect()
}

/// Fournisseurs actifs, dans l'ordre choisi. Un fournisseur ajouté dans une version plus
/// récente est inséré à sa place conseillée, désactivé s'il demande une clé.
pub fn enabled() -> Vec<String> {
    let mut list = settings::read_ui_settings().providers;
    for (i, d) in default_providers().into_iter().enumerate() {
        if !list.iter().any(|p| p.id == d.id) {
            list.insert(i.min(list.len()), d);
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

/// Meilleur candidat : nom identique, sinon celui qui ressemble le plus (le plus court qui contient la requête).
pub fn best_match(query: &str, names: &[String]) -> Option<usize> {
    let q = normalize(query);
    if let Some(i) = names.iter().position(|n| normalize(n) == q) {
        return Some(i);
    }
    names
        .iter()
        .enumerate()
        .filter(|(_, n)| similar(query, n))
        .min_by_key(|(_, n)| normalize(n).len().abs_diff(q.len()))
        .map(|(i, _)| i)
}

pub fn steamgriddb_search(client: &reqwest::blocking::Client, key: &str, name: &str) -> Option<(u64, String)> {
    let url = format!("https://www.steamgriddb.com/api/v2/search/autocomplete/{}", crate::art::urlencode(name));
    let resp = client.get(url).bearer_auth(key).send().ok()?;
    let body: Value = resp.status().is_success().then(|| resp.json().ok()).flatten()?;
    let list = body["data"].as_array()?;
    let names: Vec<String> = list.iter().map(|g| g["name"].as_str().unwrap_or_default().to_string()).collect();
    let i = best_match(name, &names)?;
    Some((list[i]["id"].as_u64()?, names[i].clone()))
}

/// VNDB (visual novels) : titre et image de couverture.
pub fn vndb_search(client: &reqwest::blocking::Client, name: &str) -> Option<(String, Option<String>)> {
    let body = json!({ "filters": ["search", "=", name], "fields": "title, image.url", "results": 5 });
    let resp = client.post("https://api.vndb.org/kana/vn").json(&body).send().ok()?;
    let body: Value = resp.status().is_success().then(|| resp.json().ok()).flatten()?;
    let list = body["results"].as_array()?;
    let names: Vec<String> = list.iter().map(|v| v["title"].as_str().unwrap_or_default().to_string()).collect();
    let i = best_match(name, &names)?;
    Some((names[i].clone(), list[i]["image"]["url"].as_str().map(String::from)))
}

/// Demande à un fournisseur ce qu'il sait du jeu. Steam est traité à part (noms en lot, images par numéro).
pub fn ask(provider: &str, q: &Query) -> Option<Found> {
    match provider {
        HEROIC => providers::heroic(q),
        LUTRIS => providers::lutris(q),
        IGDB => providers::igdb(q),
        GOG => providers::gog(q),
        STEAMGRIDDB => {
            let key = settings::read_ui_settings().steam_grid_db_key;
            if key.trim().is_empty() {
                return None;
            }
            let client = crate::art::client()?;
            steamgriddb_search(&client, key.trim(), q.name).map(|(_, name)| Found { name, ..Default::default() })
        }
        VNDB => {
            let client = crate::art::client()?;
            vndb_search(&client, q.name).map(|(name, cover)| Found { name, cover: cover.map(Image::Url), ..Default::default() })
        }
        _ => None,
    }
}

/// Identifie un jeu hors Steam (nom de dossier, préfixe) selon les fournisseurs actifs.
/// Rend ce qui a été trouvé et le fournisseur qui l'a donné.
pub fn identify(q: &Query) -> Option<(Found, String)> {
    enabled()
        .into_iter()
        .filter(|p| p != STEAM)
        .find_map(|p| ask(&p, q).filter(|f| !f.name.is_empty()).map(|f| (f, p)))
}
