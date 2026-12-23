//! Lecture et écriture des réglages : `config.yaml` de Ludusavi et réglages propres à l'interface.

use std::{collections::BTreeMap, path::PathBuf};

use ludusavi::{
    lang::Language,
    resource::{ResourceFile, SaveableResourceFile, config::Config},
};
use serde_json::{Value, json};

use crate::{CmdResult, blocking, err};

/// Valide puis écrit `config.yaml` avec le sérialiseur de Ludusavi, pour garder exactement son format.
/// Une copie de l'ancien fichier est gardée dans `config.yaml.ui-bak`.
#[tauri::command]
pub async fn save_config(config: Value) -> CmdResult<Value> {
    blocking(move || {
        let config: Config = serde_json::from_value(config).map_err(|e| format!("Réglages invalides : {e}"))?;
        let config = ResourceFile::migrate(config);

        // La config doit pouvoir être relue telle quelle par Ludusavi (et donc par le timer).
        let yaml = serde_yaml::to_string(&config).map_err(err)?;
        let reread: Config = serde_yaml::from_str(&yaml).map_err(|e| format!("Réglages invalides : {e}"))?;
        if serde_yaml::to_string(&reread).map_err(err)? != yaml {
            return Err("Les réglages ne se relisent pas à l'identique ; rien n'a été écrit.".into());
        }

        let path = Config::path();
        if let Ok(current) = path.try_read() {
            let backup = PathBuf::from(format!("{}.ui-bak", path.render()));
            let _ = std::fs::write(backup, current);
        }
        config.save();

        let saved = Config::load().map_err(crate::api_err)?;
        serde_json::to_value(&saved).map_err(err)
    })
    .await
}

fn language_id(language: Language) -> String {
    serde_json::to_value(language)
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_default()
}

#[tauri::command]
pub fn languages() -> Value {
    Language::ALL
        .iter()
        .map(|l| json!({ "id": language_id(*l), "label": l.to_string() }))
        .collect()
}

macro_rules! ftl {
    ($($id:literal => $file:literal),* $(,)?) => {
        fn ftl_source(id: &str) -> Option<&'static str> {
            match id {
                $($id => Some(include_str!(concat!("../../../lang/", $file))),)*
                _ => None,
            }
        }
    };
}

ftl! {
    "ar-SA" => "ar-SA.ftl", "zh-Hans" => "zh-CN.ftl", "zh-Hant" => "zh-TW.ftl", "cs-CZ" => "cs-CZ.ftl",
    "nl-NL" => "nl-NL.ftl", "en-US" => "en-US.ftl", "eo" => "eo-UY.ftl", "fil-PH" => "fil-PH.ftl",
    "fi-FI" => "fi-FI.ftl", "fr-FR" => "fr-FR.ftl", "de-DE" => "de-DE.ftl", "it-IT" => "it-IT.ftl",
    "ja-JP" => "ja-JP.ftl", "ko-KR" => "ko-KR.ftl", "no-NO" => "no-NO.ftl", "pl-PL" => "pl-PL.ftl",
    "pt-BR" => "pt-BR.ftl", "ru-RU" => "ru-RU.ftl", "es-ES" => "es-ES.ftl", "sv-SE" => "sv-SE.ftl",
    "th-TH" => "th-TH.ftl", "tr-TR" => "tr-TR.ftl", "uk-UA" => "uk-UA.ftl", "vi-VN" => "vi-VN.ftl",
}

/// Messages simples (une ligne) des traductions de Ludusavi, pour réutiliser son travail de traduction.
#[tauri::command]
pub fn translations(language: String) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let Some(source) = ftl_source(&language) else { return map };
    for line in source.lines() {
        if line.starts_with([' ', '#', '-', '.']) || line.is_empty() {
            continue;
        }
        if let Some((key, value)) = line.split_once(" = ") {
            let value = value.trim();
            if !value.is_empty() && !value.contains('{') {
                map.insert(key.trim().to_string(), value.to_string());
            }
        }
    }
    map
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct ProviderSetting {
    pub id: String,
    pub enabled: bool,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UiSettings {
    /// Clé d'API SteamGridDB (facultative) pour les jaquettes.
    pub steam_grid_db_key: String,
    /// Palette de couleurs de l'interface.
    pub theme: String,
    /// Fermer la fenêtre la cache dans la zone de notification.
    /// Gardé ici et non dans config.yaml : Ludusavi 0.31 (celui du timer) réécrit ce fichier
    /// et efface les champs qu'il ne connaît pas, dont `runtime.closeToTray`.
    pub close_to_tray: bool,
    /// Fournisseurs de métadonnées (noms, jaquettes), dans l'ordre de consultation.
    pub providers: Vec<ProviderSetting>,
    /// Dossiers proposés comme « jeux non reconnus » que l'utilisateur a choisi d'ignorer.
    pub ignored_discoveries: Vec<String>,
    /// Numéro Steam des jeux personnalisés créés depuis « Non reconnus », pour leurs images.
    pub steam_ids: std::collections::BTreeMap<String, u32>,
    /// Application Twitch pour IGDB (identifiant et secret client).
    pub igdb_client_id: String,
    pub igdb_client_secret: String,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            steam_grid_db_key: String::new(),
            theme: String::new(),
            close_to_tray: false,
            providers: crate::meta::default_providers(),
            ignored_discoveries: vec![],
            steam_ids: Default::default(),
            igdb_client_id: String::new(),
            igdb_client_secret: String::new(),
        }
    }
}

fn ui_settings_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ludusavi-ui/settings.json")
}

pub fn read_ui_settings() -> UiSettings {
    std::fs::read_to_string(ui_settings_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

#[tauri::command]
pub fn ui_settings() -> UiSettings {
    read_ui_settings()
}

#[tauri::command]
pub fn save_ui_settings(settings: UiSettings) -> CmdResult<()> {
    let path = ui_settings_path();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(err)?;
    }
    std::fs::write(&path, serde_json::to_string_pretty(&settings).map_err(err)?).map_err(err)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// Dossiers de jeux trouvés sur ce PC et absents de la config (même détection que Ludusavi).
#[tauri::command]
pub async fn detect_roots() -> CmdResult<Value> {
    blocking(|| {
        let config = crate::load_config()?;
        serde_json::to_value(config.find_missing_roots()).map_err(err)
    })
    .await
}

#[tauri::command]
pub async fn check_igdb(client_id: String, client_secret: String) -> CmdResult<bool> {
    blocking(move || Ok(crate::providers::igdb_check(client_id.trim(), client_secret.trim()))).await
}
