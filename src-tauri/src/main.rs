// Interface « Chronologie » pour Ludusavi.
// Toute la logique de scan, de sauvegarde et de restauration vient de la crate `ludusavi`
// (le même code que le binaire officiel) : seule l'interface change.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

use base64::Engine;
use ludusavi::{
    api::{Finality, Ludusavi, parameters},
    lang::TRANSLATOR,
    path::StrictPath,
    resource::{ResourceFile, config::Config, manifest::Manifest},
};
use serde_json::{Value, json};

#[derive(Default)]
struct AppState {
    manifest: Mutex<Option<Manifest>>,
}

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}

fn api_err(e: ludusavi::prelude::Error) -> String {
    TRANSLATOR.handle_error(&e)
}

fn load_config() -> CmdResult<Config> {
    Config::load().map_err(api_err)
}

/// Le manifeste fait plusieurs dizaines de Mo : on le charge une fois.
/// Pas de mise à jour réseau ici : on lit celui que Ludusavi a déjà téléchargé.
fn manifest(state: &AppState, config: &Config) -> Manifest {
    let mut guard = state.manifest.lock().unwrap();
    if guard.is_none() {
        *guard = Some(Manifest::load().unwrap_or_default());
    }
    guard.as_ref().unwrap().clone().with_extensions(config)
}

fn with_backup_dir(config: &Config, dir: &StrictPath) -> Config {
    let mut config = config.clone();
    config.backup.path = dir.clone();
    config
}

fn distinct_dirs(config: &Config) -> Vec<(String, StrictPath)> {
    let mut dirs = vec![("backup".to_string(), config.backup.path.clone())];
    if config.restore.path.render() != config.backup.path.render() {
        dirs.push(("restore".to_string(), config.restore.path.clone()));
    }
    dirs
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> CmdResult<T> + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(err)?
}

fn systemd_timer() -> Value {
    let out = std::process::Command::new("systemctl")
        .args([
            "--user",
            "show",
            "ludusavi-backup.timer",
            "-p",
            "ActiveState,NextElapseUSecRealtime,LastTriggerUSec",
            "--timestamp=unix",
        ])
        .output();
    let Ok(out) = out else { return Value::Null };
    let mut map = serde_json::Map::new();
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        if let Some((k, v)) = line.split_once('=') {
            let v = v.trim();
            let parsed = v
                .strip_prefix('@')
                .and_then(|s| s.parse::<i64>().ok())
                .map(Value::from)
                .unwrap_or_else(|| Value::from(v));
            map.insert(k.to_string(), parsed);
        }
    }
    // Timer monotone (OnUnitActiveSec) : systemd ne donne pas d'heure réelle, on la calcule.
    if map.get("NextElapseUSecRealtime").and_then(|v| v.as_i64()).is_none()
        && let Some(next) = monotonic_next_elapse()
    {
        map.insert("NextElapseUSecRealtime".into(), Value::from(next));
    }
    Value::Object(map)
}

fn monotonic_next_elapse() -> Option<i64> {
    let out = std::process::Command::new("busctl")
        .args([
            "--user",
            "get-property",
            "org.freedesktop.systemd1",
            "/org/freedesktop/systemd1/unit/ludusavi_2dbackup_2etimer",
            "org.freedesktop.systemd1.Timer",
            "NextElapseUSecMonotonic",
        ])
        .output()
        .ok()?;
    let usec: i64 = String::from_utf8_lossy(&out.stdout).trim().strip_prefix("t ")?.parse().ok()?;
    if usec <= 0 {
        return None;
    }
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: clock_gettime écrit seulement dans `ts`.
    if unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) } != 0 {
        return None;
    }
    let mono_now = ts.tv_sec as i64 * 1_000_000 + ts.tv_nsec as i64 / 1000;
    Some(chrono::Utc::now().timestamp() + (usec - mono_now) / 1_000_000)
}

#[tauri::command]
async fn get_config() -> CmdResult<Value> {
    blocking(|| {
        let config = load_config()?;
        Ok(json!({
            "config": serde_json::to_value(&config).map_err(err)?,
            "configPath": Config::path().render(),
            "backupPath": config.backup.path.render(),
            "restorePath": config.restore.path.render(),
            "timer": systemd_timer(),
        }))
    })
    .await
}

/// Liste les sauvegardes de chaque dossier (sauvegarde et restauration, s'ils diffèrent).
#[tauri::command]
async fn list_backups(state: tauri::State<'_, AppState>) -> CmdResult<Value> {
    let config = load_config()?;
    let manifest = manifest(&state, &config);
    blocking(move || {
        let mut result = vec![];
        for (role, dir) in distinct_dirs(&config) {
            let app = Ludusavi::new(with_backup_dir(&config, &dir), manifest.clone());
            let output = app
                .list_backups(parameters::ListBackups::default())
                .map(|x| serde_json::to_value(x).unwrap_or(Value::Null))
                .unwrap_or_else(|e| json!({ "error": api_err(e) }));
            result.push(json!({ "role": role, "dir": dir.render(), "output": output }));
        }
        Ok(Value::Array(result))
    })
    .await
}

