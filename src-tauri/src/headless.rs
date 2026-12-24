//! `chronicle backup`: back up every game without opening a window, for timers and scripts.
//! Behaves like `ludusavi backup --force`. With `--scheduled` (our own timer), only what is due
//! according to the intervals set in the app.

use std::process::ExitCode;

use ludusavi::{
    api::{Finality, Ludusavi, parameters},
    lang::TRANSLATOR,
    report::ApiGame,
    resource::{
        ResourceFile,
        cache::Cache,
        config::Config,
        manifest::Manifest,
    },
    scan::{OperationStepDecision, ScanChange},
};

use crate::{
    failure,
    schedule::{self, Due},
};

/// Downloads the game database if it is missing or out of date. A failure is not fatal:
/// the copy already on disk is used.
pub fn update_manifest(config: &mut Config) {
    let mut cache = Cache::load().unwrap_or_default().migrate_config(config);
    if let Err(e) = Manifest::update_mut(config, &mut cache, false) {
        eprintln!("{}", TRANSLATOR.handle_error(&e));
    }
}

/// Prints an error that stopped the backup, and remembers it if nobody is watching.
fn stop(scheduled: bool, message: String) -> ExitCode {
    eprintln!("{message}");
    if scheduled {
        failure::report(vec![], Some(message));
    }
    ExitCode::FAILURE
}

pub fn backup(scheduled: bool) -> ExitCode {
    let now = chrono::Utc::now().timestamp();
    let due = if scheduled { schedule::due(now) } else { Due::AllExcept(vec![]) };
    if due == Due::Only(vec![]) {
        println!("Nothing due");
        return ExitCode::SUCCESS;
    }

    let mut config = match Config::load() {
        Ok(x) => x,
        Err(e) => return stop(scheduled, TRANSLATOR.handle_error(&e)),
    };
    TRANSLATOR.set_language(config.language);
    update_manifest(&mut config);
    let manifest = match Manifest::load() {
        Ok(x) => x.with_extensions(&config),
        Err(e) => return stop(scheduled, TRANSLATOR.handle_error(&e)),
    };

    let original = config.clone();
    let names = match &due {
        Due::AllExcept(except) => {
            // In memory only: the config file is not written.
            config.backup.ignored_games.extend(except.iter().cloned());
            if scheduled { schedule::known_games(&original, now) } else { None }
        }
        Due::Only(names) => Some(names.clone()),
    };
    let full = names.is_none();
    let games = match names {
        // For the engine, an empty list is the whole database.
        None => vec![],
        Some(names) => {
            // One unknown name (a removed custom game) would make the engine refuse them all.
            let known: Vec<_> = names
                .into_iter()
                .filter(|x| manifest.0.contains_key(x) && config.is_game_enabled_for_backup(x))
                .collect();
            if known.is_empty() {
                schedule::record(&due, now);
                println!("Nothing to check");
                return ExitCode::SUCCESS;
            }
            known
        }
    };

    let _lock = crate::backup_lock();
    let dir = config.backup.path.render();
    let mut app = Ludusavi::new(config, manifest);
    let output = match app.back_up(parameters::BackUp {
        games,
        finality: Finality::Final,
        ..Default::default()
    }) {
        Ok(x) => x,
        Err(e) => return stop(scheduled, TRANSLATOR.handle_error(&e)),
    };

    if scheduled {
        schedule::record(&due, now);
    }
    if full {
        schedule::record_full_scan(&original, &output, now);
    }

    let mut failed_games = vec![];
    let mut saved_games = vec![];
    for (name, game) in &output.games {
        if let ApiGame::Operative { decision, change, failed, .. } = game {
            if *decision != OperationStepDecision::Processed {
                continue;
            }
            if *failed {
                failed_games.push(name.clone());
            } else {
                saved_games.push(name.clone());
            }
            if *failed {
                println!("{name}: failed");
            } else if !matches!(change, ScanChange::Same) {
                println!("{name}: {change:?}");
            }
        }
    }
    let cloud_failed = output.errors.as_ref().is_some_and(|x| x.cloud_conflict.is_some() || x.cloud_sync_failed.is_some());
    let cloud = cloud_failed.then(|| {
        if crate::tray::is_french() { "Échec de la synchronisation cloud" } else { "Cloud sync failed" }.to_string()
    });
    if failed_games.is_empty() && cloud.is_none() {
        // A full run also forgets games that are gone since they failed.
        if matches!(due, Due::AllExcept(_)) {
            failure::clear();
        } else {
            failure::solve(&saved_games);
        }
    } else {
        failure::solve(&saved_games);
        if scheduled {
            failure::report(failed_games, cloud);
        }
    }

    let processed = output.overall.as_ref().map(|x| x.processed_games).unwrap_or(0);
    println!("{processed} games, {dir}");

    match output.errors {
        None => ExitCode::SUCCESS,
        Some(e) => {
            eprintln!("Errors: {}", serde_json::to_string(&e).unwrap_or_default());
            ExitCode::FAILURE
        }
    }
}
