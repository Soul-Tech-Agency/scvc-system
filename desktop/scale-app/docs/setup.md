# Setup, shell, and Windows integration

Implements ADR 0006 Decisions 2, 6, 9, 10, and 11 (runtime side) and the screen specs `docs/design/setup.md` and `docs/design/status.md` (D3a). The logic is in `crates/shell` (tested on Linux); `app/src-tauri` is the thin Tauri 2 glue, built and checked only on Windows (CI), because Tauri needs WebView2 there and GTK/WebKit on Linux; `app/ui` is the screens (TypeScript + Vite, no framework).

## Process and windows

- One tray app in the operator's session (`tauri-plugin-single-instance`: a second start shows the open window, AC-38). One window `main` ("Balança · SCVC Sistemas", default 520 × 680, minimum 440 × 520, size and position kept by `tauri-plugin-window-state`), hidden at start; shown on a normal start, on a start with no setup (AC-1), and from the tray. Started by Windows with `--hidden` (`tauri-plugin-autostart`, HKCU `Run`, enabled at every start).
- Closing the window (X, Alt+F4) hides it (AC-37); the first time ever, a Windows notification says "O aplicativo continua funcionando aqui, na bandeja do Windows." (marker file `hidden-notice-shown` in the data folder).
- The sender runs as one task (`Engine::run`) owning the SQLite store; the screens read through a read-only connection (`Store::open_reader`). Saving the setup stops the sender (waiting up to 45 s for a request in flight), saves, and starts it again.
- "Sair" (tray or the window footer) shows the window and the confirmation (`confirm-quit` event → the screen's dialog, with "Há {n} tickets na fila…" when items wait); `quit` stops the sender (up to 5 s for the request in flight) and exits.

## Tray

- States from the most urgent (`tray::state`): Parado (setup pause 401/403/404, an invalid setup, or a local database fault), Não configurado, Pausado, Atenção (offline, scale database down, or tickets with error), Enviando, Em dia. The icon is drawn at run time by `scale_shell::icon::rgba` (32 × 32: the app mark plus a badge whose **shape** differs per state: red circle with X, gray circle with ?, gray circle with two bars, amber triangle with !, blue circle with an up arrow, green circle with a check). It is redrawn only when the state changes.
- Tooltip: the state sentence and "Aguardando: {n} · Com erro: {n}". Menu: a disabled header "Balança — {estado}", Abrir, Configurações, Pausar envio / Retomar envio (disabled until configured), Sair. Left click and double click open the window.
- A Windows notification appears once per cause and per start when sending stops for a reason that needs a person ("Balança: envio parado. {Motivo}. Abra o aplicativo para ver o que fazer."). Clicking it does not open the window: `tauri-plugin-notification` has no click callback on Windows desktop.
- "Pausar envio" stops sending only; reading continues. The pause is kept in `sender_state` and survives a restart until "Retomar envio".

## Data folder

`%LOCALAPPDATA%\SCVC\Balanca\`: `balanca.db` (the queue and the setup without secrets) and `logs\balanca.YYYY-MM-DD.log` (daily, 14 kept, `info`; `hyper`, `reqwest`, `rustls` at `warn`). The queue keeps a ticket body (plates, names) only while its item is pending or blocked, and at most 90 days (`docs/queue.md`); the folder's protection is the per-user ACL Windows gives `%LOCALAPPDATA%` (the app sets none of its own).

## Secrets

`CredentialSecretStore` (crate `secrets`) on `keyring-core`; on Windows `CredentialSecretStore::windows()` uses the Windows Credential Manager (generic credentials, service `SCVC Balança`, accounts `api-key` and `sql`, persistence **Local**: not roaming with a domain profile), encrypted by DPAPI under the user's account. If the Credential Manager can't open, the app runs with an in-memory store and logs an error (the key must be typed again). The setup screen never receives a secret back: `SetupView` has only `key_saved` and `password_saved`. A typed secret arrives in `SetupForm` as `FormSecret` (zeroized on drop, redacted `Debug`, never serialized back); the copy the webview's JSON layer held is outside the app's control. Choosing Windows authentication deletes a saved SQL password.

## Setup (`settings::save`)

| Field | Rule (pt-BR message when wrong) |
|---|---|
| `api_url` | required ("Informe o endereço do sistema."); `https://`, or `http://` for `localhost` only, no user or password ("O endereço deve começar com https://."); a trailing `/` is removed |
| `api_key` | required on the first save ("Informe a chave de integração."); `<id>.<secret>` ("Cole a chave inteira, como o sistema mostrou."); empty keeps the saved key |
| `scale_id` | required ("Informe o identificador da balança."); a UUID ("O identificador tem o formato 00000000-0000-0000-0000-000000000000.") |
| `brand` | default `bj`; must be in `sources::BRANDS` |
| `db_server` | required ("Informe o servidor do banco de dados."); `host`, `host\INSTANCIA`, `host,porta` or `host\INSTANCIA,porta` ("Digite o servidor como localhost\SQLEXPRESS ou servidor,1433.") |
| `db_name` | required ("Informe o nome do banco de dados.") |
| `db_auth` | `sql` (default) with `db_user` ("Informe o usuário do banco.") and a password, saved or typed ("Informe a senha do banco."), or `windows` |
| `start_date` | first run only: required ("Escolha a data inicial."), `dd/mm/aaaa` or `aaaa-mm-dd` ("Digite uma data válida, como 01/10/2026."), not after today ("A data não pode ser no futuro."), not before 01/01/2000 ("Digite uma data válida."); **read-only after the first run** (the saved date is kept whatever the form sends) |
| `time_zone` | IANA, default `America/Sao_Paulo` |
| `window_days` | 1 to 90, default 30 ("Digite de 1 a 90 dias.") |

- Nothing is saved when any field is wrong (`SaveResult::Invalid` lists every field in screen order).
- The first save asks the start confirmation (`NeedsConfirmation { confirm: start }`, "Começar a enviar os tickets desde {dd/mm/aaaa}?"); the screen sends the form again with `confirmed_start`.
- Changing the scale id, the brand, or the database (server, instance, port, name) asks "Mudar a balança ou o banco muda quais tickets são enviados. Continuar?" (AC-7, `confirmed_source_change`). It is **refused** while tickets wait in the queue ("Há tickets aguardando envio. Espere o envio terminar antes de mudar a balança ou o banco."), and once confirmed the local queue state is reset (read position, open set, sent fingerprints), so the new scale gets every ticket from the start date. **Assumption** (not in the spec): the PO confirms.
- Secrets and settings are written together or not at all: a failed settings write puts the previous secrets back ("Não foi possível salvar as configurações: {motivo}. Tente de novo.").
- Saving lifts a setup pause (401/403/404) so sending resumes at once (AC-27); a "Pausar envio" pause is kept.
- "Testar conexões" (`test_connections`) uses the same rules without the start date, then tests the database (`ScaleSource::check`) and the system (`GET /scales/{id}`, needs `scale:read`, Q-4) **in parallel**, 10 s each, with the texts of the spec's table (`checks.rs`: server not found, login refused, database missing (SQL 4060), no `SELECT` (229/230, the table named from the server's message), table missing (208), timeout; 401/403/404/other for the system). It sends no ticket and saves nothing. A second press while testing is ignored (the command too).
- The screen asks "Salvar mesmo assim?" when the last test did not pass for the current values (AC-4).

