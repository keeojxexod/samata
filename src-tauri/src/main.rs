// Hide the console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod databases;
mod db;
mod export;
mod files;
mod library;
mod location;
mod memory;
mod organize;
mod pdf;
mod planner;
mod reminders;
mod sync;
mod tray;
mod updates;
#[cfg(test)]
mod stress;

use std::path::PathBuf;
use tauri::{Emitter, Manager};
use tauri_plugin_global_shortcut::ShortcutState;
use tauri_plugin_window_state::StateFlags;

/// SAMATA_DATA_DIR points the app at another notes folder (portable
/// installs, or a scratch copy for testing).
fn custom_data_dir() -> Option<PathBuf> {
    std::env::var_os("SAMATA_DATA_DIR")
        .or_else(|| std::env::var_os("THOUGHTDESK_DATA_DIR"))
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
}

fn main() {
    let mut builder = tauri::Builder::default();

    // A second launch focuses the running window instead of opening another
    // view onto the same database. A custom data folder is a separate
    // workspace, so it may run alongside.
    if custom_data_dir().is_none() {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main_window(app);
        }));
    }

    builder
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_process::init())
        .manage(reminders::Reminders::default())
        .manage(export::Export::default())
        .plugin(
            // Quick Capture from anywhere: bring the window up and ask the UI
            // to open the capture box. Registered on demand (Settings).
            tauri_plugin_global_shortcut::Builder::new()
                // Quick Capture is the only shortcut registered.
                .with_handler(|app, _shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    tray::show_main_window(app);
                    let _ = app.emit("td-quick-capture", ());
                })
                .build(),
        )
        .plugin(
            // Remember size, position and maximized state. Visibility is left
            // alone: the frontend shows the window once it has painted, which
            // avoids a white flash on startup.
            tauri_plugin_window_state::Builder::new()
                .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
                .build(),
        )
        .register_asynchronous_uri_scheme_protocol("tdfile", files::protocol)
        .setup(|app| {
            let default_dir = app.path().app_data_dir()?;
            let place = match custom_data_dir() {
                Some(dir) => location::Location { dir, default_dir, from_env: true, chosen: false, missing: None },
                None => location::resolve(&default_dir),
            };
            let db = db::Db::open(&place.dir).map_err(|e| e.0)?;
            app.manage(db);
            app.manage(place);

            reminders::start(app.handle().clone());
            if let Ok(status) = app.state::<db::Db>().sync_status() {
                sync::update_folder_watcher(app.handle(), status.folder.as_deref());
            }
            tray::init(app.handle())?;
            files::watch_files_dir(app.handle());

            let handle = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(20));
                files::collect_garbage(&handle.state::<db::Db>());
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            tray::on_window_event(window, event);
            memory::on_window_event(window, event);
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_pages,
            commands::get_page,
            commands::get_page_yjs,
            commands::save_page_yjs,
            commands::create_page,
            commands::ensure_daily_page,
            commands::update_page,
            commands::move_page,
            commands::duplicate_page,
            commands::trash_page,
            commands::restore_page,
            commands::delete_page,
            commands::empty_trash,
            commands::search,
            commands::search_page_ids,
            commands::save_file,
            commands::list_files,
            commands::recover_db,
            commands::list_recent_opened,
            commands::record_page_opened,
            commands::update_file,
            commands::file_usage,
            commands::open_file,
            commands::reveal_file,
            commands::export_file,
            commands::list_courses,
            commands::create_course,
            commands::update_course,
            commands::delete_course,
            commands::list_assignments,
            commands::create_assignment,
            commands::update_assignment,
            commands::list_events,
            commands::create_event,
            commands::update_event,
            commands::list_tags,
            commands::set_item_tags,
            commands::set_tag_color,
            commands::rename_tag,
            commands::backlinks,
            commands::list_page_links,
            commands::list_todos,
            commands::list_inline_tasks,
            commands::list_reminders_for_date,
            commands::list_reminders_in_range,
            commands::set_todo,
            commands::update_inline_task,
            commands::set_capture_shortcut,
            commands::list_occurrence_pages,
            commands::set_occurrence_page,
            commands::set_reminders,
            commands::export_document,
            commands::export_pdf,
            commands::trim_memory,
            commands::list_databases,
            commands::list_rows,
            commands::row_counts,
            commands::list_rows_head,
            commands::create_database,
            commands::update_database,
            commands::save_property,
            commands::delete_property,
            commands::save_view,
            commands::delete_view,
            commands::save_automation,
            commands::delete_automation,
            commands::create_rows,
            commands::update_rows,
            commands::trash_item,
            commands::restore_item,
            commands::delete_item,
            commands::export_markdown,
            commands::page_contents,
            commands::export_begin,
            commands::export_write,
            commands::export_reveal,
            commands::data_info,
            commands::notify,
            commands::data_folder_check,
            commands::data_folder_move,
            commands::data_folder_reset,
            commands::get_system_theme,
            commands::sync_status,
            commands::sync_set_folder,
            commands::sync_now,
            commands::sync_set_webdav,
            commands::set_tray_settings,
            commands::show_from_tray,
            commands::check_update,
            commands::download_update,
            commands::install_downloaded_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Samata");
}
