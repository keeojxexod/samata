//! System tray icon, close-to-tray interception, and fast low-memory restore.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Runtime, Window, WindowEvent};

static CLOSE_TO_TRAY: AtomicBool = AtomicBool::new(true);
static ALLOW_EXIT: AtomicBool = AtomicBool::new(false);

pub struct TrayMenuState<R: Runtime> {
    open_item: Mutex<MenuItem<R>>,
    quit_item: Mutex<MenuItem<R>>,
}

pub fn set_close_to_tray(enabled: bool) {
    CLOSE_TO_TRAY.store(enabled, Ordering::Relaxed);
}

pub fn is_close_to_tray() -> bool {
    CLOSE_TO_TRAY.load(Ordering::Relaxed)
}

pub fn allow_exit() {
    ALLOW_EXIT.store(true, Ordering::Relaxed);
}

pub fn update_labels<R: Runtime>(app: &AppHandle<R>, open_label: &str, quit_label: &str) {
    if let Some(state) = app.try_state::<TrayMenuState<R>>() {
        if let Ok(item) = state.open_item.lock() {
            let _ = item.set_text(open_label);
        }
        if let Ok(item) = state.quit_item.lock() {
            let _ = item.set_text(quit_label);
        }
    }
}

/// Immediately restores the main window from tray (resuming WebView2 before showing).
pub fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(webview) = app.get_webview_window("main") {
        let was_hidden = !webview.is_visible().unwrap_or(true);
        crate::memory::restore_from_tray(&webview);
        if was_hidden {
            let _ = webview.emit("td-tray-restoring", ());
        }
        let _ = webview.unminimize();
        let _ = webview.show();
        let _ = webview.set_focus();
    }
}

/// Hides the main window into tray, lets pending writes flush briefly, and suspends WebView2.
pub fn hide_to_tray<R: Runtime>(app: &AppHandle<R>) {
    if let Some(webview) = app.get_webview_window("main") {
        let _ = webview.hide();
        let _ = webview.emit("td-tray-hidden", ());
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(280));
            if let Some(wv) = handle.get_webview_window("main") {
                if !wv.is_visible().unwrap_or(true) {
                    crate::memory::suspend_to_tray(&wv);
                }
            }
        });
    }
}

pub fn init<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let open_item = MenuItem::with_id(app, "tray-open", "Open Samata", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "tray-quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open_item, &sep, &quit_item])?;

    app.manage(TrayMenuState {
        open_item: Mutex::new(open_item),
        quit_item: Mutex::new(quit_item),
    });

    let mut builder = TrayIconBuilder::with_id("main-tray")
        .menu(&menu)
        .tooltip("Samata")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "tray-open" => show_main_window(app),
            "tray-quit" => {
                allow_exit();
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

pub fn on_window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    if window.label() != "main" {
        return;
    }
    if let WindowEvent::CloseRequested { api, .. } = event {
        if is_close_to_tray() && !ALLOW_EXIT.load(Ordering::Relaxed) {
            api.prevent_close();
            hide_to_tray(window.app_handle());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_to_tray_flag_toggles() {
        set_close_to_tray(false);
        assert!(!is_close_to_tray());
        set_close_to_tray(true);
        assert!(is_close_to_tray());
        set_close_to_tray(false);
        assert!(!is_close_to_tray());
    }
}
