//! Icône dans la zone de notification.
//!
//! Clic gauche : ouvre ou cache la fenêtre. Clic droit : menu (ouvrir, sauvegarder, quitter).
//! Sous Linux, l'icône de Tauri ne transmet pas les clics : on passe par le protocole
//! StatusNotifierItem (`ksni`). Ailleurs (Windows, macOS), l'icône native de Tauri suffit.
//! Fermer la fenêtre la cache au lieu de quitter si l'option est activée dans les réglages de l'interface.

use tauri::{AppHandle, Manager, WindowEvent};

pub fn is_french() -> bool {
    crate::load_config()
        .ok()
        .and_then(|c| serde_json::to_value(c.language).ok())
        .and_then(|v| v.as_str().map(|s| s.starts_with("fr")))
        .unwrap_or(false)
}

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn labels() -> (&'static str, &'static str, &'static str) {
    if is_french() {
        ("Ouvrir Chronicle", "Sauvegarder maintenant", "Quitter")
    } else {
        ("Open Chronicle", "Back up now", "Quit")
    }
}

fn toggle_main(app: &AppHandle) {
    match app.get_webview_window("main") {
        Some(w) if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) => {
            let _ = w.hide();
        }
        _ => show_main(app),
    }
}

#[cfg(target_os = "linux")]
mod sni {
    use ksni::{
        Icon, MenuItem, ToolTip, Tray,
        blocking::{Handle, TrayMethods},
        menu::StandardItem,
    };
    use tauri::{AppHandle, Emitter, Manager, image::Image};

    use super::{labels, show_main, toggle_main};

    struct ChronicleTray {
        app: AppHandle,
        fr: bool,
        icon: Icon,
    }

    impl Tray for ChronicleTray {
        // Un clic gauche appelle `activate` au lieu d'ouvrir le menu.
        const MENU_ON_ACTIVATE: bool = false;

        fn id(&self) -> String {
            "io.github.chronicle".into()
        }

        fn title(&self) -> String {
            "Chronicle".into()
        }

        fn icon_pixmap(&self) -> Vec<Icon> {
            vec![self.icon.clone()]
        }

        fn tool_tip(&self) -> ToolTip {
            ToolTip {
                title: "Chronicle".into(),
                description: if self.fr {
                    "Clic : ouvrir la fenêtre".into()
                } else {
                    "Click: open the window".into()
                },
                ..Default::default()
            }
        }

        fn activate(&mut self, _x: i32, _y: i32) {
            toggle_main(&self.app);
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            let (open, backup, quit) = labels();
            vec![
                StandardItem {
                    label: open.into(),
                    activate: Box::new(|this: &mut Self| show_main(&this.app)),
                    ..Default::default()
                }
                .into(),
                StandardItem {
                    label: backup.into(),
                    // L'interface fait la sauvegarde elle-même, pour afficher la progression et rafraîchir les statuts.
                    activate: Box::new(|this: &mut Self| {
                        let _ = this.app.emit("tray-backup", ());
                    }),
                    ..Default::default()
                }
                .into(),
                MenuItem::Separator,
                StandardItem {
                    label: quit.into(),
                    activate: Box::new(|this: &mut Self| this.app.exit(0)),
                    ..Default::default()
                }
                .into(),
            ]
        }
    }

    /// Convertit le PNG en pixmap ARGB32 (ordre réseau) attendu par StatusNotifierItem.
    fn load_icon() -> tauri::Result<Icon> {
        let img = Image::from_bytes(include_bytes!("../icons/tray.png"))?;
        let mut data = Vec::with_capacity(img.rgba().len());
        for px in img.rgba().chunks_exact(4) {
            data.extend_from_slice(&[px[3], px[0], px[1], px[2]]);
        }
        Ok(Icon {
            width: img.width() as i32,
            height: img.height() as i32,
            data,
        })
    }

    pub struct TrayHandle(#[allow(dead_code)] Handle<ChronicleTray>);

    pub fn setup(app: &AppHandle) -> tauri::Result<()> {
        let tray = ChronicleTray {
            app: app.clone(),
            fr: super::is_french(),
            icon: load_icon()?,
        };
        match tray.spawn() {
            // Le handle doit rester en vie, sinon l'icône disparaît.
            Ok(handle) => {
                app.manage(TrayHandle(handle));
            }
            Err(e) => eprintln!("Zone de notification indisponible : {e}"),
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
pub use sni::setup;

/// Icône native de Tauri (Windows, macOS).
#[cfg(not(target_os = "linux"))]
pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    use tauri::{
        Emitter,
        image::Image,
        menu::{Menu, MenuItem, PredefinedMenuItem},
        tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    };
    let (open, backup, quit) = labels();
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "open", open, true, None::<&str>)?,
            &MenuItem::with_id(app, "backup", backup, true, None::<&str>)?,
            &PredefinedMenuItem::separator(app)?,
            &MenuItem::with_id(app, "quit", quit, true, None::<&str>)?,
        ],
    )?;
    let tray = TrayIconBuilder::with_id("chronicle")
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
                toggle_main(tray.app_handle());
            }
        })
        .build(app)?;
    app.manage(tray);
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
