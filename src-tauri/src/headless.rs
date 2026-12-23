//! `chronicle backup`: back up every game without opening a window, for timers and scripts.
//! Behaves like `ludusavi backup --force`.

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
    scan::ScanChange,
};

/// Downloads the game database if it is missing or out of date. A failure is not fatal:
/// the copy already on disk is used.
pub fn update_manifest(config: &mut Config) {
    let mut cache = Cache::load().unwrap_or_default().migrate_config(config);
    if let Err(e) = Manifest::update_mut(config, &mut cache, false) {
        eprintln!("{}", TRANSLATOR.handle_error(&e));
    }
}

pub fn backup() -> ExitCode {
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

    let dir = config.backup.path.render();
    let mut app = Ludusavi::new(config, manifest);
    let output = match app.back_up(parameters::BackUp {
        finality: Finality::Final,
        ..Default::default()
    }) {
        Ok(x) => x,
        Err(e) => {
            eprintln!("{}", TRANSLATOR.handle_error(&e));
            return ExitCode::FAILURE;
        }
    };

    for (name, game) in &output.games {
        if let ApiGame::Operative { change, failed, .. } = game {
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
