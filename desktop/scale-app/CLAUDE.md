# Scale app (aplicativo da balança)

Windows tray app that reads a scale program's local database and sends finished tickets to the system through `POST /tickets`. Spec: `docs/product/features/scale-app.md`; design: `docs/adr/0006-scale-desktop-app.md` (both at the repository root). Its own Cargo workspace, outside `backend/`.

| Path | What |
|---|---|
| `crates/core/` | brand-free core: `ScaleTicket`, the `ScaleSource` trait, start point and read position, body, fingerprint, `event_id`, queue (SQLite), sender, answers, scheduler |
| `crates/secrets/` | `SecretStore` trait, `Secret` (redacted `Debug`, zeroized), in-memory fake, `CredentialSecretStore` (Windows Credential Manager) |
| `crates/shell/` | shell logic without Tauri: paths, logs, setup model and validation, brand registry, connection checks, status and list views, tray state and icons, diagnostics |
| `crates/source-<brand>/` | one adapter per scale brand (`source-bj` first) |
| `app/` | Tauri shell (`src-tauri`, Windows only, outside `default-members`): tray, autostart, single instance, notifications, window state, updater, commands, wiring; `ui/` the screens (TypeScript + Vite) |

## Rules every task needs

- Never lose or duplicate a ticket: every send goes through the durable queue, and its `event_id` is made once at enqueue and reused on every retry (see `docs/queue.md`).
- The scale database is read only: fixed parameterized `SELECT`s, short, paged, lock timeout; never a write.
- No secret (integration key, SQL password, connection string) in settings, files, logs, the webview, or command lines; secrets only through `SecretStore`. Logs never carry request or answer bodies, names, documents, or plates.
- Texts the operator reads are pt-BR; code and docs in English. No inline comments in code.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` in this folder (default members); `pnpm --dir app/ui test` and `pnpm --dir app/ui build`. `app/src-tauri` builds only on Windows: `pnpm --dir app/ui build`, then `cargo check -p scale-app` and `cargo tauri build` in the Windows CI job. The contract tests read `backend/openapi.json` from the repository.

## Adapter contract (`ScaleSource`)

The core knows tickets, never tables. An adapter owns its SQL, the brand's rules (finished, skipped, direction, weighing order, discount math, units), the time zone conversion, and its cursor format (`SourceCursor` is opaque to the core).

- `check()`: connects and runs a trivial read; used by the setup's "Testar".
- `start_cursor(since)`: the `read_since` cursor to follow from once the backlog is read. It must reach every ticket that can still finish on or after `since` (BJ: the lowest `Id` with a second weighing on or after `since`, or still open). Returning tickets the backlog already covered is harmless: the core sends nothing whose fingerprint it already sent.
- `read_window(since, limit, after)`: **finished** tickets only (`Finished`, `Skipped`, `Invalid`, never `Open`) whose second weighing is on or after `since`, **oldest second weighing first** (ties by `external_id`), at most `limit`; `after` is the page token the adapter returned as `next_after` (`None` = first page); `next_after` is `None` on the last page. Used for the first-run backlog (since = the setup's start date) and for the rescans (since = now − 2 days every 30 s, now − window every 5 minutes).
- `read_since(cursor, open, limit)`: tickets after the cursor in the brand's order, at most `limit`, plus a fresh read of **every** id in `open` that still exists, **whatever `limit` is** (the limit bounds only the new tickets) (tickets the core saw at their first weighing); an open id not returned is taken as deleted at the scale (shown under "Excluídos ou cancelados", AC-36b); `next_cursor` passes everything returned, open ones included (the core keeps them in its open set).
- `read_one(external_id)`: the ticket as it is now, for "Reenviar"; `None` when it no longer exists.
- `count_window(since)` (optional, default `None`): how many finished tickets `read_window(since, …)` would return, for the backlog's progress.
- `transport_allowed()` (optional, default `None`): whether the database lets the app read the driver and the carrier. Asked before every read, so the adapter keeps the answer until the app starts again, or until a read is refused for a column; the first yes reads the backlog once more.
- `SourceRead`: `Finished { ticket, notes }` ready to send (`notes`: `ProductIgnored` for a product-2 row dropped (AC-13a), discounts not sent, rounded kg); `Open` waits silently, and its `details` (what the scale already knows; `None` for an excluded product) go in the list of tickets in progress; `Skipped` (`ExcludedProduct`, `Cancelled`) never sent, counted; `Invalid { problem }` not sent, shown as an error, read again on change.
- `SourceError`: `Unavailable` (cannot connect), `LockTimeout` (cycle skipped, nothing sent), `Query`, `Config`. Messages never carry the connection string or a password; the core logs only the variant (`SourceError::kind`), never the adapter's text.
- A ticket already open before `start_cursor` (first weighing before the cursor point, finished later) is not in the open set; the rescans (`read_window(max(now − 2 days or the window, start))`) pick it once finished.
- The core also drops any `Finished` ticket whose second weighing is before the start date and validates the brand-free rules (gross above 0 and not below tare, second weighing not before the first, discounts only inbound, discount kg not negative with at most 3 decimal places, percentage 0 to 100, total not above net).

## Pending

- Updater `pubkey` and `endpoints` are set by the release pipeline (D4); the app icons in `app/src-tauri/icons/` are placeholders (the tray icons are drawn in `crates/shell/src/icon.rs`).
- `app/src-tauri` and the screens on Windows are unverified until the Windows CI job (D4) builds them; `windows/PortugueseBR.nsh` is a copy of tauri-bundler 2.10.4's language file and must follow the bundler version CI uses.
- Backlog progress needs `count_window` in each adapter (else the screen shows no total).
- Facts from the scale computer (ADR 0006, "Facts needed"): units, time columns, trailer plates, avulsa flag, cancel flag, product name. The BJ adapter marks its assumptions until they arrive.
- The updater's `requireSignedVersion` is off, so a signature that names no version is accepted. Turning it on is a separate change: it makes the app refuse any version signed without one, so first check the `.sig` of every version still offered (0.1.1 names its version).
- Q-2, Q-4 to Q-9, Q-11 to Q-13 are provisional (Maestro, 2026-10-28).

## Topic files

| File | Read when |
|---|---|
| `docs/queue.md` | the queue, the `event_id`, the answers, the scheduler, the start date |
| `docs/setup.md` | the shell: windows, tray, data folder and its lifecycle (backup, corrupt database, disk, uninstall), secrets, setup rules, brand registry, commands, screens, webview, updates, installer |
| `docs/design/setup.md`, `docs/design/status.md` | the screen specs (D3a): fields, texts, states, accessibility |
