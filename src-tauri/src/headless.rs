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

use crate::schedule::{self, Due};

/// Downloads the game database if it is missing or out of date. A failure is not fatal:
/// the copy already on disk is used.
pub fn update_manifest(config: &mut Config) {
    let mut cache = Cache::load().unwrap_or_default().migrate_config(config);
    if let Err(e) = Manifest::update_mut(config, &mut cache, false) {
        eprintln!("{}", TRANSLATOR.handle_error(&e));
    }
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
        Err(e) => {
            eprintln!("{}", TRANSLATOR.handle_error(&e));
            return ExitCode::FAILURE;
        }
    };
    TRANSLATOR.set_language(config.language);
    update_manifest(&mut config);
    let manifest = match Manifest::load() {
        Ok(x) => x.with_extensions(&config),
        Err(e) => {
            eprintln!("{}", TRANSLATOR.handle_error(&e));
            return ExitCode::FAILURE;
        }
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
        Err(e) => {
            eprintln!("{}", TRANSLATOR.handle_error(&e));
            return ExitCode::FAILURE;
        }
    };

    if scheduled {
        schedule::record(&due, now);
    }
    if full {
        schedule::record_full_scan(&original, &output, now);
    }

    for (name, game) in &output.games {
        if let ApiGame::Operative { decision, change, failed, .. } = game {
            if *decision != OperationStepDecision::Processed {
                continue;
            }
            if *failed {
                println!("{name}: failed");
            } else if !matches!(change, ScanChange::Same) {
                println!("{name}: {change:?}");
            }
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
