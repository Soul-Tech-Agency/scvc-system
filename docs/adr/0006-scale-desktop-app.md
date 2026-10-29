# ADR 0006: The scale desktop app (replaces the n8n flow)

**Status:** accepted (2026-10-28; user: Q-1, Q-3, Q-10, the technology and the process model; provisional, Maestro: Q-2, Q-4 to Q-9, Q-11 to Q-13), not built · **Author:** Software Architect · **Intake:** [scale-app-intake](../product/scale-app-intake.md) · **User decisions:** [decisions](../delivery/decisions.md), 2026-10-28 "scale desktop app" · **Contract it calls:** [weighing: scales and import](../../backend/crates/weighing/docs/scales-and-import.md) (`POST /tickets`), specs [scale-resend-by-event](../product/features/scale-resend-by-event.md), [stock-final-weight](../product/features/stock-final-weight.md), [third-party-weighing](../product/features/third-party-weighing.md)

## Context

At the Balanças Jundiaí scale, `gerenciadorpesagem.exe` (BJ) writes each weighing to a local SQL Server. Today an n8n flow polls it every 10 s and writes a Google Sheet. The user decided (2026-10-28) to replace it with a Windows desktop app that sends tickets to the system (`POST /tickets`) only: product id 2 skipped as n8n does; tray icon and start with Windows; offline queue with automatic resend (Starlink drops); a status screen (last ticket sent, errors, "Reenviar"); resend of tickets edited at the scale with a new `event_id`; other scale brands later; installer unsigned for now.

Facts that shape the design:

- **The scale PC:** Windows 10 64-bit, Starlink (drops), the BJ-850 indicator on USB, an operator logged in while the scale program runs (it is a GUI program: no weighing happens without a user session).
- **The source** (from the n8n flow): tables `Tickets`, `ProdutoTicket`, `Pessoas`, `DescontoGraoTickets`; a ticket is finished when `PesoTara`, `PesoBruto`, `PesoLiquido` > 0 and `Codigo` is filled; `TicketType` 0 inbound, 1 outbound; discounts `DescontoGraoId` 1 (moisture) and 2 (impurity), the highest `Porcentagem`, kg = `Porcentagem`/100 × `PesoLiquido`. The n8n's MSSQL node uses `tedious`, a TCP-only driver, so **SQL Server already answers on TCP** where the n8n runs. Unknown today: the time columns, weight units, trailer plates, a pesagem avulsa flag, a change column, a cancel flag (see Facts needed).
- **The API contract is ready** and needs no change: an integration key with `ticket:create`; `scale_id`, `external_id`, `scale_code`, `direction`, whole-kg weights, ISO 8601 times with offset, optional participants, product, plates, discounts with `weight_kg` up to 3 decimals, `third_party`; idempotency by `event_id` (≤ 200 chars, unique per scale; the same id with other data is 409 `event_id_reused`; a new id with the scale's last sent data is 200 unchanged; a new id with the scale's first version is applied); answers 201, 200, 400, 401, 403, 404, 409 (`event_id_reused`, `ticket_in_stock`, `ticket_conflict`), 422, 429, 5xx.
- **The team writes Rust** (backend, MCP) and TypeScript (frontend). The repository has no desktop code and no CI workflow yet (GitHub, `LvDias/scvc-system`).

## Decision drivers

1. Never lose a ticket and never duplicate one: durable local queue, idempotent sends.
2. Read the scale's database without ever disturbing the scale program: read-only, short queries, least privilege.
3. Nothing secret in plain files or logs.
4. Small, unattended, non-technical install on a Windows 10 PC; updates without a visit.
5. Other brands plug in without touching the queue, the sender, or the UI.
6. The team's existing skills and tools; least new infrastructure.

## Decision 1: technology

| Option | For | Against |
|---|---|---|
| **A. Tauri 2 + a Rust core** | The team's language; the core (queue, sender, adapters) is plain Rust, testable on Linux; small NSIS installer (~10 MB) with per-user install; official plugins for tray, autostart, single instance, and **signed updates** (its own update signature, independent of Authenticode); SQL Server through `tiberius` (TCP, SQL or Windows auth, TLS through Windows' SChannel with `native-tls`); status screen in HTML/TS | Needs WebView2: present on updated Windows 10, and the installer embeds its bootstrapper for the rest; `tiberius` has no shared-memory or named-pipe transport (TCP is on, see Context) |
| B. .NET 10 worker + WinForms tray | First-party SQL client (every transport), DPAPI and services built in, mature on Windows | A second backend language and toolchain for one app; self-contained installer ~40-70 MB; no reuse of the team's Rust or tests |
| C. Rust without a webview (`tray-icon` + `egui`) | No WebView2; smallest | Hand-made updater, autostart, single instance; a less familiar UI toolkit for the screens |
| D. Electron | Familiar web stack | ~100 MB, Node runtime, larger attack surface; nothing gained over A |

