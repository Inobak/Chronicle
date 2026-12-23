//! Jeux non reconnus : dossiers de sauvegarde trouvés dans les préfixes Wine/Proton
//! (et, sous Windows, dans le dossier de l'utilisateur) qu'aucun jeu connu
//! (manifeste ou jeu personnalisé) ne revendique.
//!
//! Ludusavi ne sait sauvegarder que les jeux décrits dans son manifeste. Ici on fait
//! l'inverse : on parcourt les emplacements de sauvegarde habituels de chaque préfixe
//! et on propose ce qui reste. Rien n'est ajouté sans action de l'utilisateur.

use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use ludusavi::{
    path::StrictPath,
    resource::config::{Config, Root},
};
use serde_json::{Value, json};

use crate::{AppState, CmdResult, blocking, load_config};

/// Dossiers qui ne sont pas des sauvegardes de jeux (Wine, moteurs, lanceurs, caches).
const NOISE: &[&str] = &[
    "microsoft", "temp", "tmp", "unity", "unrealengine", "crashdumps", "crashreportclient", "packages",
    "wine", "mozilla", "google", "nvidia", "nvidia corporation", "d3dscache", "cef", "steam", "epicgameslauncher",
    "epic games", "ubisoft game launcher", "origin", "ea desktop", "electronic arts", "gog.com", "galaxy",
    "openal", "fontconfig", "cache", "caches", "logs", "log", "squirrel", "comms", "connecteddevicesplatform",
    "programs", "history", "inetcache", "inetcookies", "virtualstore", "fontcache", "ieupdate", "peerdistrepub",
    "crashpad", "chromium", "electron", "discord", "amd", "intel", "vulkan", "dxvk", "vkd3d", "mesa_shader_cache",
    "nvidiacorporation", "gamebar", "xboxapp", "apple computer", "adobe", "java", ".net", "dotnet", "mono",
    "battle.net", "blizzard entertainment", "gameanalytics", "unity technologies", "squirrel.windows", "crashreporter", "sentry", "rockstar games launcher", "riot games", "paradox interactive launcher",
];

/// Sous-dossiers de Documents qui appartiennent à l'utilisateur, pas aux jeux.
const DOCUMENTS_NOISE: &[&str] = &["downloads", "music", "pictures", "videos", "templates", "desktop", "my games", "my music", "my pictures", "my videos"];

fn is_noise(name: &str) -> bool {
    let lower = name.to_lowercase();
    NOISE.contains(&lower.as_str()) || lower.starts_with('.') || lower.ends_with(".tmp")
}

fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_default()
}

/// Préfixes Wine à parcourir : sources de type « Préfixe Wine », compatdata de Steam,
/// et les dossiers de préfixes connus d'Hydra et Heroic même s'ils ne sont pas dans les sources.
fn prefixes(config: &Config) -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = vec![];
    let glob = |pattern: &str| -> Vec<PathBuf> {
        StrictPath::new(pattern.to_string())
            .glob()
            .into_iter()
            .filter_map(|p| p.interpret().ok().map(PathBuf::from))
            .collect()
    };
    for root in &config.roots {
        let Ok(path) = root.path().interpret() else { continue };
        match root {
            Root::OtherWine(_) => candidates.extend(glob(&path)),
            Root::Steam(_) => candidates.extend(glob(&format!("{path}/steamapps/compatdata/*/pfx"))),
            _ => {}
        }
    }
    let h = home();
    for pattern in [
        ".config/hydralauncher/wine-prefixes/*",
        ".config/hydralauncher-native/wine-prefixes/*",
        "Games/Heroic/Prefixes/default/*",
        "Games/Heroic/Prefixes/*",
    ] {
        candidates.extend(glob(&format!("{}/{pattern}", h.display())));
    }

    let mut seen = HashSet::new();
    candidates
        .into_iter()
        .filter(|p| p.join("drive_c").is_dir())
        .filter(|p| seen.insert(p.canonicalize().unwrap_or_else(|_| p.clone())))
        .collect()
}

