#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod runtime;

use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

use scale_shell::tray::{self, TrayState};

pub const HIDDEN_ARG: &str = "--hidden";
pub const TRAY_ID: &str = "main";

pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn ask_quit(app: &AppHandle) {
    show_main(app);
    let _ = app.emit("confirm-quit", ());
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let header = MenuItem::with_id(
        app,
        "header",
        tray::header(TrayState::NotConfigured),
        false,
        None::<&str>,
    )?;
    let open = MenuItem::with_id(app, "open", tray::MENU_OPEN, true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", tray::MENU_SETTINGS, true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", tray::MENU_PAUSE, false, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", tray::MENU_QUIT, true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &header,
            &PredefinedMenuItem::separator(app)?,
            &open,
            &settings,
            &pause,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    app.manage(runtime::TrayHandles {
        header,
        pause: pause.clone(),
    });
    let icon = Image::new_owned(
        scale_shell::icon::rgba(TrayState::NotConfigured),
        scale_shell::icon::SIZE,
        scale_shell::icon::SIZE,
    );
    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("Balança: não configurado")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "open" => show_main(app),
            "settings" => {
                show_main(app);
                let _ = app.emit("open-settings", ());
            }
            "pause" => {
                runtime::toggle_pause(app);
                runtime::push_status(app);
            }
            "quit" => ask_quit(app),
            _ => {}
        })
        .on_tray_icon_event(|icon, event| match event {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
            | TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => show_main(icon.app_handle()),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

fn main() {
    let paths = scale_shell::paths::AppPaths::from_env()
        .expect("LOCALAPPDATA must point to the user's local app data folder");
    let log_guard = scale_shell::logging::init(&paths.logs).ok();
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "app starting");
    let started_hidden = std::env::args().any(|a| a == HIDDEN_ARG);

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![HIDDEN_ARG]),
        ))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(runtime::AppState::new(paths, log_guard))
        .setup(move |app| {
            let handle = app.handle().clone();
            let autostart = handle.autolaunch();
            if !autostart.is_enabled().unwrap_or(false)
                && let Err(e) = autostart.enable()
            {
                tracing::warn!(error = %e, "start with Windows could not be enabled");
            }
            build_tray(&handle)?;
            let configured = runtime::start(&handle);
            if !configured || !started_hidden {
                show_main(&handle);
            }
            runtime::spawn_status_loop(handle.clone());
            runtime::spawn_update_loop(handle);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
                runtime::hidden_notice_once(window.app_handle());
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::get_list,
            commands::get_setup,
            commands::save_setup,
            commands::test_connections,
            commands::resend,
            commands::resend_code,
            commands::set_paused,
            commands::try_now,
            commands::diagnostics,
            commands::check_update,
            commands::restart_now,
            commands::quit,
        ])
        .run(tauri::generate_context!())
        .expect("the app failed to start");
}