**Recommendation: A**, Tauri 2 (current stable 2.x, pinned) with `tiberius` (`native-tls`, `winauth` features), `rusqlite` (bundled SQLite, WAL), `reqwest` (`rustls-tls`, webpki roots), `rust_decimal`, `chrono` + `chrono-tz`, `tracing` + `tracing-appender`, `keyring` (Windows Credential Manager backend). B is the fallback if the facts show TCP can't be used (Decision 7).

## Decision 2: process model

| Option | For | Against |
|---|---|---|
| **A. One tray app in the operator's session, started at logon** (HKCU `Run`, Tauri autostart plugin; single instance) | One process, no IPC, no admin rights to install or update; the tray icon and the screens are the same process | Doesn't run while nobody is logged on |
| B. Windows service (reader + sender) + tray app (UI) over IPC | Runs before logon and after logoff | Two processes and an IPC contract; admin to install and update; a service can't show the tray; secrets must be readable by the service account (machine-scope) |

**Recommendation: A.** Tickets are created only while the scale program runs in a logged-on session, so the app runs whenever there is something to read; a queue left at logoff or shutdown is sent at the next logon (a delay, never a loss). The app stays in the tray when its window closes; "Sair" in the tray menu asks for confirmation ("O envio dos tickets para até você abrir de novo."). If the facts show several Windows accounts operate the scale, each runs its own instance with its own setup; their sends are idempotent (Decision 4), so two instances never duplicate a ticket. B stays possible later (the core is the same crate).

## Decision 3: the brand-adapter boundary

The core knows tickets, never tables. Each brand is a crate implementing:

```rust
pub trait ScaleSource: Send + Sync {
    fn brand(&self) -> &'static str;                       // "bj"
    async fn read_since(&self, cursor: &SourceCursor, limit: u32) -> Result<SourceBatch, SourceError>;
    async fn read_window(&self, since: DateTime<Utc>, limit: u32, after: Option<&str>) -> Result<SourceBatch, SourceError>;
    async fn read_one(&self, external_id: &str) -> Result<Option<SourceRead>, SourceError>;
}

pub struct SourceBatch { pub items: Vec<SourceRead>, pub next_cursor: SourceCursor }
pub enum SourceRead {
    Finished(ScaleTicket),                                  // ready to send
    Open { external_id: String },                           // first weighing only: watch it
    Skipped { external_id: String, reason: SkipReason },    // product 2, cancelled, ...
}
pub struct ScaleTicket {                                     // brand-free, maps 1:1 to RegisterTicketBody
    pub external_id: String, pub scale_code: String, pub direction: Direction,
    pub tare_weight_kg: i32, pub gross_weight_kg: i32,
    pub first_weighing_at: DateTime<FixedOffset>, pub second_weighing_at: DateTime<FixedOffset>,
    pub tractor_plate: Option<String>, pub trailer_plates: Vec<String>,
    pub product: Option<Code>, pub participants: Vec<Participant>, pub discounts: Vec<Discount>,
    pub third_party: bool,
}
```

