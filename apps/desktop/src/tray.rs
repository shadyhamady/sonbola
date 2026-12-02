//! The app keeps running in the system tray so the LAN server stays up for the tablet and the phone:
//! closing the window only hides it (and locks the management screens); quitting is a tray action.

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Emitter, Manager, Window, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

/// Command-line flag the autostart entry passes, so a login start stays in the tray.
pub const HIDDEN_ARG: &str = "--hidden";

pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

/// Close button: hide instead of quitting, and lock the screens until the PIN is entered again.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        api.prevent_close();
        let _ = window.hide();
        let _ = window.emit("lock", ());
    }
}

fn confirm_quit(app: &AppHandle) {
    let app = app.clone();
    app.dialog()
        .message("عند الإنهاء لن يتمكن جهاز نقطة البيع وتطبيق المدير من المزامنة حتى تفتح سنبلة مجدداً.")
        .title("إنهاء سنبلة")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom("إنهاء".into(), "إلغاء".into()))
        .show(move |quit| {
            if quit {
                app.exit(0);
            }
        });
}

pub fn build(app: &App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "فتح سنبلة", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "إنهاء", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("سنبلة")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            "quit" => confirm_quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}