## Brand registry

`sources::source_for(settings, password)` builds the adapter for `settings.brand` (`bj` → `BjSource` with the setup's server, database, auth, and zone). `trust_server_certificate` is on only for `localhost`/loopback hosts (a local SQL Express has a self-signed certificate; `source-bj` refuses it for any other host). A new brand is a crate plus one arm here and in `BRANDS`.

## Commands (the screens call only these; capability `main`)

`get_status` → `AppStatus` (`StatusView` plus version, update state, and the quit text); `get_list(list: errors | sent | ignored, offset)` → 20 rows, newest first; `get_setup` → `SetupView`; `save_setup(form)` → `SaveResult`; `test_connections(form)`; `resend(externalId)`; `resend_code(scaleCode)`; `set_paused(paused)`; `try_now` ("Tentar agora": lifts the offline wait and reads at once); `diagnostics` → the "Copiar diagnóstico" text (version, setup without secrets, counts, sender state, last 50 activity lines); `check_update`; `restart_now`; `quit`. Events: `status` (`AppStatus` every 3 s and after each action), `open-settings`, `confirm-quit`.

## Screens (`app/ui`)

Plain TypeScript + Vite (ADR Decision 12), native HTML controls named after the shadcn components of the spec, the system tokens of `frontend/docs/design/system/` copied as CSS variables (light and dark follow Windows, `forced-colors` keeps borders and focus), IBM Plex Sans/Mono bundled (latin subset, no remote fonts). Every text node is set with `textContent` (no `innerHTML`). `pnpm --dir app/ui test` (helpers: date mask, field rules), `pnpm --dir app/ui build` (type check + bundle into `app/ui/dist`, which `tauri.conf.json` serves; `dist` is not committed, so the Windows CI builds it before `cargo check -p scale-app`).

## Webview

CSP `default-src 'self'` (no remote content, `connect-src` only the IPC), `freezePrototype`, no global Tauri object, the app manifest lists only the commands above (`build.rs`), devtools off in release (the `devtools` feature is not enabled).

## Updates

`tauri-plugin-updater`: first check 2 minutes after start, then every 24 h and on "Verificar atualização" ("Você está na versão mais recente." / "Nova versão {v} encontrada." / "Não foi possível verificar agora. Tente de novo mais tarde."). A found version is downloaded at once and kept in memory; the status screen shows "A versão {v} está pronta…" with "Reiniciar agora". It is installed by itself when nothing waits in the queue (checked every minute) or on "Reiniciar agora": the sender stops, `Update::install` verifies the signature against `plugins.updater.pubkey` and runs the NSIS installer (passive), then the app restarts. A refused or failed update is logged, the sender starts again, and the screen shows "Não foi possível instalar a atualização. O aplicativo continua na versão {v}." **Assumption** (spec open point 5): the automatic restart when idle and the manual button. `pubkey` and `endpoints` are placeholders (`SET_BY_RELEASE_PIPELINE`) that the release pipeline sets (D4).

## Installer

NSIS, per user (`installMode: currentUser`, no admin), pt-BR, WebView2 bootstrapper embedded, unsigned (Q-13), updater artifacts created. `beforeBuildCommand` runs `pnpm --dir ui build` from `app/`.