/// Numéro Steam tiré du nom du préfixe : `5228920`, `5228920.ancien-…`, ou `compatdata/5228920/pfx`.
fn steam_id_of(prefix: &Path) -> Option<u32> {
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let own = name(prefix);
    let base = if own == "pfx" { prefix.parent().map(name).unwrap_or_default() } else { own };
    let digits: String = base.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok().filter(|id| *id > 0)
}

fn list_dirs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else { return vec![] };
    let mut out: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

fn file_name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

/// Chemin au format de Ludusavi (« / » partout), pour comparer avec ses résultats.
fn norm(p: &Path) -> String {
    let s = p.to_string_lossy().to_string();
    if cfg!(windows) { s.replace('\\', "/") } else { s }
}

/// Dossiers candidats dans un préfixe, aux emplacements de sauvegarde habituels sous Windows.
fn candidate_dirs(prefix: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for user in list_dirs(&prefix.join("drive_c/users")) {
        if file_name(&user).eq_ignore_ascii_case("public") {
            continue;
        }
        out.extend(user_dirs(&user, false));
    }
    out
}

/// Emplacements de sauvegarde d'un dossier utilisateur Windows. Sur un vrai Windows (`native`),
/// Roaming, Local et la racine de Documents contiennent surtout des applications : on s'en tient
/// aux dossiers propres aux jeux.
fn user_dirs(user: &Path, native: bool) -> Vec<PathBuf> {
    let mut out = vec![];
    {
        let appdata = user.join("AppData");
        // LocalLow/<Éditeur>/<Jeu> : convention Unity.
        for company in list_dirs(&appdata.join("LocalLow")) {
            if is_noise(&file_name(&company)) {
                continue;
            }
            let games: Vec<_> = list_dirs(&company).into_iter().filter(|g| !is_noise(&file_name(g))).collect();
            if games.is_empty() {
                out.push(company);
            } else {
                out.extend(games);
            }
        }
        if !native {
            for sub in ["Roaming", "Local"] {
                out.extend(list_dirs(&appdata.join(sub)).into_iter().filter(|d| !is_noise(&file_name(d))));
            }
        }
        for docs in ["Documents", "My Documents"] {
            let docs = user.join(docs);
            out.extend(list_dirs(&docs.join("My Games")).into_iter().filter(|d| !is_noise(&file_name(d))));
            if !native {
                out.extend(list_dirs(&docs).into_iter().filter(|d| {
                    let n = file_name(d).to_lowercase();
                    !DOCUMENTS_NOISE.contains(&n.as_str()) && !is_noise(&n)
                }));
            }
        }
        out.extend(list_dirs(&user.join("Saved Games")).into_iter().filter(|d| !is_noise(&file_name(d))));
    }
    out
}

struct Stats {
    files: u64,
    bytes: u64,
    modified: Option<SystemTime>,
}

fn stats(dir: &Path) -> Stats {
    let mut s = Stats { files: 0, bytes: 0, modified: None };
    for entry in walkdir::WalkDir::new(dir).max_depth(8).into_iter().flatten().take(20_000) {
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        s.files += 1;
        s.bytes += meta.len();
        if let Ok(m) = meta.modified() {
            s.modified = Some(s.modified.map_or(m, |old| old.max(m)));
        }
    }
    s
}

