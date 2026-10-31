#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cli;
mod commands;
mod runtime;

use auto_launch::{AutoLaunchBuilder, WindowsEnableMode};
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewWindowBuilder, WindowEvent};

use scale_shell::tray::{self, TrayState};

pub const HIDDEN_ARG: &str = "--hidden";
pub const TRAY_ID: &str = "main";

pub const MAIN_WINDOW: &str = "main";

pub fn show_main(app: &AppHandle) -> bool {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return false;
    }
    let Some(config) = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == MAIN_WINDOW)
        .cloned()
    else {
        return false;
    };
    match WebviewWindowBuilder::from_config(app, &config).and_then(|b| b.build()) {
        Ok(window) => {
            let _ = window.show();
            let _ = window.set_focus();
            true
        }
        Err(e) => {
            tracing::error!(error = %e, "window not created");
            false
        }
    }
}

fn open_settings(app: &AppHandle) {
    if show_main(app) {
        if let Ok(mut pending) = app.state::<runtime::AppState>().pending.lock() {
            pending.settings = true;
        }
    } else {
        let _ = app.emit("open-settings", ());
    }
}

fn ask_quit(app: &AppHandle) {
    if show_main(app) {
        if let Ok(mut pending) = app.state::<runtime::AppState>().pending.lock() {
            pending.quit = true;
        }
    } else {
        let _ = app.emit("confirm-quit", ());
    }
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
            "open" => {
                show_main(app);
            }
            "settings" => open_settings(app),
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
            } => {
                show_main(icon.app_handle());
            }
            _ => {}
        })
        .build(app)?;
    Ok(())
}

/// Start with Windows: HKCU `Run` value named after the product, quoted exe path plus
/// `--hidden`. Written at every start so it follows the installed exe. CurrentUser mode:
/// the default (Dynamic) writes HKLM when the process is elevated.
fn enable_autostart(app: &AppHandle) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    AutoLaunchBuilder::new()
        .set_app_name(&app.package_info().name)
        .set_app_path(&format!("\"{}\"", exe.display()))
        .set_windows_enable_mode(WindowsEnableMode::CurrentUser)
        .set_args(&[HIDDEN_ARG])
        .build()
        .and_then(|autostart| autostart.enable())
        .map_err(|e| e.to_string())
}

fn main() {
    if let Some(code) = cli::run(std::env::args().skip(1)) {
        std::process::exit(code);
    }
    let paths = scale_shell::paths::AppPaths::from_env()
        .expect("LOCALAPPDATA must point to the user's local app data folder");
    let log_guard = scale_shell::logging::init(&paths.logs).ok();
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "app starting");
    let started_hidden = std::env::args().any(|a| a == HIDDEN_ARG);

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app);
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(runtime::AppState::new(paths, log_guard))
        .setup(move |app| {
            let handle = app.handle().clone();
            if let Err(e) = enable_autostart(&handle) {
                tracing::warn!(error = %e, "start with Windows could not be enabled");
            }
            build_tray(&handle)?;
            runtime::prepare_store(&handle);
            let configured = runtime::start(&handle);
            if !configured || !started_hidden {
                show_main(&handle);
            }
            runtime::spawn_status_loop(handle.clone());
            runtime::spawn_maintenance_loop(handle.clone());
            runtime::spawn_update_loop(handle);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { .. } = event {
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
            commands::take_pending,
        ])
        .build(tauri::generate_context!())
        .expect("the app failed to start")
        .run(|_app, event| {
            if let RunEvent::ExitRequested { api, code, .. } = event
                && code.is_none()
            {
                api.prevent_exit();
            }
        });
}
