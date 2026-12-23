// Chronicle : interface chronologique pour le moteur de sauvegarde Ludusavi.
// Toute la logique de scan, de sauvegarde et de restauration vient de la crate `ludusavi`
// (le même code que le binaire officiel) : seule l'interface change.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod art;
mod autostart;
mod cloud;
mod discover;
mod headless;
mod meta;
mod providers;
mod settings;
mod tray;

use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

use ludusavi::{
    api::{Finality, Ludusavi, parameters},
    lang::TRANSLATOR,
    path::StrictPath,
    resource::{ResourceFile, config::Config, manifest::Manifest},
};
use serde_json::{Value, json};

#[derive(Default)]
pub(crate) struct AppState {
    manifest: Mutex<Option<Manifest>>,
}

pub(crate) type CmdResult<T> = Result<T, String>;

pub(crate) fn err(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}

pub(crate) fn api_err(e: ludusavi::prelude::Error) -> String {
    TRANSLATOR.handle_error(&e)
}

pub(crate) fn load_config() -> CmdResult<Config> {
    Config::load().map_err(api_err)
}

/// Le manifeste fait plusieurs dizaines de Mo : on le charge une fois.
/// La mise à jour est faite par `chronicle backup` ; ici on ne télécharge que s'il manque.
pub(crate) fn manifest(state: &AppState, config: &Config) -> Manifest {
    let mut guard = state.manifest.lock().unwrap();
    if guard.is_none() {
        // On a fresh install there is no database yet: download it once.
        let loaded = Manifest::load().or_else(|_| {
            headless::update_manifest(&mut config.clone());
            Manifest::load()
        });
        match loaded {
            Ok(x) => *guard = Some(x),
            Err(_) => return Manifest::default().with_extensions(config),
        }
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

pub(crate) async fn blocking<T: Send + 'static>(f: impl FnOnce() -> CmdResult<T> + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(err)?
}

/// Timer systemd `ludusavi-backup.timer` (Linux). Ailleurs, pas de sauvegarde planifiée connue.
#[cfg(not(target_os = "linux"))]
fn systemd_timer() -> Value {
    Value::Null
}

#[cfg(target_os = "linux")]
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

#[cfg(target_os = "linux")]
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
    let ui = settings::read_ui_settings();
    let mut map = serde_json::Map::new();
    for name in games {
        let game = manifest.0.get(&name);
        let steam = game.and_then(|g| g.steam.id).or_else(|| ui.steam_ids.get(&name).copied());
        let custom = config.custom_games.iter().any(|c| c.name == name);
        map.insert(
            name.clone(),
            json!({ "steamId": steam, "custom": custom, "display": config.display_name(&name) }),
        );
    }
    Ok(Value::Object(map))
}

#[tauri::command]
fn open_path(path: String) -> CmdResult<()> {
    let target = Path::new(&path);
    let target = if target.is_file() {
        target.parent().unwrap_or(target)
    } else {
        target
    };
    // L'Explorateur ne comprend pas les « / » que Ludusavi met dans ses chemins.
    #[cfg(windows)]
    let target = PathBuf::from(target.to_string_lossy().replace('/', "\\"));
    #[cfg(windows)]
    let opener = "explorer";
    #[cfg(target_os = "macos")]
    let opener = "open";
    #[cfg(not(any(windows, target_os = "macos")))]
    let opener = "xdg-open";
    std::process::Command::new(opener)
        .arg(&target)
        .spawn()
        .map(|_| ())
        .map_err(err)
}

fn main() -> std::process::ExitCode {
    // Même rôle que l'option `--config` de Ludusavi : utile pour essayer une autre config.
    if let Some(dir) = std::env::var_os("LUDUSAVI_CONFIG_DIR") {
        *ludusavi::prelude::CONFIG_DIR.lock().unwrap() = Some(PathBuf::from(dir));
    }
    // Headless mode, used by the systemd timer: no window, no display needed.
    if std::env::args().nth(1).as_deref() == Some("backup") {
        return headless::backup();
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .setup(|app| {
            tray::setup(app.handle())?;
            // Lancé avec la session (`--hidden`) : on reste dans la zone de notification.
            if !std::env::args().any(|a| a == "--hidden") {
                tray::show_main(app.handle());
            }
            Ok(())
        })
        .on_window_event(tray::on_window_event)
        .invoke_handler(tauri::generate_handler![
            get_config,
            list_backups,
            scan,
            back_up,
            restore,
            game_meta,
            open_path,
            autostart::autostart_enabled,
            autostart::set_autostart,
            art::artwork,
            art::clear_artwork_cache,
            settings::save_config,
            settings::languages,
            settings::translations,
            settings::ui_settings,
            settings::save_ui_settings,
            settings::detect_roots,
            cloud::cloud_status,
            cloud::cloud_configure,
            cloud::cloud_remove,
            cloud::cloud_sync,
            discover::discover_unknown,
            settings::check_igdb
        ])
        .run(tauri::generate_context!())
        .expect("erreur au lancement de Chronicle");
    std::process::ExitCode::SUCCESS
}