/// Nom lisible tiré d'un nom de dossier : `BrickByBrick` → `Brick By Brick`.
fn humanize(raw: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = raw.replace(['_', '-'], " ").chars().collect();
    for (i, c) in chars.iter().enumerate() {
        if i > 0 && c.is_uppercase() && chars[i - 1].is_lowercase() {
            out.push(' ');
        }
        out.push(*c);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

// --- Noms Steam ------------------------------------------------------------

fn names_cache_path() -> PathBuf {
    dirs::cache_dir().unwrap_or_else(|| home().join(".cache")).join("ludusavi-ui/steam-names.json")
}

fn read_names() -> BTreeMap<u32, String> {
    std::fs::read_to_string(names_cache_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Nom depuis un appmanifest_<id>.acf de Steam, sans réseau.
fn local_steam_name(id: u32, config: &Config) -> Option<String> {
    let mut libraries = vec![home().join(".local/share/Steam"), home().join(".var/app/com.valvesoftware.Steam/.local/share/Steam")];
    if cfg!(windows) {
        libraries.push(PathBuf::from(r"C:\Program Files (x86)\Steam"));
    }
    for root in &config.roots {
        if let (Root::Steam(_), Ok(p)) = (root, root.path().interpret()) {
            libraries.push(PathBuf::from(p));
        }
    }
    for lib in libraries {
        // Bibliothèques secondaires listées dans libraryfolders.vdf.
        let mut steamapps = vec![lib.join("steamapps")];
        if let Ok(vdf) = std::fs::read_to_string(lib.join("steamapps/libraryfolders.vdf")) {
            for line in vdf.lines() {
                let line = line.trim();
                if let Some(rest) = line.strip_prefix("\"path\"") {
                    steamapps.push(PathBuf::from(rest.trim().trim_matches('"')).join("steamapps"));
                }
            }
        }
        for dir in steamapps {
            if let Ok(acf) = std::fs::read_to_string(dir.join(format!("appmanifest_{id}.acf"))) {
                for line in acf.lines() {
                    if let Some(rest) = line.trim().strip_prefix("\"name\"") {
                        return Some(rest.trim().trim_matches('"').to_string());
                    }
                }
            }
        }
    }
    None
}

/// Nom depuis la boutique Steam. Les réponses sont gardées en cache, les échecs aussi (chaîne vide).
fn store_steam_name(id: u32) -> Option<String> {
    let client = crate::art::client()?;
    let url = format!("https://store.steampowered.com/api/appdetails?appids={id}&filters=basic");
    let body: Value = client.get(url).timeout(Duration::from_secs(8)).send().ok()?.json().ok()?;
    body.get(id.to_string())?.get("data")?.get("name")?.as_str().map(String::from)
}

fn steam_names(ids: &[u32], config: &Config) -> BTreeMap<u32, String> {
    let mut cache = read_names();
    let mut changed = false;
    for id in ids {
        if cache.contains_key(id) {
            continue;
        }
        let name = local_steam_name(*id, config).or_else(|| store_steam_name(*id)).unwrap_or_default();
        cache.insert(*id, name);
        changed = true;
    }
    if changed {
        let path = names_cache_path();
        let _ = std::fs::create_dir_all(path.parent().unwrap());
        let _ = std::fs::write(path, serde_json::to_string_pretty(&cache).unwrap_or_default());
    }
    cache.into_iter().filter(|(id, name)| ids.contains(id) && !name.is_empty()).collect()
}

// --- Commande ---------------------------------------------------------------

/// `claimed` : chemins des fichiers que l'analyse attribue déjà à un jeu connu.
/// `ignored` : dossiers que l'utilisateur a choisi d'ignorer.
#[tauri::command]
pub async fn discover_unknown(state: tauri::State<'_, AppState>, claimed: Vec<String>, ignored: Vec<String>) -> CmdResult<Value> {
    let config = load_config()?;
    let manifest = crate::manifest(&state, &config);
    blocking(move || {
        // Jeux du manifeste par numéro Steam : leur préfixe est déjà décrit, on n'y cherche rien.
        let known_ids: HashSet<u32> = manifest.0.values().filter_map(|g| g.steam.id).collect();
        let custom_paths: Vec<String> = config
            .custom_games
            .iter()
            .flat_map(|g| g.files.iter().cloned())
            .filter_map(|f| StrictPath::new(f).interpret().ok())
            .collect();
        let ignored: HashSet<String> = ignored.into_iter().collect();
        let claimed_by = |dir: &str| {
            let prefix = format!("{dir}/");
            claimed.iter().chain(custom_paths.iter()).any(|c| c == dir || c.starts_with(&prefix) || dir.starts_with(&format!("{c}/")))
        };

        struct Found {
            prefix: Option<PathBuf>,
            steam_id: Option<u32>,
            dirs: Vec<(PathBuf, Stats)>,
        }
        let mut found: Vec<Found> = vec![];
        // Préfixes Wine, puis (sous Windows) le dossier de l'utilisateur lui-même.
        let mut places: Vec<(Option<PathBuf>, Vec<PathBuf>)> =
            prefixes(&config).into_iter().map(|p| { let dirs = candidate_dirs(&p); (Some(p), dirs) }).collect();
        if cfg!(windows) {
            places.push((None, user_dirs(&home(), true)));
        }
        for (prefix, candidates) in places {
            let steam_id = prefix.as_deref().and_then(steam_id_of);
            if steam_id.is_some_and(|id| known_ids.contains(&id)) {
                continue;
            }
            let dirs: Vec<(PathBuf, Stats)> = candidates
                .into_iter()
                .filter_map(|d| {
                    let key = norm(&d);
                    if ignored.contains(&key) || claimed_by(&key) {
                        return None;
                    }
                    let s = stats(&d);
                    (s.files > 0).then_some((d, s))
                })
                .collect();
            if !dirs.is_empty() {
                found.push(Found { prefix, steam_id, dirs });
            }
        }

        let ids: Vec<u32> = if crate::meta::enabled().iter().any(|p| p == crate::meta::STEAM) {
            found.iter().filter_map(|f| f.steam_id).collect()
        } else {
            vec![]
        };
        let names = steam_names(&ids, &config);
        let millis = |t: Option<SystemTime>| t.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64);

        let mut out = vec![];
        for f in found {
            // Préfixe propre à un jeu (numéro Steam) : un seul jeu, tous ses dossiers ensemble.
            // Sinon, un jeu par dossier.
            let groups: Vec<Vec<(PathBuf, Stats)>> = if f.steam_id.is_some() { vec![f.dirs] } else { f.dirs.into_iter().map(|d| vec![d]).collect() };
            for group in groups {
                let main = group.iter().max_by_key(|(_, s)| s.bytes).map(|(d, _)| d.clone()).unwrap();
                let guess = humanize(&file_name(&main));
                let mut steam_id = f.steam_id.filter(|id| names.contains_key(id));
                let (name, source) = match f.steam_id.and_then(|id| names.get(&id).cloned()) {
                    Some(name) => (name, Some(crate::meta::STEAM.to_string())),
                    None => {
                        let q = crate::providers::Query { steam_id: None, name: &guess, prefix: f.prefix.as_deref() };
                        match crate::meta::identify(&q) {
                            Some((found, source)) => {
                                steam_id = steam_id.or(found.steam_id);
                                (found.name, Some(source))
                            }
                            None => (guess.clone(), None),
                        }
                    }
                };
                out.push(json!({
                    "id": norm(&main),
                    "name": name,
                    "folderName": guess,
                    "nameSource": source,
                    "steamId": steam_id,
                    "prefix": f.prefix.as_deref().map(norm),
                    "bytes": group.iter().map(|(_, s)| s.bytes).sum::<u64>(),
                    "files": group.iter().map(|(_, s)| s.files).sum::<u64>(),
                    "modified": group.iter().filter_map(|(_, s)| millis(s.modified)).max(),
                    "paths": group.iter().map(|(d, s)| json!({ "path": norm(d), "bytes": s.bytes, "files": s.files })).collect::<Vec<_>>(),
                }));
            }
        }
        out.sort_by_key(|g| std::cmp::Reverse(g["modified"].as_u64().unwrap_or(0)));
        Ok(Value::Array(out))
    })
    .await
}
