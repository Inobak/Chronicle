//! Cloud via rclone, avec le code de Ludusavi (mêmes commandes rclone que l'interface d'origine).

use std::time::Duration;

use ludusavi::{
    api::{Finality, SyncDirection},
    cloud::{Rclone, RcloneProcessEvent, Remote, validate_cloud_config},
    resource::SaveableResourceFile,
};
use serde_json::{Value, json};

use crate::{CmdResult, api_err, blocking, err, load_config};

#[tauri::command]
pub async fn cloud_status() -> CmdResult<Value> {
    blocking(|| {
        let config = load_config()?;
        let valid = validate_cloud_config(&config, &config.cloud.path);
        Ok(json!({
            "rcloneAvailable": config.apps.rclone.is_valid(),
            "remote": config.cloud.remote,
            "description": config.cloud.remote.as_ref().and_then(|r| r.description()),
            "ready": valid.is_ok(),
            "problem": valid.err().map(api_err),
        }))
    })
    .await
}

fn prepare(remote: &mut Remote, password: String) {
    let fresh = Remote::generate_id();
    match remote {
        Remote::Custom { .. } => {}
        Remote::Box { id } | Remote::Dropbox { id } | Remote::GoogleDrive { id } | Remote::OneDrive { id } => *id = fresh,
        Remote::Ftp { id, password: p, .. } | Remote::Smb { id, password: p, .. } | Remote::WebDav { id, password: p, .. } => {
            *id = fresh;
            *p = password;
        }
    }
}

/// Crée le distant rclone (ouvre le navigateur pour Box, Dropbox, Google Drive et OneDrive)
/// puis l'enregistre dans la config.
#[tauri::command]
pub async fn cloud_configure(remote: Value, password: Option<String>) -> CmdResult<Value> {
    blocking(move || {
        let mut remote: Remote = serde_json::from_value(remote).map_err(|e| format!("Distant invalide : {e}"))?;
        prepare(&mut remote, password.unwrap_or_default());

        let mut config = load_config()?;
        if !config.apps.rclone.is_valid() {
            return Err("rclone est introuvable : indiquez son chemin d'abord.".into());
        }
        if let Some(old) = config.cloud.remote.clone() {
            let _ = Rclone::new(config.apps.rclone.clone(), old).unconfigure_remote();
        }
        Rclone::new(config.apps.rclone.clone(), remote.clone())
            .configure_remote()
            .map_err(|e| format!("rclone : {e:?}"))?;
        config.cloud.remote = Some(remote);
        config.save();
        serde_json::to_value(&config).map_err(err)
    })
    .await
}

#[tauri::command]
pub async fn cloud_remove() -> CmdResult<Value> {
    blocking(|| {
        let mut config = load_config()?;
        if let Some(old) = config.cloud.remote.take() {
            let _ = Rclone::new(config.apps.rclone.clone(), old).unconfigure_remote();
        }
        config.save();
        serde_json::to_value(&config).map_err(err)
    })
    .await
}

/// Envoie ou récupère les sauvegardes. En aperçu, rien n'est transféré.
#[tauri::command]
pub async fn cloud_sync(direction: String, preview: bool) -> CmdResult<Value> {
    blocking(move || {
        let config = load_config()?;
        let remote = validate_cloud_config(&config, &config.cloud.path).map_err(api_err)?;
        let direction = if direction == "download" {
            SyncDirection::Download
        } else {
            SyncDirection::Upload
        };
        let finality = if preview { Finality::Preview } else { Finality::Final };
        let rclone = Rclone::new(config.apps.rclone.clone(), remote);
        let mut process = rclone
            .sync(&config.backup.path, &config.cloud.path, direction, finality, &[])
            .map_err(|e| format!("rclone : {e:?}"))?;

        let mut changes = vec![];
        loop {
            for event in process.events(Duration::from_millis(100)) {
                if let RcloneProcessEvent::Change(change) = event {
                    changes.push(json!({ "path": change.path, "change": change.change }));
                }
            }
            match process.succeeded() {
                Some(Ok(_)) => return Ok(Value::Array(changes)),
                Some(Err(e)) => return Err(format!("rclone : {e:?}")),
                None => {}
            }
        }
    })
    .await
}
