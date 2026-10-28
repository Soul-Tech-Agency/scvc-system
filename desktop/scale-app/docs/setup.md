# Setup, shell, and Windows integration

Implements ADR 0006 Decisions 2, 6, 9, 10 (shell side), and 11 (runtime side). The logic is in `crates/shell` (tested on Linux); `app/src-tauri` is the thin Tauri 2 glue, built and checked only on Windows (CI), because Tauri needs WebView2 there and GTK/WebKit on Linux.

## Process and windows

- One tray app in the operator's session (`tauri-plugin-single-instance`: a second start shows the open window). The window `main` starts hidden; it is shown on a normal start, on the first run (no setup saved, AC-1), and from the tray. Started by Windows with `--hidden` (`tauri-plugin-autostart`, HKCU `Run`, enabled at every start).
- Closing the window hides it (AC-37). Tray menu: "Abrir", "Configurações" (shows the window and emits `open-settings`), "Pausar envio"/"Retomar envio", "Sair" (asks "Sair? Os tickets não serão enviados enquanto o aplicativo estiver fechado."). Left click opens.
- The tray tooltip follows the status every 3 s (`tray::tooltip`); `tray::state` gives ok / sending / paused / error for the icons (icons per state: D3a).
- The sender runs as one task (`Engine::run`) owning the SQLite store; the screens read through a read-only connection (`Store::open_reader`). Saving the setup stops the sender (waiting for a request in flight), saves, and starts it again.

## Data folder

`%LOCALAPPDATA%\SCVC\Balanca\`: `balanca.db` (the queue and the setup without secrets) and `logs\balanca.YYYY-MM-DD.log` (daily, 14 kept, `info`; `hyper`, `reqwest`, `rustls` at `warn`).

## Secrets

`CredentialSecretStore` (crate `secrets`) on `keyring-core`; on Windows `CredentialSecretStore::windows()` uses the Windows Credential Manager (generic credentials, service `SCVC Balança`, accounts `api-key` and `sql`, persistence **Local**: not roaming with a domain profile), encrypted by DPAPI under the user's account. If the Credential Manager can't open, the app runs with an in-memory store and logs an error (the key must be typed again). The setup screen never receives a secret back: `SetupView` has only `key_saved` and `password_saved`. Choosing Windows authentication deletes a saved SQL password.

## Setup (`settings::save`)

| Field | Rule (pt-BR message when wrong) |
|---|---|
| `api_url` | `https://` (or `http://localhost`) without user or password ("Informe o endereço do sistema, começando com https://.") |
| `api_key` | required on the first save, `<id>.<secret>`; empty keeps the saved key |
| `scale_id` | a UUID ("Informe o identificador da balança copiado do sistema.") |
| `brand` | default `bj` |
| `db_host`, `db_name` | required; `db_instance`, `db_port` (1-65535) optional |
| `db_auth` | `windows` (default) or `sql` with `db_user` and a password (saved, or typed) |
| `start_date` | required, `YYYY-MM-DD`, not in the future (Q-1) |
| `time_zone` | IANA, default `America/Sao_Paulo` |
| `window_days` | 1 to 365, default 30 (Q-9) |

- Nothing is saved when any field is wrong (`SaveResult::Invalid` lists every field).
- Changing the scale id, the brand, or the database (host, instance, port, name) asks "Mudar a balança ou o banco muda quais tickets são enviados. Continuar?" (AC-7, `NeedsConfirmation`; the screen sends the form again with `confirmed`). It is **refused** while tickets wait in the queue ("Há tickets aguardando envio. Espere o envio terminar antes de mudar a balança ou o banco."), and once confirmed the local queue state is reset (read position, open set, sent fingerprints), so the new scale gets every ticket from the start date.
- An earlier start date reads the backlog again from that date; a later one only filters the next reads.
- "Testar conexões" (`test_connections`) checks the database (`ScaleSource::check`) and the system (`GET /scales/{id}`, needs `scale:read`, Q-4) separately with the texts of AC-3, sends no ticket, and saves nothing.

## Commands (the screens call only these; capability `main`)

`get_status` → `StatusView`; `get_setup` → `SetupView`; `save_setup(form)` → `SaveResult`; `test_connections(form)`; `resend(external_id)`; `resend_code(scale_code)`; `set_paused(paused)`; `diagnostics` → the "Copiar diagnóstico" text (version, setup without secrets, counts, sender state, last 50 activity lines); `check_update`. Events: `status` (a `StatusView` every 3 s), `open-settings`, `engine-error`.

## Webview

CSP `default-src 'self'` (no remote content, `connect-src` only the IPC), `freezePrototype`, no global Tauri object, the app manifest lists only the commands above (`build.rs`), devtools off in release (the `devtools` feature is not enabled).

## Updates

`tauri-plugin-updater`: first check 2 minutes after start, then every 24 h and on "Verificar atualização"; installed only when the queue has nothing waiting ("A atualização espera o envio dos tickets terminar."); the package must carry a valid signature for the public key built into `tauri.conf.json` (`plugins.updater.pubkey`), else it is refused and logged; NSIS passive install, then restart. `pubkey` and `endpoints` are placeholders (`SET_BY_RELEASE_PIPELINE`) that the release pipeline sets (D4).

## Installer

NSIS, per user (`installMode: currentUser`, no admin), pt-BR, WebView2 bootstrapper embedded, unsigned (Q-13), updater artifacts created.
