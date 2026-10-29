# Scale app (aplicativo da balança)

Windows tray app that reads a scale program's local database and sends finished tickets to the system through `POST /tickets`. Spec: `docs/product/features/scale-app.md`; design: `docs/adr/0006-scale-desktop-app.md` (both at the repository root). Its own Cargo workspace, outside `backend/`.

| Path | What |
|---|---|
| `crates/core/` | brand-free core: `ScaleTicket`, the `ScaleSource` trait, start point and read position, body, fingerprint, `event_id`, queue (SQLite), sender, answers, scheduler |
| `crates/secrets/` | `SecretStore` trait, `Secret` (redacted `Debug`, zeroized), in-memory fake; the Windows Credential Manager store comes with the Tauri shell |
| `crates/source-<brand>/` | one adapter per scale brand (`source-bj` first) |
| `app/` | Tauri shell: tray, autostart, single instance, screens, updater, wiring |

## Rules every task needs

- Never lose or duplicate a ticket: every send goes through the durable queue, and its `event_id` is made once at enqueue and reused on every retry (see `docs/queue.md`).
- The scale database is read only: fixed parameterized `SELECT`s, short, paged, lock timeout; never a write.
- No secret (integration key, SQL password, connection string) in settings, files, logs, the webview, or command lines; secrets only through `SecretStore`. Logs never carry request or answer bodies, names, documents, or plates.
- Texts the operator reads are pt-BR; code and docs in English. No inline comments in code.
- Checks: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` in this folder. The contract tests read `backend/openapi.json` from the repository.

## Adapter contract (`ScaleSource`)

The core knows tickets, never tables. An adapter owns its SQL, the brand's rules (finished, skipped, direction, weighing order, discount math, units), the time zone conversion, and its cursor format (`SourceCursor` is opaque to the core).

- `check()`: connects and runs a trivial read; used by the setup's "Testar".
- `start_cursor(since)`: the `read_since` cursor to follow from once the backlog is read. It must reach every ticket that can still finish on or after `since` (BJ: the lowest `Id` with a second weighing on or after `since`, or still open). Returning tickets the backlog already covered is harmless: the core sends nothing whose fingerprint it already sent.
- `read_window(since, limit, after)`: **finished** tickets only (`Finished`, `Skipped`, `Invalid`, never `Open`) whose second weighing is on or after `since`, **oldest second weighing first** (ties by `external_id`), at most `limit`; `after` is the page token the adapter returned as `next_after` (`None` = first page); `next_after` is `None` on the last page. Used for the first-run backlog (since = the setup's start date) and for the edit scan (since = now − window).
- `read_since(cursor, open, limit)`: tickets after the cursor in the brand's order, at most `limit`, plus a fresh read of **every** id in `open` that still exists, beyond `limit` (tickets the core saw at their first weighing); an open id not returned is taken as deleted at the scale (shown under "Excluídos ou cancelados", AC-36b); `next_cursor` passes everything returned, open ones included (the core keeps them in its open set).
- `read_one(external_id)`: the ticket as it is now, for "Reenviar"; `None` when it no longer exists.
- `count_window(since)` (optional, default `None`): how many finished tickets `read_window(since, …)` would return, for the backlog's progress.
- `SourceRead`: `Finished { ticket, notes }` ready to send (`notes`: `ProductIgnored` for a product-2 row dropped (AC-13a), discounts not sent, rounded kg); `Open` waits silently; `Skipped` (`ExcludedProduct`, `Cancelled`) never sent, counted; `Invalid { problem }` not sent, shown as an error, read again on change.
- `SourceError`: `Unavailable` (cannot connect), `LockTimeout` (cycle skipped, nothing sent), `Query`, `Config`. Messages never carry the connection string or a password.
- The core also drops any `Finished` ticket whose second weighing is before the start date and validates the brand-free rules (second weighing not before the first, discounts only inbound, at most 3 decimal places, total not above net).

## Pending

- Backlog progress needs `count_window` in each adapter (else the screen shows no total).
- Facts from the scale computer (ADR 0006, "Facts needed"): units, time columns, trailer plates, avulsa flag, cancel flag, product name. The BJ adapter marks its assumptions until they arrive.
- Q-2, Q-4 to Q-9, Q-11 to Q-13 are provisional (Maestro, 2026-10-28).

## Topic files

| File | Read when |
|---|---|
| `docs/queue.md` | the queue, the `event_id`, the answers, the scheduler, the start date |
