//! Démarrage avec la session. Chronicle démarre alors caché dans la zone de notification (`--hidden`).
//!
//! - Linux : un fichier `~/.config/autostart/chronicle.desktop` (norme XDG).
//! - Windows : une valeur dans `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
//! - macOS : un agent `~/Library/LaunchAgents/io.github.chronicle.plist`.

use crate::{CmdResult, err};

fn exe() -> CmdResult<String> {
    Ok(std::env::current_exe().map_err(err)?.to_string_lossy().to_string())
}

#[cfg(not(windows))]
fn write_file(path: &std::path::Path, content: String) -> CmdResult<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(err)?;
    }
    std::fs::write(path, content).map_err(err)
}

#[cfg(not(windows))]
fn remove_file(path: &std::path::Path) -> CmdResult<()> {
    if path.exists() {
        std::fs::remove_file(path).map_err(err)?;
    }
    Ok(())
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use std::path::PathBuf;

    use super::*;

    fn path() -> PathBuf {
        dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("autostart/chronicle.desktop")
    }

    pub fn enabled() -> bool {
        path().is_file()
    }

    pub fn set(enabled: bool) -> CmdResult<()> {
        if !enabled {
            return remove_file(&path());
        }
        let exe = exe()?.replace('\\', "\\\\").replace('"', "\\\"");
        write_file(
            &path(),
            format!(
                "[Desktop Entry]\nType=Application\nName=Chronicle\nComment=Game save backups (Ludusavi engine)\nExec=\"{exe}\" --hidden\nTerminal=false\nX-GNOME-Autostart-enabled=true\n"
            ),
        )
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use std::path::PathBuf;

    use super::*;

    fn path() -> PathBuf {
        dirs::home_dir().unwrap_or_default().join("Library/LaunchAgents/io.github.chronicle.plist")
    }

    pub fn enabled() -> bool {
        path().is_file()
    }

    pub fn set(enabled: bool) -> CmdResult<()> {
        if !enabled {
            return remove_file(&path());
        }
        let exe = exe()?.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        write_file(
            &path(),
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n<key>Label</key><string>io.github.chronicle</string>\n<key>ProgramArguments</key><array><string>{exe}</string><string>--hidden</string></array>\n<key>RunAtLoad</key><true/>\n</dict></plist>\n"
            ),
        )
    }
}

#[cfg(windows)]
mod imp {
    use std::{os::windows::process::CommandExt, process::Command};

    use super::*;

    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const NAME: &str = "Chronicle";
    /// Pas de fenêtre de console pour `reg.exe`.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn reg(args: &[&str]) -> std::io::Result<std::process::Output> {
        Command::new("reg").args(args).creation_flags(CREATE_NO_WINDOW).output()
    }

    pub fn enabled() -> bool {
        reg(&["query", KEY, "/v", NAME]).is_ok_and(|o| o.status.success())
    }

    pub fn set(enabled: bool) -> CmdResult<()> {
        let out = if enabled {
            let value = format!("\"{}\" --hidden", exe()?);
            reg(&["add", KEY, "/v", NAME, "/t", "REG_SZ", "/d", &value, "/f"])
        } else if self::enabled() {
            reg(&["delete", KEY, "/v", NAME, "/f"])
        } else {
            return Ok(());
        };
        let out = out.map_err(err)?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
        }
    }
}

#[tauri::command]
pub fn autostart_enabled() -> bool {
    imp::enabled()
}

#[tauri::command]
pub fn set_autostart(enabled: bool) -> CmdResult<()> {
    imp::set(enabled)
}
