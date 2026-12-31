# ADR 0006: The scale desktop app (replaces the n8n flow)

**Status:** accepted (2026-10-28; user: Q-1, Q-3, Q-10, the technology and the process model; user 2026-10-29: Q-5; provisional, Maestro: Q-2, Q-4, Q-6 to Q-9, Q-11 to Q-13; Decision 16 proposed 2026-10-29), not built · **Author:** Software Architect · **Intake:** [scale-app-intake](../product/scale-app-intake.md) · **User decisions:** [decisions](../delivery/decisions.md), 2026-10-28 "scale desktop app" · **Contract it calls:** [weighing: scales and import](../../backend/crates/weighing/docs/scales-and-import.md) (`POST /tickets`), specs [scale-resend-by-event](../product/features/scale-resend-by-event.md), [stock-final-weight](../product/features/stock-final-weight.md), [third-party-weighing](../product/features/third-party-weighing.md)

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
| `participants` | `ProdutorId` → `producer`: always the grain's owner, in both directions (the stock's `owner_id`); `ClienteFornecedorId` → `customer` in both directions: on an outbound ticket the buyer (the stock's `counterparty_id`, for `finance`), on an inbound ticket informative only (the system ignores `Customer` on inbound for the stock, `weighing/docs/stock.md`) (Q-5, user 2026-10-29); `external_id` = `Pessoas.Id`, `name` = `Pessoas.Nome` |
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

- **Uninstall:** removes the program; **keeps the data folder and the credentials** by default, so a reinstall or a repair continues where it stopped (same cursor, queue, and version numbers, nothing resent). The uninstaller offers an unchecked option "Apagar também os dados e a chave deste computador"; when checked it deletes the folder and both credentials (an NSIS uninstall hook), and when the queue holds unsent items it first says "Tickets que saíram da fila sem ser enviados e ainda estão em Com erro, mais os que ainda esperam envio: {n}. Eles serão enviados de novo só se você instalar e escolher a data de início de novo." Unsent items are the open ones and the expired ones still listed in "Com erro" (2026-12-30).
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

## Decision 16: tickets removed at the scale, and the change log (slice 3)

**Status:** proposed (2026-10-29), Software Architect; the `Operacao` mapping is closed with the facts (item 2); SA-19 decided by the user (2026-10-29): the alert applies to a sent ticket of any age. The system side is [ADR 0008](0008-ticket-removed-at-scale.md). Slice 3 is labelled "D6" in the [spec](../product/features/scale-app.md#ticket-removed-at-the-scale-slice-3-d6-user-decision-2026-10-29); in this ADR's slices table D6 is the security review, so the work items here are **S3-a** and **S3-b**. The system side (the alert and the call that raises it, SA-16) is [ADR 0008](0008-ticket-removed-at-scale.md).

**Facts (user, 2026-10-29, guide `inbox/balanca/guia-banco-bj-2026-10-29.md`, items 3 and 6).** `TicketsLog` holds a full snapshot of the ticket plus `Id` bigint, `Operacao` nvarchar and `DataAlteracao` datetime. `Operacao` has two values: `ATUALIZAÇÃO` (8,056 rows, 1,109 ids) and `EXCLUSÃO` (67 rows, 67 ids, **none of them still in `Tickets`**, the last on 2026-10-28). There is no insert row. So `TicketsLog.Id` is `Tickets.Id`, and a delete really removes the row. 1,042 live tickets + 67 deleted = 1,109, which matches the ids with an update: every ticket gets at least one `ATUALIZAÇÃO`, most likely at the second weighing. That is evidence that the program logs its own saves. It does not prove that an edit made only in `DescontoGraoTickets` or `ProdutoTicket` writes a log row, and it does not prove that the log is never purged.

**Decision.** The BJ adapter reads `TicketsLog` as a **change feed**. It is the main signal for deletes and a fast path for edits. The existing detectors stay as the safety net.

1. **Reading.** Every 10 s cycle (Decision 4), after `read_since`:
   ```sql
   SET LOCK_TIMEOUT 2000;
   SELECT TOP (@limit) Id, Operacao, DataAlteracao
   FROM dbo.TicketsLog
   WHERE DataAlteracao > @t OR (DataAlteracao = @t AND Id > @id)
   ORDER BY DataAlteracao, Id;
   ```
   This is a keyset page of 200 rows, inside the same `READ COMMITTED` and lock-timeout rules (Decision 7). The adapter's opaque cursor is the last `(DataAlteracao, Id)` it read, stored **as the raw local value** with no zone conversion, so a time-zone setting never moves it. The first page of each cycle starts at the cursor minus **10 minutes of overlap**. The overlap catches a row committed late with an earlier `DataAlteracao` and small clock corrections. On the first run, or after a lost local database, the cursor starts at the setup date (Q-1). The core drops marks it has already handled, by `(external_id, kind, at)`, so the overlap costs nothing more than the query. The query is cheap: about 8,000 rows over the database's lifetime.
2. **`Operacao` is mapped by exact value in Rust (closed 2026-10-29, fact 11).** The column is `nvarchar` with the collation `Latin1_General_CI_AS`. Only two values exist, both precomposed, with no trailing spaces:

   | Value | UTF-16LE bytes | `LEN` / `DATALENGTH` | Kind |
   |---|---|---|---|
   | `ATUALIZAÇÃO` | `0x41005400550041004C0049005A004100C700C3004F00` (`Ç` U+00C7, `Ã` U+00C3) | 11 / 22 | `Updated` |
   | `EXCLUSÃO` | `0x4500580043004C0055005300C3004F00` (`Ã` U+00C3) | 8 / 16 | `Deleted` |

   The adapter compares the decoded `String` by exact equality with constants written as `"ATUALIZA\u{C7}\u{C3}O"` and `"EXCLUS\u{C3}O"`. It does not trim, does not normalize and does not ignore case. Any other value maps to `Other(value)`: it is handled as `Updated` (the ticket is re-read, which is harmless), counted, and shown in "Copiar diagnóstico" with the raw value (not personal data). It never raises an alert. The query still does **not** filter on `Operacao`. A `WHERE Operacao = @op` with an `nvarchar` parameter `N'EXCLUSÃO'` would compare correctly under this collation, but the feed needs both values (edits use `ATUALIZAÇÃO`), and a filter would hide a value a future program version adds. The fixture loads both values from these exact bytes (`CONVERT(nvarchar(20), 0x...)`), plus one unknown value. A test checks that the constants' UTF-16LE encoding equals the bytes in this table.
3. **Deletes.** For a `Deleted` mark on a ticket the app has a record of (sent and not closed, AC-55), the core calls `read_one(id)`:
   - **absent** → confirmed **in this cycle**. The log row and the absence are two independent signals, and they replace AC-48's second absence check. The notice to the system is a presence report (`PUT /scales/{scale_id}/tickets/{external_id}/presence`, ADR 0008) that goes through the queue (AC-49). A ticket that comes back is reported `present: true` ahead of its new version. This is **send priority, not a barrier** (amended 2026-10-29): a report that is stuck (no route yet, 429, `clock_skew`) never holds the import, so the new version may reach the system first. The system accepts that: `POST /tickets` does not look at the episode, the ticket is updated as "Corrigido pela balança", and the alert stays open until the report arrives (ADR 0008). `detected_at` is the moment the app confirmed the delete; the scale's `DataAlteracao`, converted with Decision 8, goes along as `removed_at_scale_at`.
   - **present** → not confirmed (the log row may have been written before the delete committed, or the delete was undone). The id stays "suspeito" and is checked again each cycle, for **10 minutes** from the mark's `DataAlteracao` (the same span as the log overlap; amended 2026-10-29). Absent inside the 10 minutes → confirmed as above. Still present after them → the suspicion ends with no report: presence wins (AC-54). A later `EXCLUSÃO` row opens a new suspicion. This also covers a ticket older than the window (SA-19), which only the log can confirm.
   - **Which tickets count as sent** (amended 2026-10-29, supersedes Q-8 for them): a ticket the system has **accepted at least once** (any 2xx answer to a version). For it, a delete always follows this item, even when the ticket went back to a single weighing (the open set) before it disappeared: it is never just marked `cancelled`. A ticket never accepted keeps the old rule: it is taken out of the queue and marked `cancelled`, with no report (AC-57).
   - a ticket in the queue whose first send has not been accepted → taken out of the queue (AC-57); a ticket never sent → ignored (AC-57).
   - **Absence without a log row** (the log purged, a clock step, a vendor change) keeps AC-48 as written: absent in two consecutive window rescans.
   - **Older than the window (SA-19, user 2026-10-29: yes).** The log is read by `DataAlteracao`, not by the ticket's date, so a deleted ticket older than the 30-day window is seen too, and it is alerted like any other: the app keeps a record of every sent ticket (the fingerprint and the answer stay in `tickets`, Decision 5; only `outbox` bodies are deleted). The absence path stays limited to the window, because it relies on the rescan.
4. **Edits.** An `Updated` (or `Other`) mark on a sent or open ticket → `read_one`, then the fingerprint, then a new version if it differs (Decision 4). An edit then reaches the system in about 30 s instead of up to 5 minutes. **The fingerprint stays the decision, and the 30-day rescan stays at every 5 minutes for the pilot.** Reason: a child-table edit may not be logged. During the pilot, a diagnostics counter "edição sem registro no log" counts the rescan diffs that no `Updated` mark announced in the previous 10 minutes. If the counter is zero over the pilot, the Architect may lower the rescan to once an hour (Decision 15's budget improves). If it is not zero, the rescan stays. Either way, the change is a recorded revision of this decision.
5. **Clock and failures.** `DataAlteracao` is the scale PC's local `datetime` (precision about 3 ms). If the clock is set back by more than the overlap, log rows can be skipped. The rescan (edits) and the absence path (deletes) still catch them, only later. A failed or timed-out log query skips that part of the cycle. It is never read as "no changes", and it never confirms a delete.
6. **The presence report (ADR 0008, amended after the QA [Security] review).**
   - **Path:** the app percent-encodes every segment of `PUT /scales/{scale_id}/tickets/{external_id}/presence` (`/`, `%`, `.` and spaces included). It never builds the path by concatenating raw text.
   - **`observed_at`** is the moment the app confirmed, by the PC's clock, always with its offset. It is never the year 0001 or 9999 (a failed clock read sends nothing and retries the next cycle).
   - **`removed_at_scale_at`** is sent only when it is valid: with its offset, not the year 0001 or 9999, not later than `observed_at` plus 5 minutes, and not earlier than the ticket's first accepted send (the app's own record). Otherwise the field is left out and the report goes without it. The server checks the same bounds (L-1).
   - **Clock difference (L-2):** the app compares the PC's clock with the `Date` header of the API's answers (the D3 clock check). When the difference is more than 5 minutes, either way, the status screen shows "O relógio deste computador está {n} minutos {adiantado|atrasado} em relação ao sistema. Acerte a data e a hora do Windows." App rule (N-3): the server clamps a clock up to 5 minutes fast; beyond that it answers 422 `clock_skew`. The app then keeps the report pending (not `failed`), shows the warning, and retries after 1 hour with a new `observed_at` read from the clock at that time, so the report passes as soon as the clock is fixed. A slow clock (more than 5 minutes behind the ticket's arrival in the system) can put `observed_at` below the floor (422 `invalid`), and the warning tells why.
   - **Answers:** 429 (`too_many_requests`, `scale_removal_limit`) keeps the report pending and retries it after `Retry-After`, or after 1 hour; the same body each time (ADR 0008, Limits).

**Contract delta (core ↔ adapter), v2, additive.** The `ScaleSource` trait gains one method with a default. A brand without a change log keeps compiling and gets the absence-only behavior.
```rust
pub enum ChangeKind { Updated, Deleted, Other(String) }
pub struct ChangeMark { pub external_id: String, pub kind: ChangeKind, pub at: DateTime<FixedOffset> }
pub struct ChangePage { pub marks: Vec<ChangeMark>, pub next: SourceCursor, pub more: bool }

/// `Ok(None)`: this brand has no change log. The cursor is opaque and owned by the adapter.
/// `None` as the cursor: start at `since`.
async fn read_changes(&self, cursor: Option<&SourceCursor>, since: DateTime<Utc>, limit: u32)
    -> Result<Option<ChangePage>, SourceError> { Ok(None) }
```
The core stores the change cursor next to the ticket cursor (Decision 5's `settings`), and it saves the cursor only after it has handled the page. Presence is checked with the existing `read_one`, so no new presence method is needed.

**Read-only grant (Decision 7), one line more.** Only the three columns the feed uses:
```sql
GRANT SELECT ON OBJECT::dbo.TicketsLog (Id, Operacao, DataAlteracao) TO [$(READER_LOGIN)];
```
No other `TicketsLog` column is granted: not `Observacoes`, not the snapshot's names, plates, weights, `Codigo`, `ProdutosId`/`Descontos`/`DescontosGrao`, `HashtagTicket`, `BalancaBrutoId`/`BalancaTaraId`, `SINCRONIZADO`, or `PesoManualBruto`/`PesoManualTara`. The adapter's queries name their columns (never `*`), so the column grant is enough. `tests/grants.rs` gains this line and a test that `SELECT Observacoes FROM dbo.TicketsLog` is refused. The rule is enforced in two places (QA [Security]): every `TicketsLog` query in `queries.rs` names its three columns and never uses `*`, and a test fails if any adapter query contains `SELECT *`. `tests/grants.rs` proves, against SQL Server in Docker with the grant script applied, that the reader login can run the feed query and is refused (permission error 230) on `SELECT Observacoes FROM dbo.TicketsLog` and on `SELECT * FROM dbo.TicketsLog`.

**Work items.** S3-a, Desktop Application Engineer A (`crates/core`): the trait method, the mark handling and dedupe, the "suspeito" state, the change cursor, the counter, the queue removal of AC-57; it starts now with a fake source. S3-b, Desktop Application Engineer B (`crates/source-bj`): the query, the exact mapping, the grant line, `TicketsLog` in `tests/fixtures/bj/schema.sql`, and fixtures for an update, a delete with the row absent, a delete row with the ticket still present, an unknown `Operacao`, trailing spaces, and a page boundary inside one `DataAlteracao`. S3-b starts after S3-a's trait is committed; the mapping is closed, and only the keyset's cost note waits for the table's indexes (fact 11). The presence report and its answers follow ADR 0008; until the backend has the route, S3-a works against a fake API. Review: QA [Security] on the grant line, as in D6.

**Consequences.** Deletes are confirmed in one cycle (about 10 s) instead of two rescans (up to 10 min), with no false alert from a failed read. Edits arrive faster. The scale database sees one more indexed-or-small query every 10 s. The adapter now depends on the BJ program writing `TicketsLog`; if it stops, the app falls back to the slice 1–2 behavior, so nothing is lost. **Reversible:** remove the method's BJ implementation.

**Delta (2026-12-03), proposed; the app side of [ADR 0008, Delta 1](0008-ticket-removed-at-scale.md#delta-1-2026-12-03-automatic-reversal-review-queue-reconciliation-changed-tickets).** Work item S4, app 0.2.0, additive to this decision:
- **Daily reconciliation** with the system's list of the scale's `external_id`s (`GET /scales/{scale_id}/tickets/external-ids`) against `SELECT Id FROM dbo.Tickets`: an id the system has and the app does not know is adopted as accepted, so later `Deleted` marks on it are no longer dropped by `change_mark`'s `(_, None)` arm; an id missing at the scale is confirmed with `read_one` and reported as in item 3 (at once with an `EXCLUSÃO` row, else at the second check); an id the system shows as removed at the scale but present is reported `present: true`.
- **Bulk guard:** more than max(10, 5 %) absences in one reconciliation report nothing and show "Conferência suspensa" on the status screen.
- **Daily full rescan** from the setup date (fingerprint), in addition to the 30-day rescan every 5 minutes; the "discount-only edit" test of fact 11 is no longer needed.
- **409 `ticket_in_stock` with `Retry-After`:** the blocked item is retried after `Retry-After` (300 s) instead of 1 hour; no other answer changes.

**Delta (2026-12-29), user: the last 2 days every 30 s, and 30 days in the queue.** Amends item 4 above, Decision 4, and Decision 5:
- **A change the log does not record** shows up in about 30 s instead of 5 minutes: every 30 s the core also calls `read_window(since = now − 2 days)` and compares the fingerprints. The 30-day rescan stays at every 5 minutes, and the absence path stays only with it: a read of 2 days never takes a missing ticket as deleted.
- **Light on the scale's computer:** that read goes after a 10-second read that worked, is skipped after one that took more than 2 s, and never runs together with another read. The budgets of Decision 15 for the rescan and for each query hold for it too; they are measured on the scale's computer before the version is installed there.
- **Queue limit:** an item not sent leaves the queue after 30 days instead of 90, with a warning from 20, and stays listed until "Reenviar" sends it.
- **Clock (2026-12-30):** a wait more than 2 hours ahead of the computer's clock counts as over, for the tickets, the deletion notices, the pause of the queue and the list of tickets in progress. The longest real wait is 1 hour, so a longer one means that the clock was ahead when the wait was recorded, or was put back afterwards.

## Decision 17: transport data (driver, carrier, plates) and the transport-only resend

**Status:** proposed (Software Architect, 2026-12-03), after the user's defect report of 2026-12-03: scale tickets arrive in the system without the driver ("motorista"). The user's rules (2026-12-03, decided):
- a change of driver or plate does **not** touch the stock. It only updates the ticket: no reversal, no repost, no review, even with an NF-e or a contract linked;
- the deletion and change review rule ([ADR 0008, Delta 1, Revision 1](0008-ticket-removed-at-scale.md#revision-1-2026-12-03-the-users-approval-and-four-adjustments)) applies only to weight, producer, product and safra;
- after the fix, the app resends the tickets already imported, to fill in the driver.

**Where the driver is lost: in the app, which never reads it.** The system is ready to receive, store and show a driver. Evidence (the same in production `build/first-round` @ 58ac321b and on `main`):
- **Not read:** `desktop/scale-app/crates/source-bj/src/schema.rs:1-15` names no driver or carrier column of `dbo.Tickets`. `read_columns()` (`schema.rs:73-92`), which every ticket query uses (`queries.rs:7-13`), lists only Id, Codigo, TicketType, the weights, the three plates, ProdutorId, ClienteFornecedorId and the two times. The read-only grant gives the same columns and nothing more (`sql/readonly-grants.sql:7`). The surveyed schema (`tests/fixtures/bj/schema.sql:17-33`) has no driver column, and the spec left the scale's other tables out of scope ("drivers, vehicles, contracts", `docs/product/features/scale-app.md:206`).
- **Not sent:** `mapping.rs:385-395` builds only the `Producer` and `Customer` participants; `PartnerType::Driver` exists in the core (`crates/core/src/ticket.rs:33`) and is never used by the BJ adapter.
- **The server accepts it:** the import refuses only the broker, employee and supplier participant types (`backend/crates/weighing/src/enterprise/value_objects/ticket_import.rs:187-195`). A driver is stored in `weighing.ticket_participants` (name and alias) and `weighing.participant_aliases`. The frontend labels it "Motorista" (`frontend/src/features/weighing/lib/ticket-fields.ts:14`).
- **The server never moves the stock for it:** `moves_stock` is true only for `Producer` and `Customer` (`entities/ticket.rs:54-56`). The plates are changed with `stock = false` (`ticket.rs:947-958`). `ticket_in_stock` is answered only when a moving field changed (`ticket.rs:1008-1009`). `resend` goes through the same `amend` (`ticket.rs:875-885`).

| Data | BJ column | App reads | App sends | System stores | System shows / exposes |
|---|---|---|---|---|---|
| Driver name | unknown: not surveyed (the user sends the column list) | **no** | **no** | yes, as a `driver` participant (name + scale code in an alias) | ticket screen "Motorista", `GET /tickets`, export `balanca/participantes_dos_tickets.csv`, assistant `weighing_ticket_get` / `weighing_ticket_list` |
| Driver document (CPF) | unknown | no | no field in the API (a participant has a code and a name) | only if it were used as the participant's code | as the alias code |
| Carrier (transportadora) | unknown | **no** | **no** | yes, as a `carrier` participant; `find_tickets` gives `finance` and `fiscal` its partner as `carrier_id` (freights) | "Transportadora" |
| Tractor plate | `PlacaCavalo` | yes (`schema.rs:9`) | yes (`mapping.rs`, `tractor_plate`) | `weighing.tickets.tractor_plate` | yes |
| Trailer plates | `PlacaCarreta`, `PlacaCarreta2` | yes (`schema.rs:10-11`) | yes | `weighing.tickets.trailer_plates` | yes |
| Wagon plate | `PlacaVagao` (free text, SA-3) | no (provisional decision, Maestro) | no | — | — |
| Vehicle, freight value or terms | not known at the scale | no | no field in the import | freights are typed in `finance` | — |

**To confirm with the user's column list of `dbo.Tickets` and the count of tickets with a driver:**
- the driver column's name and type: an id into `dbo.Pessoas` (like `ProdutorId`), or free text;
- whether a CPF or document column exists next to it;
- whether a carrier column exists, and its type;
- whether `PlacaVagao` is used.

The count shows whether the operator fills the driver at all. If it is zero or close to it, the gap is at the scale (the operator does not type it), and the app cannot fill it.

**Decision (app 0.2.x; the server needs no change to apply it, one additive change below):**
1. **Read.** `schema.rs` gains the driver column (and the carrier column, if it exists) as constants in `read_columns()`. The grant gains exactly those columns (`GRANT SELECT ON OBJECT::dbo.Tickets (..., <driver column>)`), and `tests/grants.rs` checks the line. A CPF column is **not** read (minimization; Q-T3).
2. **Map.**
   - If the column is an id into `Pessoas`: a `Driver` participant with `external_id` = the id and `name` = `Pessoas.Nome`, resolved by the existing `Pessoas` query (already granted). Carrier the same way.
   - If it is free text: the import drops a participant that has a name but no code (`docs/scales-and-import.md`, Import). So the app sends `external_id` = `txt:` + the name trimmed and uppercased (at most 200 characters). The same spelling then reuses one alias. This needs no server change (Q-T2).
3. **Resend of past tickets.** The participants are part of the content fingerprint (Decision 4).
   - A ticket with a driver gets a new fingerprint. The 30-day rescan and the daily full rescan from the setup date (ADR 0008, Delta 1, §1.3) enqueue version n+1 with a new `event_id`, oldest first, one request at a time.
   - A ticket without a driver keeps its fingerprint and is not resent.
   - Retries reuse the `event_id`, so the server applies each version once.
   - Tickets closed in the app (removed in the system, `ticket_conflict`) are not resent.
   - The catch-up sends carry `X-Scale-Catch-Up` (ADR 0009), so an awaiting-links alert, which a transport-only change never raises, would be grouped anyway.
   - On the server, `resend` applies the transport-only diff to a ticket in the stock, because no field moves the stock (`ticket.rs:874-1009`): no `ticket_in_stock`, no `TicketStockRequested`, no reversal, no repost. The stock status is unchanged, and no change episode or link check runs (ADR 0008, Revision 1, R2: "any other field").
4. **Server, additive: transport fields are never held behind stock fields.** When a scale version changes both a transport field and a stock field on a ticket in the stock, the import applies the transport fields (driver, carrier, plates) in the same transaction as the 409 `ticket_in_stock` answer, or as the change episode of ADR 0008 Delta 1 §4. The stock fields wait for their episode. Applying them is idempotent: a retry of the same `event_id` finds them equal and writes nothing. When the full version is later applied, those fields are already equal.
5. **History.**
   - Today every applied resend records a `TicketCorrection` "Corrigido pela balança" and the "Corrigido" mark. The backfill would put that mark on every past ticket with a driver.
   - Proposal (additive; Q-T1): a resend whose changes are only transport fields that were empty and are now filled records the reason "Completado pela balança". It does not set the "Corrigido" mark on the list.
   - The audit stays `weighing.ticket.update`, by the integration key, with before and after.

**Personal data (LGPD; for QA [Security]).** The driver's name is personal data. A CPF used as a code would be too. Once fixed, the name is stored in:
- `weighing.ticket_participants.name`;
- `weighing.participant_aliases.name`, `normalized_name`, and `external_id` (the scale's person id, or `txt:` + the name);
- the audit before and after (already in `personal_fields`: participants' names and alias `external_id`, `backend/crates/weighing/docs/integration.md:54`);
- the app's `outbox` bodies, until each is `done` (Decision 5).

It is exposed to:
- `ticket:read` users (screen and `GET /tickets`);
- the company export (`participantes_dos_tickets.csv`);
- the assistant through `weighing_ticket_get` and `weighing_ticket_list`;
- `finance` and `fiscal`, which see only the carrier as a partner id.

A driver alias is usually never linked to a partner. So a partner purge does not anonymize it: that is the module's open "Pending" item on subjects linked later, which this change makes more frequent. QA [Security] reviews the new grant column, the backfill volume of personal data through the queue, and the unlinked-alias retention.

**Work items.** S5, desktop: schema constant, grant, mapping, fixture column, tests, after the user's column list. R5, backend: §4 (applying transport fields on a refused version) and §5 (the "Completado pela balança" reason), together with R1' of ADR 0008. Schema: none required. §5 may use the existing `ticket_corrections.reason`; nothing is dropped or narrowed.

**Questions for the user.**
- **Q-T1.** Past tickets filled with the driver by the resend: (a) history "Completado pela balança", without the "Corrigido" mark (**recommended**: nothing was corrected). (b) "Corrigido pela balança" like any resend.
- **Q-T2.** If the scale keeps the driver as free text: (a) the app uses the text as the driver's code, so the same spelling is one entry in "Vincular" (**recommended**: no system change). (b) The system stores a driver name without a code (a system change).
- **Q-T3.** If the scale has the driver's CPF: (a) do not read it; the name is enough to identify the ticket (**recommended**: less personal data). (b) Read it and send it as the driver's code.
- **Q-T4. Discounts are not in your list** (weight, producer, product, safra), but they change the final weight that goes to the stock. (a) Treat them as weight: redone automatically when nothing is linked, otherwise review (**recommended**; same as ADR 0008 Q-S10). (b) Always review. (c) Like the driver, never touching the stock: not possible without making the stock differ from the ticket.
- **Q-T5. Other fields that move the stock and are not in your list:** the buyer on an outbound ticket, entrada/saída, "avulsa". (a) Always review, like the producer (**recommended**; ADR 0008 Q-S9). (b) Like the weight.

**Decision 17, Revision 1 (2026-12-03): the facts from the scale.**
- **Driver and carrier columns** (user, 2026-12-03). The foreign keys of `dbo.Tickets` are:
  - `ClienteFornecedorId`, `TransportadoraId`, `MotoristaId` and `ProdutorId` → `dbo.Pessoas`;
  - `UsuarioCadastroId` and `UsuarioEncerramentoId` → `dbo.Users`;
  - `CardId` → `dbo.Cards`.

  `MotoristaId` is filled on 1,117 of 1,126 tickets and `TransportadoraId` on 270. So:
  - the **driver** is `Tickets.MotoristaId`, resolved through `Pessoas (Id, Nome)` exactly like the producer: a `Driver` participant with `external_id` = the id and `name` = `Pessoas.Nome`;
  - the **carrier** is `Tickets.TransportadoraId` through `Pessoas` the same way, a `Carrier` participant;
  - the grant line gains only `MotoristaId, TransportadoraId` on `dbo.Tickets`. No other table is granted: `Pessoas (Id, Nome)` is already granted;
  - the fixture `tests/fixtures/bj/schema.sql` gains both columns (`bigint NULL`, FK to `Pessoas`).

  The surveyed schema of 2026-10-29 lacked them because only the columns the n8n read were listed.
- **Free-text item 2 is moot:** both columns are ids, so no `txt:` code is needed and **Q-T2 does not apply**. **Q-T3** (CPF) is very likely moot too: `Pessoas` holds the name, and a document would live in `PessoasFisicas` / `PessoasJuridicas`, which the app does not read and is not granted. Q-T3 stays only as a confirmation.
- **The user's rule, now explicit:** a change of driver, **carrier** or plate only updates the ticket. No reversal, repost or review, even with an NF-e or contract linked. The server already behaves this way: `moves_stock` is false for `Carrier` and `Driver` (`entities/ticket.rs:54-56`). Review applies only to weight, producer, product and safra. A freight already registered in `finance` keeps the carrier it was registered with: changing the ticket's carrier does not change an existing freight or an issued NF-e.
- **Backfill size:** about 1,117 resends (tickets with a driver), 270 of them with a carrier too. That is 1,117 driver names through the app's queue, kept only until each send is `done` (QA [Security]).
- **The other tables** (`TicketPessoa`, `Veiculos`, `Placas`, `PlacaTicket`, `PessoasFisicas`, `PessoasJuridicas`). The app and the 2026-10-29 survey know only `Tickets`, `ProdutoTicket`, `Pessoas`, `Produtos`, `DescontoGraoTickets` and `TicketsLog`. With the driver and carrier as ids into `Pessoas`, and the plates as columns of `Tickets` (`PlacaCavalo`, `PlacaCarreta`, `PlacaCarreta2`, `PlacaVagao`), the path needs none of these tables:
  - `PessoasFisicas` and `PessoasJuridicas` are most likely the person's documents (CPF, CNPJ). They are **excluded** by minimization, whatever they hold.
  - `TicketPessoa`, `PlacaTicket`, `Placas` and `Veiculos` might hold more people or plates per ticket, or a vehicle register. They matter only if tickets keep there something `Tickets` lacks. The four read-only queries below settle it, with no row data. The app reads none of these tables until their columns are known and a gap is shown.

**Queries for the user** (SSMS, on the scale's database; structure and counts only, no personal data):
```sql
-- 1. Columns of the tables in question
SELECT TABLE_NAME, COLUMN_NAME, DATA_TYPE, CHARACTER_MAXIMUM_LENGTH, IS_NULLABLE
FROM INFORMATION_SCHEMA.COLUMNS
WHERE TABLE_SCHEMA = 'dbo'
  AND TABLE_NAME IN ('TicketPessoa', 'Veiculos', 'Placas', 'PlacaTicket', 'PessoasFisicas', 'PessoasJuridicas', 'Pessoas')
ORDER BY TABLE_NAME, ORDINAL_POSITION;

-- 2. Their foreign keys (what points to what)
SELECT OBJECT_NAME(fk.parent_object_id) AS tabela, c1.name AS coluna,
       OBJECT_NAME(fk.referenced_object_id) AS referencia, c2.name AS coluna_referencia
FROM sys.foreign_keys fk
JOIN sys.foreign_key_columns fkc ON fkc.constraint_object_id = fk.object_id
JOIN sys.columns c1 ON c1.object_id = fkc.parent_object_id AND c1.column_id = fkc.parent_column_id
JOIN sys.columns c2 ON c2.object_id = fkc.referenced_object_id AND c2.column_id = fkc.referenced_column_id
WHERE OBJECT_NAME(fk.parent_object_id) IN ('TicketPessoa', 'Veiculos', 'Placas', 'PlacaTicket', 'PessoasFisicas', 'PessoasJuridicas')
ORDER BY tabela, coluna;

-- 3. How many rows each has
SELECT t.name AS tabela, SUM(p.rows) AS linhas
FROM sys.tables t
JOIN sys.partitions p ON p.object_id = t.object_id AND p.index_id IN (0, 1)
WHERE t.name IN ('TicketPessoa', 'Veiculos', 'Placas', 'PlacaTicket', 'PessoasFisicas', 'PessoasJuridicas')
GROUP BY t.name ORDER BY t.name;

-- 4. Whether Tickets' own plate columns are filled
SELECT COUNT(*) AS tickets,
       SUM(CASE WHEN NULLIF(LTRIM(RTRIM(PlacaCavalo)), '') IS NULL THEN 1 ELSE 0 END) AS sem_placa_cavalo,
       SUM(CASE WHEN NULLIF(LTRIM(RTRIM(PlacaCarreta)), '') IS NOT NULL THEN 1 ELSE 0 END) AS com_placa_carreta,
       SUM(CASE WHEN NULLIF(LTRIM(RTRIM(PlacaVagao)), '') IS NOT NULL THEN 1 ELSE 0 END) AS com_placa_vagao
FROM dbo.Tickets;
```
If `PlacaTicket` or `TicketPessoa` has rows and query 4 shows tickets without `PlacaCavalo`, the Architect adds the minimal read (named columns only) in a further revision. Otherwise they stay out.

**Decision 17, Revision 2 (2026-12-31): as built in the app (backlog #180).**
- **The two columns are not in `read_columns()`** (item 1). They have their own list, and one probe per start says whether they can be read. A login from before them would have every read refused, and the update reaches the scale before the visit that gives the permission.
- **One pass, not the daily full rescan** (item 3): the first read that can take both sets the read position back to the start date, once (`desktop/scale-app/docs/queue.md`). A ticket the system never accepted passes ahead of the ones sent again.
- **A ticket removed in the system** answers 409 `ticket_conflict` to a send nobody asked for: the app closes it without an error.
- **No `X-Scale-Catch-Up`:** the server recognizes the version whose only news is the driver and the carrier.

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
11. **`TicketsLog` (Decision 16), schema only:** its columns, keys and indexes (SSMS "Gerar scripts"). Optional: whether an edit made only to a discount writes a log row (edit one discount on a test ticket, then `SELECT TOP 3 Id, Operacao, DataAlteracao FROM dbo.TicketsLog ORDER BY DataAlteracao DESC;`).
   - **Answered (user, 2026-12-03):** SQL Server 2022 Express 16.0.1000.6 RTM; `TicketsLog` has 8,640 `ATUALIZAÇÃO` rows (1,204 ids) and 78 `EXCLUSÃO` rows (78 ids, 2025-08-11 to 2026-12-03), and every ticket ever created has log rows: the log is not purged. `Id` identity jumps of 9,999 after restarts (ADR 0008, Delta 1, Revision 2).
   - **2026-12-03:** the discount-only edit test is no longer needed (daily full rescan, Decision 16 Delta); the table script stays optional, for the query's cost only. The collection list for the past-data comparison is in ADR 0008, Delta 1, §11.
   - **Answered (user, 2026-10-29, guide item 8), collation and bytes:** `Operacao` is `nvarchar`, `Latin1_General_CI_AS`, two values with no trailing spaces (bytes in Decision 16, item 2). The script with keys and indexes and the discount-only edit test are still pending with the user.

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
| Q-5 | Roles | `ProdutorId` = producer, always the owner; `ClienteFornecedorId` = customer in both directions: the buyer on outbound, informative on inbound (answers SA-4; decided 2026-10-29) | user |
| Q-6 | Pesagem avulsa | `third_party` `false` until BJ's flag is known | Maestro, provisional |
| Q-7 | Product 2 | stays skipped; named on the status screen | Maestro, provisional |
| Q-8 | Deleted or cancelled at the scale | **superseded 2026-10-29 by Decision 16 and ADR 0008** for tickets the system accepted at least once (presence report and alert; nothing removed in the system). Still valid for tickets never accepted: not sent, shown on the status screen | Maestro, provisional; superseded in part by the user's slice 3 decision |
| Q-9 | Edit window | 30 days automatically; older through "Reenviar" | Maestro, provisional |
| Q-10 | Cutover | the n8n stopped the day the app is set up; no parallel run | user |
| Q-11 | Discount with more than 3 decimals | the scale's stored kg if any; else round half up to 3 places and log | Maestro, provisional |
| Q-12 | No SQL admin access | the n8n's credentials for the pilot; a read-only login within the first month | Maestro, provisional |
| Q-13 | Authenticode | before a second customer | Maestro, provisional |

Technology (Decision 1 A, Tauri 2 with a Rust core) and process model (Decision 2 A, tray app in the operator's session): user.
