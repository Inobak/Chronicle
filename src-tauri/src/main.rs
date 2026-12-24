// Chronicle : interface chronologique pour le moteur de sauvegarde Ludusavi.
// Toute la logique de scan, de sauvegarde et de restauration vient de la crate `ludusavi`
// (le même code que le binaire officiel) : seule l'interface change.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod art;
mod autostart;
mod cloud;
mod discover;
mod failure;
mod headless;
mod meta;
mod providers;
mod schedule;
mod settings;
mod tray;
mod watch;

use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

use ludusavi::{
    api::{Finality, Ludusavi, parameters},
    lang::TRANSLATOR,
    path::StrictPath,
    report::ApiGame,
    resource::{ResourceFile, config::Config, manifest::Manifest},
    scan::OperationStepDecision,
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
        // On a fresh install there is no database yet: download it once. The engine does not
        // report a missing file, it gives an empty database.
        let load = || Manifest::load().ok().filter(|x| !x.0.is_empty());
        let loaded = load().or_else(|| {
            headless::update_manifest(&mut config.clone());
            load()
        });
        match loaded {
            Some(x) => *guard = Some(x),
            None => return Manifest::default().with_extensions(config),
        }
    }
    guard.as_ref().unwrap().clone().with_extensions(config)
}

/// Held while backups are written or restored: the window, the folder watcher and the timer (another
/// process) must not do it at the same time. Released when the file is dropped.
pub(crate) fn backup_lock() -> Option<std::fs::File> {
    let dir = dirs::config_dir()?.join("ludusavi-ui");
    std::fs::create_dir_all(&dir).ok()?;
    let file = std::fs::File::create(dir.join("backup.lock")).ok()?;
    file.lock().ok()?;
    Some(file)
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

#[tauri::command]
fn backup_failure() -> Option<failure::Failure> {
    failure::current()
}

#[tauri::command]
fn dismiss_backup_failure() {
    failure::clear();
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
            "timer": schedule::status_json(),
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

/// Preview of a backup: only reads the games' data, writes nothing. `None`: the whole database,
/// which is slow. Unknown names (a removed custom game) are left out.
#[tauri::command]
async fn scan(state: tauri::State<'_, AppState>, games: Option<Vec<String>>) -> CmdResult<Value> {
    let config = load_config()?;
    let manifest = manifest(&state, &config);
    let games = match games {
        None => vec![],
        Some(names) => {
            let known: Vec<_> = names.into_iter().filter(|x| manifest.0.contains_key(x)).collect();
            if known.is_empty() {
                // An empty list would mean every game to the engine.
                return Ok(json!({ "games": {} }));
            }
            known
        }
    };
    blocking(move || {
        let now = chrono::Utc::now().timestamp();
        let requested = (!games.is_empty()).then(|| games.clone());
        let mut app = Ludusavi::new(config.clone(), manifest);
        let output = app
            .back_up(parameters::BackUp {
                games,
                finality: Finality::Preview,
                ..Default::default()
            })
            .map_err(api_err)?;
        watch::update(requested.as_deref(), &output);
        if requested.is_none() {
            schedule::record_full_scan(&config, &output, now);
        }
        serde_json::to_value(output).map_err(err)
    })
    .await
}

#[tauri::command]
async fn back_up(state: tauri::State<'_, AppState>, games: Vec<String>) -> CmdResult<Value> {
    let config = load_config()?;
    let manifest = manifest(&state, &config);
    blocking(move || {
        let _lock = backup_lock();
        let mut app = Ludusavi::new(config, manifest);
        let output = app
            .back_up(parameters::BackUp {
                games,
                finality: Finality::Final,
                ..Default::default()
            })
            .map_err(api_err)?;
        // What was just saved by hand is no longer in failure.
        failure::solve(output.games.iter().filter_map(|(name, game)| match game {
            ApiGame::Operative { decision: OperationStepDecision::Processed, failed: false, .. } => Some(name),
            _ => None,
        }));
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
        let _lock = (!preview).then(backup_lock);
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
    // Headless mode, used by timers: no window, no display needed.
    if std::env::args().nth(1).as_deref() == Some("backup") {
        return headless::backup(std::env::args().any(|x| x == "--scheduled"));
    }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(AppState::default())
        .setup(|app| {
            tray::setup(app.handle())?;
            schedule::init();
            watch::start(app.handle().clone());
            // Lancé avec la session (`--hidden`) : on reste dans la zone de notification.
            if !std::env::args().any(|a| a == "--hidden") {
                tray::show_main(app.handle());
            }
            Ok(())
        })
        .on_window_event(tray::on_window_event)
        .invoke_handler(tauri::generate_handler![
            get_config,
            backup_failure,
            dismiss_backup_failure,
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
            settings::check_igdb,
            schedule::set_schedule,
            schedule::set_game_schedule
        ])
        .run(tauri::generate_context!())
        .expect("erreur au lancement de Chronicle");
    std::process::ExitCode::SUCCESS
}
