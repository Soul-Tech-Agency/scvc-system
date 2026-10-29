const COMMANDS: &[&str] = &[
    "get_status",
    "get_list",
    "get_setup",
    "save_setup",
    "test_connections",
    "resend",
    "resend_code",
    "set_paused",
    "try_now",
    "diagnostics",
    "check_update",
    "restart_now",
    "quit",
    "take_pending",
];

fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("tauri build");
}