- **The adapter owns:** the SQL (fixed, parameterized, read-only), the brand's rules (finished, skipped, direction, first/second weighing, discount math, units), the time zone conversion (Decision 8), and its own cursor format (`SourceCursor` is an opaque string the core stores). The **core owns:** the import body, the fingerprint, the `event_id`, the queue, the sender, the answers, the UI.
- `SkipReason` is shown on the status screen ("Produto 2: não enviado"). The skipped product ids are a setting of the adapter (`skip_product_ids`, default `[2]` for BJ, the user's decision), not code.
- A new brand is a new crate (`source-<brand>`) and a line in the adapter registry chosen by the setup (`brand`); the core, queue, and UI don't change. The test kit (Decision 12) is shared: a brand ships its schema fixture and the expected `ScaleTicket`s.

**BJ mapping** (from the n8n; columns marked ? are to be confirmed by the facts):

| API field | BJ source |
|---|---|
| `external_id` | `Tickets.Id` |
| `scale_code` | `Tickets.Codigo` |
| `direction` | `TicketType` 0 → `inbound`, 1 → `outbound` |
| `gross_weight_kg`, `tare_weight_kg` | `PesoBruto`, `PesoTara` (kg? whole?) |
| `first_weighing_at`, `second_weighing_at` | inbound: gross time then tare time; outbound: tare then gross (time columns ?) |
| `tractor_plate`, `trailer_plates` | `PlacaCavalo`; trailer plates ? |
| `product` | `ProdutoTicket.ProdutosId` and its name (`Produtos.Nome`?) |
| `participants` | `ProdutorId` → `producer`; `ClienteFornecedorId` → `customer` (Q-5); `external_id` = `Pessoas.Id`, `name` = `Pessoas.Nome` |
| `discounts` | `DescontoGraoId` 1 "Umidade", 2 "Impureza": highest `Porcentagem`, `discount_percentage` = it, `weight_kg` = the scale's stored kg when the table has one, else `Porcentagem`/100 × `PesoLiquido` in exact decimal (Q-11 when more than 3 places); `measured_value` when stored |
| `third_party` | the BJ avulsa flag, if any (Q-6); `false` until known |

## Decision 4: change detection and `event_id`

**New and open tickets.** Every 10 s (as the n8n) the core calls `read_since(cursor)`: BJ answers tickets with `Id > cursor` in `Id` order (at most 200) plus the ids in the local **open set**. A ticket still at its first weighing goes into the open set and is read again each cycle until it is finished, skipped, or older than the window; the cursor advances past it without losing it (the n8n's one-by-one cursor would stop or skip there).

**Edited tickets.** The BJ schema may have no reliable change column, and an edit can touch only a child table (`DescontoGraoTickets`, `ProdutoTicket`), which a `rowversion` on `Tickets` would not see. So the change detector is a **content fingerprint**: SHA-256 of the canonical JSON (keys sorted, no spaces) of the import body without `event_id` and `scale_id`. Every 5 minutes the core calls `read_window(since = now − 30 days)` in pages and compares each finished ticket's fingerprint with the last one it sent; a difference enqueues a new version. If the facts show a `rowversion`/updated column on **all four** tables, the BJ adapter may use it to narrow the window; the fingerprint stays the decision. The window (default 30 days, Q-9) is a setting; an older edit reaches the system through "Reenviar" on the status screen. Volume is to be confirmed (Facts needed); a scale's month of tickets read once in 5 minutes on the same PC is assumed light, and the page size bounds each query.

**`event_id`:** `"{brand}:{external_id}:{n}:{fp16}"`, where `n` is the ticket's local version number (1 for the first send, +1 each time a different fingerprint is enqueued or "Reenviar" is pressed) and `fp16` the first 16 hex characters of the fingerprint (e.g. `bj:9001:2:5f1c0a9e3b7d2e41`, far below 200 characters). It is created **once, at enqueue**, stored with the queued item, and reused on every retry of that item. So:

- a retry after a timeout is the same event: the API applies it once (AC-1, AC-6 of the resend spec);
- an edit is a new event and updates the ticket (AC-3);
- the operator going back to an earlier version is a **new** `n`, so it is applied (AC-8's "back to the first version"); an id built from the content alone would repeat the old id and be answered as already applied;
- a lost local database (reinstall) restarts `n` at 1; a same-content send then repeats an applied id, which is harmless (200), and a different content has another `fp16`, so `event_id_reused` can't happen by construction; a second instance on the same PC behaves the same.

## Decision 5: the local queue and the answers

**SQLite** in `%LOCALAPPDATA%\SCVC\Balanca\balanca.db` (WAL, `synchronous=FULL`, one writer, `user_version` as its schema version). The non-secret settings (API URL, `scale_id`, brand, SQL host/instance/database, window, start date) live apart in `settings.json` in the same folder, written atomically (temporary file + rename), so a damaged database never loses the setup (Decision 14). Tables: `cursor`, `open_tickets`, `tickets` (per `external_id`: last read fingerprint, last sent fingerprint, version `n`, system ticket id, last answer), `outbox` (`external_id`, `event_id`, `body`, `fingerprint`, `state` pending | sending | done | blocked | failed, `attempts`, `next_attempt_at`, `last_status`, `last_code`, `last_message`, `enqueued_at`), `activity` (the status screen's recent events, 500 rows kept).

- **At most one pending item per ticket:** a newer version replaces an older item still `pending` (not one `sending`); its event id is discarded, never sent, so the next is the newer content.
- **Order:** oldest second weighing first (the import's retroactive rule), one request at a time.
- **Bodies are deleted from `outbox` once `done`** (only the fingerprint and the answer stay in `tickets`): the queue keeps names of producers and plates (personal data) only while needed. `done` items older than 30 days are removed.

| Answer | Meaning | Action |
|---|---|---|
| 201, 200 | created, unchanged, updated, or repeat | `done`; store the fingerprint and the system ticket id |
| 409 `ticket_in_stock` | the change moves stock of a posted ticket | `blocked`: "Desfaça o lançamento no sistema e toque em Reenviar."; retried every hour with the **same** event id (the resend spec's AC-4: it applies after a revert) |
| 409 `ticket_conflict` | the ticket was removed in the system | `failed`, never retried; shown |
| 409 `event_id_reused` | should not happen (Decision 4) | `failed`; "Reenviar" makes a new version; logged as a defect |
| 422 `invalid` | the data breaks a rule (field and message in the answer) | `failed` for this content; shown with the field; a new edit at the scale or "Reenviar" makes a new version |
| 400 | a body the API can't read: a defect | `failed`; shown; logged |
| 401, 403, 404 (`not_found` on the scale) | key revoked or without `ticket:create`; scale removed or wrong `scale_id` | **the whole queue pauses**; status "Configuração inválida" with the cause; retried every 15 minutes and after the setup is saved |
| 429 | rate limited | wait `Retry-After` (else 60 s); the queue pauses that long |
| 5xx, timeout, DNS/TLS/connection error | the API or the link is down | stays `pending`; exponential backoff with jitter from 5 s to 10 minutes, no attempt limit; the queue pauses (head of line) while the link is down |

Timeouts: 10 s to connect, 30 s per request. A request interrupted after sending is `sending` at restart and is sent again with the same event id (safe by Decision 4).

## Decision 6: secrets

- **The integration key** (`<id>.<secret>`) and the **SQL password** (if SQL authentication) are kept in **Windows Credential Manager** (`keyring`, generic credentials `SCVC Balança/api-key` and `SCVC Balança/sql`), which encrypts them with the user's DPAPI key. Never in `settings`, files, environment, command lines, the webview's storage, or logs.
- The setup screen writes them once; the UI never reads a secret back (it shows "Chave salva" and "Trocar").
- **Preferred SQL authentication: Windows authentication** of the operator's account (no SQL password at all), when the facts show a login can be created for it (Decision 7).
- The key: a dedicated integration key of the company with **`ticket:create`** and, recommended, **`scale:read`** so the setup can show the scale's name and check `scale_id` before the first ticket (Q-4). Revoking the key in the system stops the app at the next send (401: paused).

## Decision 7: read-only SQL access

- A dedicated login (`scvc_leitura`, Windows or SQL), user in the BJ database with **`SELECT` on the four tables (and `Produtos` if used) only**: no `db_owner`, no `sa`. Created once by whoever holds the SQL admin password (the scale vendor or the user), with a script the slice provides. If no admin access exists, the app runs with the credentials the n8n uses today, and the residual risk is recorded (Q-12).
- The adapter issues only fixed parameterized `SELECT`s (no dynamic SQL), each with `SET LOCK_TIMEOUT 2000` at `READ COMMITTED` (no `NOLOCK`: a half-written ticket must never be sent), paged, so a query never blocks the scale program for more than 2 s; a lock timeout skips the cycle.
- Connection: TCP to the instance the n8n uses (host, port or named instance through SQL Browser), `TrustServerCertificate` only for `localhost`; encryption as the server offers it.

## Decision 8: time of the weighings

The weighing times are taken from the BJ columns as the scale program wrote them, assumed local time without offset (`datetime`; to confirm). The adapter converts them with the IANA zone of the setup (`America/Sao_Paulo` by default, not the PC's zone, which may be wrong), so each time leaves with its offset (`-03:00`); a `datetimeoffset` column is used as it is. The status screen warns when the PC clock differs from the API's `Date` header by more than 5 minutes ("O relógio do computador está errado"), because the scale program stamps tickets with it.

## Decision 9: logging

`tracing` to `%LOCALAPPDATA%\SCVC\Balanca\logs\balanca.log`, daily files, 14 kept. Logged: cycle summaries, `external_id`, `event_id`, status codes, error codes and messages, timings, SQL errors without the connection string. **Never:** the key, the SQL password or connection string, request or answer bodies, names, documents, plates. The status screen reads the `activity` table, not the log. "Copiar diagnóstico" puts version, settings without secrets, queue counts, and the last 50 activity lines on the clipboard for support.

## Decision 10: screens

pt-BR, in the Tauri window (opened from the tray): **Configuração** (API address, key, scale chosen by its id and shown by name, SQL connection with "Testar", start date, window), with the backlog's progress ("Enviando tickets desde {data}: 120 de 1.430") on the status screen, **Status** (link and SQL state, last ticket sent, the queue with counts by state, errors with their message, "Reenviar" per ticket and "Reenviar ticket nº" by code), and the tray icon's state (ok, sending, paused, error) and menu (Abrir, Pausar envio, Sair). Strict CSP, no remote content, only the app's own Tauri commands enabled in its capabilities, devtools off in release. The designer specifies them (D3a).

## Decision 11: install and update

- **Installer:** Tauri's NSIS, **per-user** (no admin, `%LOCALAPPDATA%\Programs`), WebView2 bootstrapper embedded, unsigned (the user accepted the SmartScreen warning). Downloaded only from our domain over HTTPS, its SHA-256 published next to it.
- **First run:** the setup screen; nothing is read until it is saved and tested. The setup asks a **start date** (required, Q-1, user): the app sends **every finished ticket whose second weighing is on or after that date, oldest first** (the import's retroactive rule), then follows new ones. The BJ adapter's first cursor is the lowest `Id` with a second weighing on or after the date; the backlog is read in pages of 200 per cycle and queued in second-weighing order, so a long backlog never holds a large query or a large request. Tickets before the date are never read. Changing the date later only widens: an earlier date sends the older tickets (already sent ones repeat harmlessly, Decision 4); a later date stops nothing already queued.
- **Updates:** Tauri updater, checking once a day and on "Verificar atualização"; the update package is **signed with the updater's key** (minisign; private key only in CI secrets, public key built into the app), served over HTTPS from our own host (Q-3, user: checked once a day and on demand), installed when the queue is idle. A failed or unsigned update is refused and logged. **No downgrade:** an update whose version isn't strictly greater than the running one is refused (the updater's version check, plus a test), even if signed, so a replayed old signed package can't bring back a fixed defect; a bad release is fixed forward with a higher version. Authenticode signing later replaces only the SmartScreen warning.
- **Cutover** (Q-10, user): the n8n flow is stopped the day the app is set up; no parallel run.

## Decision 12: where the code lives, CI, and tests

```
desktop/scale-app/
  CLAUDE.md                 index (rules, Pending, topic files)
  docs/                     setup.md, bj-source.md, queue.md, release.md
  Cargo.toml                its own workspace (not backend's: Windows/Tauri deps stay out of the backend build)
  crates/core/              ScaleTicket, body, fingerprint, event_id, queue (SQLite), sender, answers, scheduler, the ScaleSource trait
  crates/source-bj/         the BJ adapter (tiberius)
  crates/secrets/           SecretStore trait; Credential Manager impl (Windows); in-memory fake
  app/src-tauri/            tray, autostart, single instance, updater, commands, wiring
  app/ui/                   the screens (TypeScript + Vite, no framework needed)
  tests/fixtures/bj/        schema DDL (from the real DB, schema only) and anonymized seed rows
```

- **CI** (GitHub Actions, the repository's first workflow, DevOps): Linux job, `cargo test` of `core` and `source-bj` with SQL Server in Docker (`mcr.microsoft.com/mssql/server`, the major version closest to the scale's); Windows job (`windows-latest`), `cargo test` of the workspace and `cargo tauri build`, uploading the installer, the updater package, and its signature as artifacts; a release tag publishes them to the update host. Triggered only on changes under `desktop/` (and `backend/openapi.json` for the contract test).
- **Adapter tests:** against SQL Server in Docker loaded with the observed BJ schema and fixtures covering: finished vs open vs incomplete, product 2, inbound vs outbound weighing order, several discount rows (highest wins), discount math with decimals, missing names or codes, plates, time conversion, an edit in a child table detected by the fingerprint, a lock held by another session (cycle skipped, nothing sent).
- **Contract tests:** the body built by `core` validates against `RegisterTicketBody` in `backend/openapi.json` (read from the repository at test time); every status `POST /tickets` documents has a row in the answers table (a test lists them from the spec); a test against a real API (the backend's docker compose) runs in the integration job: create, repeat (200), edit (200 updated), back to the first version (applied), `ticket_in_stock` path.
- **Core tests:** queue durability across a killed process, replace-pending, backoff and pauses, event id reuse on retries and new `n` on edits, deletion of sent bodies, no secret or name in logs (a test scans the log output).
- **Desktop QA** on a Windows 10 VM: install without admin and with SmartScreen, autostart at logon, tray states, network off/on (Starlink), API down, SQL down, sleep and resume, logoff/logon and reboot with items queued, update from version N to N+1 (and a tampered package refused), two Windows users.

## Decision 13: security analysis

| Threat | Mitigation |
|---|---|
| Key theft from the PC | Credential Manager (DPAPI, the user's account); never in files or logs; the key holds only `ticket:create` (+ `scale:read`); revocable in the system, after which the app pauses |
| The key used for other scales of the company | Integration keys are per company, not per scale: accepted; the audit records the key on every ticket |
| A forged ticket from the PC | Whoever controls the PC controls the scale database already; the system audits by key and shows "Corrigido pela balança" on changes |
| Damage to the scale database | Read-only login with `SELECT` on four tables; fixed parameterized queries; lock timeout |
| Malicious update | Updates signed with a key only CI holds, verified against the public key built in; HTTPS; refused if unsigned |
| Unsigned installer trains click-through | Single download location on our domain with its SHA-256; Authenticode later (Q-13) |
| Personal data on the PC | Bodies deleted once sent; folder in the user's profile; logs without names, plates, or documents |
| Webview attacks | No remote content, strict CSP, minimal Tauri capabilities, no local HTTP server, no inbound port |
| TLS to the API | `rustls` with webpki roots, no certificate bypass option for the API |
| Lost or duplicated ticket | Durable queue, same event id on retries, version `n` on edits |

`security-qa` reviews D1, D2, D3, and D4 before the pilot.

## Decision 14: local data lifecycle and failures

All local state is in `%LOCALAPPDATA%\SCVC\Balanca\` (`settings.json`, `balanca.db`, `balanca.bak.db`, `logs\`) plus the two Credential Manager entries. The scale's database is the source of truth: everything local except the secrets and the queue's not-yet-sent versions can be rebuilt by reading it again from the start date, and a rebuilt send is harmless (Decision 4).

- **Uninstall:** removes the program; **keeps the data folder and the credentials** by default, so a reinstall or a repair continues where it stopped (same cursor, queue, and version numbers, nothing resent). The uninstaller offers an unchecked option "Apagar também os dados e a chave deste computador"; when checked it deletes the folder and both credentials (an NSIS uninstall hook), and when the queue holds unsent items it first says "{n} tickets ainda não foram enviados ao sistema. Eles serão enviados de novo só se você instalar e escolher a data de início de novo."
- **Reinstall after a wipe:** a first run: setup, key, start date. Tickets already in the system are sent again with version 1 and answered 200 unchanged (or applied when they changed at the scale since). The only loss: a ticket whose current content equals an earlier version than its last one sent is answered as a repeat; the status screen shows "Base local recriada em {data}" so support knows.
- **Schema of `balanca.db`:** forward-only, additive migrations at start, numbered by `user_version`. An app older than the database's `user_version` (a manual downgrade) **refuses to run** and says "Esta versão é mais antiga que os dados deste computador. Instale a versão mais recente." (fail closed, never writes an older shape).
- **Corrupt database:** at start, and before each daily backup, `PRAGMA quick_check`; any `SQLITE_CORRUPT`/`SQLITE_NOTADB` at run time triggers the same path. Sending stops; the file is renamed `balanca.corrupt-{timestamp}.db` (kept for support, never read again); then the app restores **`balanca.bak.db`** if it passes `quick_check`, else creates an empty database. Either way it then reads from the backup's cursor (or the start date) and the 30-day window catches up; the status and the tray show "Base local recriada", logged. The **daily backup** is SQLite's online backup API to `balanca.bak.db` (one copy, replaced only after the new one passes `quick_check`).
- **`settings.json` unreadable:** the setup screen opens with the fields it could read; the database and the credentials are untouched.
- **Disk full or almost:** every write (enqueue + cursor advance) is one transaction, so a failed write advances nothing and nothing is lost (the scale's database still has the ticket). Each cycle checks the volume's free space: **below 200 MB** the app stops reading new tickets and keeps sending (sending frees space, Decision 5), the status and the tray show "Pouco espaço em disco", and it resumes above 300 MB. It never fills the disk the scale program writes to. Logs are capped at **100 MB** in total (oldest files deleted first, besides the 14-day rotation); a failed log write is dropped, never an error.
- **Credential missing or unreadable** (another Windows profile, a wiped vault): the queue pauses with "Configuração inválida: informe a chave de novo"; nothing is lost.

## Decision 15: performance budgets

Volume is a fact still to collect (Facts needed, item 8); these budgets assume a single scale's volume (hundreds of tickets a day) and are checked by QA [Desktop] in D5 on a Windows 10 VM with 2 vCPU and 4 GB, then revisited with the real numbers.

| Budget | Value |
|---|---|
| A new finished ticket reaches the system (link up) | ≤ 30 s at p95 (10 s cycle + send) |
| Backlog throughput (first run, after an outage), link up | ≥ 60 tickets/min sustained (one request at a time); a 10,000-ticket backlog in under 3 h |
| CPU, idle (tray only, nothing to send) | ≤ 1% of one core averaged over 5 min |
| CPU, during the 5-minute window rescan | ≤ 2 s of SQL time per scan, ≤ 10% of one core averaged over the scan |
| Each SQL query | ≤ 200 ms at p95; pages of 200 rows; `LOCK_TIMEOUT` 2 s (Decision 7) |
| Memory, window closed | ≤ 60 MB working set (the window is **destroyed** on close, so WebView2's processes exit; recreated on open) |
| Memory, window open | ≤ 250 MB including WebView2 |
| Start at logon to tray icon | ≤ 5 s |
| Disk | `balanca.db` ≤ 50 MB with 30 days of tickets (bodies deleted once sent); logs ≤ 100 MB; backup = one copy |
| Installer | ≤ 15 MB (WebView2 bootstrapper embedded, not the offline runtime) |

A budget missed in D5 is a defect for the Desktop Application Engineer, unless the facts show a higher volume, in which case the Architect revises the budget.

## Facts needed from the scale computer

Collected by the user or a remote session (D0), before D2 is finished:

1. Windows 10 build, WebView2 present, the Windows accounts that operate the scale, whether the PC sleeps, antivirus, proxy.
   - **Answered (user, 2026-10-29), accounts:** usually one person operates the scale; some companies may have more than one. Covered: one instance per Windows account, each with its own setup, and idempotent sends, so two instances never duplicate a ticket (Decisions 2 and 4).
2. SQL Server version and edition, instance name, TCP port or SQL Browser, authentication mode; where the n8n runs (same PC?) and the credentials it uses; who holds the SQL admin password (to create the read-only login).
3. **Schema only** (SSMS "Gerar scripts", no data) of `Tickets`, `ProdutoTicket`, `Pessoas`, `DescontoGraoTickets`, and the product table; whether any has a `rowversion` or an updated-at column.
4. Which columns hold the first and second weighing times, their type (`datetime` or `datetimeoffset`), and the PC's time zone.
5. Weight units (kg whole? tons?), `PesoLiquido` and the discount columns (a stored kg? `measured_value`?).
6. Trailer plates, carrier and driver columns, a pesagem avulsa flag, a cancelled or deleted flag (and whether the program deletes rows).
7. What product id 2 is, and its name.
8. Tickets per day (usual and peak) and the current highest `Id`; whether `Id` is an identity.
9. Which fields the operator edits after a ticket is finished, and how long after.
   - **Answered (user, 2026-10-29):** the operator sometimes edits a finished ticket, right away or a few days later. Covered: the content fingerprint over the 30-day window (Decision 4, Q-9) catches both; an older edit goes through "Reenviar". Which fields are edited is still to confirm with the schema.
10. Ten anonymized rows of each table (names and plates replaced) for the fixtures.

## Slices, owners, and dependencies

Contract first: the `ScaleSource` trait and `ScaleTicket` (Decision 3), the outbox and answers (Decision 5), and the event id (Decision 4) are the contract between the core and the adapters; the backend's `RegisterTicketBody` is the contract with the API.

| # | Owner | Change | Files | Starts after |
|---|---|---|---|---|
| D0 | Maestro with the user (remote session), Desktop Application Engineer | Facts needed, the read-only login script run, the schema and fixtures exported | `desktop/scale-app/tests/fixtures/bj/`, `desktop/scale-app/docs/bj-source.md` | now |
| D1 | Desktop Application Engineer A | Workspace, `core` (types, trait, body, fingerprint, event id, queue, sender, answers, scheduler), `secrets` trait and fake, contract tests against `openapi.json`, docs `CLAUDE.md`, `queue.md` | `desktop/scale-app/{Cargo.toml,CLAUDE.md,docs/queue.md,crates/core,crates/secrets}` | now; **day 1 deliverable:** the trait and `ScaleTicket` committed for D2 |
| D2 | Desktop Application Engineer B | `source-bj` with the mapping, open set, window, lock timeout; Docker fixtures and tests; the read-only login script | `desktop/scale-app/crates/source-bj/`, `tests/fixtures/bj/`, `docs/bj-source.md` | D1's trait (day 1); finished after D0's schema |
| D3a | UX/UI Designer | The setup and status screens and the tray states (pt-BR) | `desktop/scale-app/docs/design/{setup,status}.md` | now |
| D3 | Desktop Application Engineer A (after D1) | Tauri shell: tray, autostart, single instance, screens, Credential Manager store, logs and rotation, clock check, updater client, wiring | `desktop/scale-app/app/`, `crates/secrets/` (Windows impl), `docs/setup.md` | D1; screens after D3a |
| D4 | DevOps | GitHub Actions (Linux tests with SQL Server, Windows build), the updater key in CI secrets, the update and download host, `release.md` | `.github/workflows/scale-app.yml`, `desktop/scale-app/docs/release.md`, the host's config | now (skeleton build), full after D3 |
| D5 | QA [Desktop Applications] | Test plan now; runs on a Windows 10 VM against D3 builds; then the pilot checklist | `desktop/scale-app/docs/qa-plan.md` | plan now; runs after D3 + D4 |
| D6 | QA [Security] | Review of D1 to D4 (secrets, SQL, updater, webview, logs) | read-only | D1 to D4 |
| D7 | Desktop Application Engineer A, DevOps, the user | Pilot at the scale: install, setup, n8n stopped, first day watched | — | D5 and D6 approved |

Parallel start: **D0, D1, D3a, D4 (skeleton), and the D5 plan start now**; D2 starts on D1's day-1 trait; D3 follows D1. No backend change; the root `CLAUDE.md` gains one line for `desktop/` and the agents table its desktop roles (Maestro, shared file).

## Consequences

- **Good:** the scale sends every ticket, edited ones included, idempotently, through Starlink drops; one Rust core for every future brand; no change to the API.
- **Costs:** a Windows build and an update host to run; WebView2 as a dependency; an unsigned installer until Authenticode; a desktop app the team must support remotely ("Copiar diagnóstico").
- **Reversibility:** the n8n flow can be restarted (it writes only the sheet); the app sends through the public import, so stopping it loses nothing already sent.

## Answers (2026-10-28)

| # | Question | Answer | By |
|---|---|---|---|
| Q-1 | Which tickets the first run sends | every finished ticket since a date chosen at setup, oldest first (Decision 11) | user |
| Q-2 | Windows accounts | one account; per-user install | Maestro, provisional |
| Q-3 | Updates | automatic, checked once a day, signed packages from our own host | user |
| Q-4 | The key's permissions | a dedicated key with `ticket:create` and `scale:read` | Maestro, provisional |
| Q-5 | Roles | `ProdutorId` = producer, `ClienteFornecedorId` = customer in both directions, unless the schema shows otherwise | Maestro, provisional |
| Q-6 | Pesagem avulsa | `third_party` `false` until BJ's flag is known | Maestro, provisional |
| Q-7 | Product 2 | stays skipped; named on the status screen | Maestro, provisional |
| Q-8 | Deleted or cancelled at the scale | not sent; nothing removed in the system; shown on the status screen | Maestro, provisional |
| Q-9 | Edit window | 30 days automatically; older through "Reenviar" | Maestro, provisional |
| Q-10 | Cutover | the n8n stopped the day the app is set up; no parallel run | user |
| Q-11 | Discount with more than 3 decimals | the scale's stored kg if any; else round half up to 3 places and log | Maestro, provisional |
| Q-12 | No SQL admin access | the n8n's credentials for the pilot; a read-only login within the first month | Maestro, provisional |
| Q-13 | Authenticode | before a second customer | Maestro, provisional |

Technology (Decision 1 A, Tauri 2 with a Rust core) and process model (Decision 2 A, tray app in the operator's session): user.