/// Aperçu de sauvegarde : ne lit que les données des jeux, n'écrit rien.
#[tauri::command]
async fn scan(state: tauri::State<'_, AppState>) -> CmdResult<Value> {
    let config = load_config()?;
    let manifest = manifest(&state, &config);
    blocking(move || {
        let mut app = Ludusavi::new(config, manifest);
        let output = app
            .back_up(parameters::BackUp {
                finality: Finality::Preview,
                ..Default::default()
            })
            .map_err(api_err)?;
        serde_json::to_value(output).map_err(err)
    })
    .await
}

#[tauri::command]
async fn back_up(state: tauri::State<'_, AppState>, games: Vec<String>) -> CmdResult<Value> {
    let config = load_config()?;
    let manifest = manifest(&state, &config);
    blocking(move || {
        let mut app = Ludusavi::new(config, manifest);
        let output = app
            .back_up(parameters::BackUp {
                games,
                finality: Finality::Final,
                ..Default::default()
            })
            .map_err(api_err)?;
        serde_json::to_value(output).map_err(err)
    })
    .await
}

#[tauri::command]
async fn restore(
    state: tauri::State<'_, AppState>,
    game: String,
    dir: String,
    backup: Option<String>,
    preview: bool,
) -> CmdResult<Value> {
    let config = load_config()?;
    let manifest = manifest(&state, &config);
    blocking(move || {
        let config = with_backup_dir(&config, &StrictPath::new(dir));
        let mut app = Ludusavi::new(config, manifest);
        let output = app
            .restore(parameters::Restore {
                games: vec![game],
                backup,
                finality: if preview { Finality::Preview } else { Finality::Final },
                ..Default::default()
            })
            .map_err(api_err)?;
        serde_json::to_value(output).map_err(err)
    })
    .await
}

/// Identifiants Steam des jeux, pour retrouver jaquettes et bannières.
#[tauri::command]
async fn game_meta(state: tauri::State<'_, AppState>, games: Vec<String>) -> CmdResult<Value> {
    let config = load_config()?;
    let manifest = manifest(&state, &config);
    let mut map = serde_json::Map::new();
    for name in games {
        let game = manifest.0.get(&name);
        let steam = game.and_then(|g| g.steam.id);
        let custom = config.custom_games.iter().any(|c| c.name == name);
        map.insert(
            name.clone(),
            json!({ "steamId": steam, "custom": custom, "display": config.display_name(&name) }),
        );
    }
    Ok(Value::Object(map))
}

fn steam_cache_roots() -> Vec<PathBuf> {
    let home = std::env::var("HOME").unwrap_or_default();
    [
        ".local/share/Steam/appcache/librarycache",
        ".steam/steam/appcache/librarycache",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam/appcache/librarycache",
    ]
    .iter()
    .map(|p| Path::new(&home).join(p))
    .filter(|p| p.is_dir())
    .collect()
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

/// Image d'un jeu : d'abord le cache local de Steam (hors ligne), sinon le CDN public de Steam.
#[tauri::command]
async fn artwork(steam_id: u32, kind: String) -> CmdResult<Option<String>> {
    blocking(move || {
        let (names, remote): (&[&str], &str) = match kind.as_str() {
            "hero" => (&["library_hero.jpg"], "library_hero.jpg"),
            _ => (&["library_600x900.jpg", "library_capsule.jpg"], "library_600x900.jpg"),
        };
        for root in steam_cache_roots() {
            if let Some(path) = find_named(&root.join(steam_id.to_string()), names, 1)
                && let Ok(bytes) = std::fs::read(&path)
            {
                let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
                return Ok(Some(format!("data:image/jpeg;base64,{b64}")));
            }
        }
        Ok(Some(format!(
            "https://shared.cloudflare.steamstatic.com/store_item_assets/steam/apps/{steam_id}/{remote}"
        )))
    })
    .await
}

#[tauri::command]
fn open_path(path: String) -> CmdResult<()> {
    let target = Path::new(&path);
    let target = if target.is_file() {
        target.parent().unwrap_or(target)
    } else {
        target
    };
    std::process::Command::new("xdg-open")
        .arg(target)
        .spawn()
        .map(|_| ())
        .map_err(err)
}

fn main() {
    // Même rôle que l'option `--config` de Ludusavi : utile pour essayer une autre config.
    if let Some(dir) = std::env::var_os("LUDUSAVI_CONFIG_DIR") {
        *ludusavi::prelude::CONFIG_DIR.lock().unwrap() = Some(PathBuf::from(dir));
    }
    tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            get_config,
            list_backups,
            scan,
            back_up,
            restore,
            game_meta,
            artwork,
            open_path
        ])
        .run(tauri::generate_context!())
        .expect("erreur au lancement de Ludusavi");
}
