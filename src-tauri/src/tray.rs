//! Icône dans la zone de notification : ouvrir, sauvegarder, quitter.
//! Fermer la fenêtre la cache au lieu de quitter si `runtime.closeToTray` est activé,
//! comme l'option « Rester dans la zone de notification » de Ludusavi.

use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    image::Image,
    AppHandle, Emitter, Manager, WindowEvent,
};

fn labels() -> [&'static str; 3] {
    let lang = crate::load_config().map(|c| serde_json::to_value(c.language).ok()).ok().flatten();
    let fr = lang.and_then(|v| v.as_str().map(|s| s.starts_with("fr"))).unwrap_or(false);
    if fr {
        ["Ouvrir Ludusavi", "Sauvegarder maintenant", "Quitter"]
    } else {
        ["Open Ludusavi", "Back up now", "Quit"]
    }
}

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let [open, backup, quit] = labels();
    let open = MenuItem::with_id(app, "open", open, true, None::<&str>)?;
    let backup = MenuItem::with_id(app, "backup", backup, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", quit, true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &backup, &sep, &quit])?;

    TrayIconBuilder::with_id("main")
        .icon(Image::from_bytes(include_bytes!("../icons/tray.png"))?)
        .tooltip("Chronicle")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            // L'interface fait la sauvegarde elle-même, pour afficher la progression et rafraîchir les statuts.
            "backup" => {
                let _ = app.emit("tray-backup", ());
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                let app = tray.app_handle();
                match app.get_webview_window("main") {
                    Some(w) if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) => {
                        let _ = w.hide();
                    }
                    _ => show_main(app),
                }
            }
        })
        .build(app)?;
    Ok(())
}

pub fn on_window_event(window: &tauri::Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        let to_tray = crate::settings::read_ui_settings().close_to_tray;
        if to_tray {
            api.prevent_close();
            let _ = window.hide();
        }
    }
}
