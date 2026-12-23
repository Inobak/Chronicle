//! Démarrage avec la session : un fichier `~/.config/autostart/chronicle.desktop` (norme XDG).
//! Chronicle démarre alors caché dans la zone de notification (`--hidden`).

use std::path::PathBuf;

use crate::{CmdResult, err};

fn desktop_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("autostart/chronicle.desktop")
}

#[tauri::command]
pub fn autostart_enabled() -> bool {
    desktop_path().is_file()
}

#[tauri::command]
pub fn set_autostart(enabled: bool) -> CmdResult<()> {
    let path = desktop_path();
    if !enabled {
        if path.exists() {
            std::fs::remove_file(&path).map_err(err)?;
        }
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(err)?;
    let exe = exe.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
    let content = format!(
        "[Desktop Entry]\nType=Application\nName=Chronicle\nComment=Sauvegarde de parties (fork de Ludusavi)\nExec=\"{exe}\" --hidden\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
    );
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(err)?;
    }
    std::fs::write(&path, content).map_err(err)
}
