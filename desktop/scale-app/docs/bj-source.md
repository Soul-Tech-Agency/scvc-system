# BJ source adapter (`crates/source-bj`)

Reads the Balanças Jundiaí scale program's (`gerenciadorpesagem.exe`) SQL Server database and yields brand-free `ScaleTicket`s through the core's `ScaleSource` trait ([ADR 0006](../../../docs/adr/0006-scale-desktop-app.md) Decision 3). It only reads. Spec: [scale-app](../../../docs/product/features/scale-app.md) ("Mapping", "Skip rules", AC-8 to AC-22).

**Status:** mapping, read-only login script and fixtures are written from the intake (the n8n flow). **Nothing here is confirmed by the scale computer yet** (ADR "Facts needed"). Every assumption is marked **ASSUMED** and tied to a spec question (SA-n); the real schema is a change to one file, see below.

## Where the schema lives

All table and column names are constants in one module, `crates/source-bj/src/schema.rs`; the SQL text is built from them once, in `crates/source-bj/src/queries.rs`. No other file names a column. When the real schema arrives, edit `schema.rs` and `tests/fixtures/bj/schema.sql`; the mapping code changes only if a rule changes (a unit, a time type, a new flag).

## Mapping

| `ScaleTicket` field | Source | Status |
|---|---|---|
| `external_id` | `Tickets.Id` as text | from the n8n |
| `scale_code` | `Tickets.Codigo`; empty → waits | from the n8n |
| `direction` | `Tickets.TicketType`: 0 inbound, 1 outbound; other → error "tipo de ticket desconhecido ({valor})" (AC-16) | from the n8n |
| `gross_weight_kg`, `tare_weight_kg` | `Tickets.PesoBruto`, `Tickets.PesoTara`, whole kg | **ASSUMED** unit and integer type (SA-1) |
| (check) | `Tickets.PesoLiquido` > 0 and `= PesoBruto − PesoTara`, else error (AC-14) | from the n8n / spec |
| `first_weighing_at`, `second_weighing_at` | inbound: `DataPesoBruto` then `DataPesoTara`; outbound: `DataPesoTara` then `DataPesoBruto`; `datetime` read as local time of the setup's IANA zone (Decision 8), second never before first | **ASSUMED** column names and type (SA-2) |
| `tractor_plate` | `Tickets.PlacaCavalo`, empty → none | from the n8n |
| `trailer_plates` | none sent | SA-3 open |
| `product` | `ProdutoTicket.ProdutosId` where `TicketsId = Tickets.Id` (first row by `Id`); name from `Produtos.Nome` | id from the n8n; name table **ASSUMED** (SA-3) |
| `participants` producer | `Pessoas` where `Id = Tickets.ProdutorId`, `external_id = Id`, `name = Nome`; no id → none; id without row or empty `Nome` → code only (AC-20) | from the n8n |
| `participants` customer | same with `Tickets.ClienteFornecedorId` | role for inbound is SA-4 (Q-5 provisional) |
| `discounts` | inbound only: `DescontoGraoTickets` where `TicketId = Tickets.Id`; ids 1 "Umidade", 2 "Impureza"; highest `Porcentagem` per id → `discount_percentage`; `weight_kg` = `Porcentagem` / 100 × `PesoLiquido` in exact decimal, rounded half up to 3 places when longer and the rounding reported (Q-11); other ids not sent and reported (AC-17); total above net → error (AC-18) | from the n8n; no stored kg column assumed (SA-7a), no `measured_value` (SA-7c) |
| `third_party` | `false` | SA-5 / Q-6 open |

## Read results

| Case | `SourceRead` |
|---|---|
| `PesoTara`, `PesoBruto` or `PesoLiquido` ≤ 0, or empty `Codigo` | `Open` (watched, re-read each cycle) |
| product id in `skip_product_ids` (default `[2]`) | `Skipped` (reason shown on the status screen) |
| no product row | `Finished` without product (SA-3, until answered) |
| unknown `TicketType`, net mismatch, discounts above net | not sent; reported as an error with the spec's pt-BR text |
| otherwise | `Finished(ScaleTicket)` |

## Reading rules

- Fixed parameterized `SELECT`s only; each batch runs `SET LOCK_TIMEOUT 2000` at `READ COMMITTED` (no `NOLOCK`); error 1222 (lock timeout) skips the cycle and sends nothing (Decision 7).
- `read_since`: `Tickets.Id > cursor` in `Id` order (at most `limit`) plus the ids of the open set; the cursor is the highest `Id` read, as text.
- `read_window`: tickets whose second weighing time is on or after `since`, in `(second weighing time, Id)` order, paged with `after`; used for edit detection and for the setup's chosen start date (Q-1 as decided: every ticket since a date, oldest first).
- `read_one`: a ticket by `Id`, for "Reenviar".
- Child rows are loaded with the batch (`IN` lists of the batch's ids), not one query per ticket.

## Read-only login

`crates/source-bj/sql/create-readonly-login.sql`: creates `scvc_leitura` (or a Windows login) with `SELECT` on `Tickets`, `ProdutoTicket`, `Pessoas`, `DescontoGraoTickets` and `Produtos` only. Run once by whoever holds the SQL admin password; the password is a `sqlcmd` variable, never in the file. Without admin access the pilot uses the n8n's credentials (Q-12).

## Fixtures and tests

`tests/fixtures/bj/` has the assumed schema (`schema.sql`), anonymized rows (`seed.sql`), and a Docker Compose SQL Server with `load.sh` for a machine that has Docker. Cases: finished inbound with several discount rows (highest wins), finished outbound (tare first), open ticket, product 2, no `Codigo`, no product row and no people, net mismatch, empty person name, unknown type, customer without a `Pessoas` row, discount needing rounding, other discount id.

- `tests/mapping.rs`: pure mapping tests (`map_ticket` on plain rows); run everywhere, no database.
- `tests/mssql.rs`: one test against a real SQL Server, for GitHub Actions. It runs only when `SCALE_TEST_MSSQL_HOST`, `_PORT`, `_USER` and `_PASSWORD` are set (an admin login, e.g. `sa`); otherwise it prints a skip line and passes. It drops and recreates database `bj`, loads `schema.sql` and `seed.sql`, runs `create-readonly-login.sql` (with the `sqlcmd` variables substituted), then reads as `scvc_leitura`: window order and paging, `read_since` with the open set, `start_cursor`, `read_one`, wrong password (`Config`), a write refused to the reader, a child-table edit changing the output, and a lock held by another session (`LockTimeout` in about 2 s). It must not share a SQL Server with a database named `bj` that matters.

## Behaviors to know

- Connection: a new connection per call, TCP (host and port, or a named instance through SQL Browser), encryption login-only unless the server requires it, `trust_server_certificate` off by default; each connection sets `LOCK_TIMEOUT 2000` and `READ COMMITTED`.
- `read_window` ties on the same second weighing are ordered by the numeric `Tickets.Id`, not the text of `external_id` (they differ only for ids of different lengths, e.g. 9 and 10); the `after` token is `"<second weighing, ms>|<Id>"`.
- `start_cursor` is the lowest `Id` that is unfinished or finished on/after the start date, minus 1 (or the highest `Id` when none). Old unfinished tickets that never complete (test weighings) pull it back; the core drops what is before the start date, so this costs reads, not wrong sends. Revisit with the real data volume.
- A ticket with a product row of an excluded id is skipped before the type, net and time checks; with several product rows, the lowest `ProdutoTicket.Id` row decides.
- A discount whose kg is zero is not sent. `discount_percentage` and `weight_kg` are normalized (no trailing zeros) so the column's scale does not change the fingerprint.

## Open (needs the scale computer)

SA-1 weight unit; SA-2 time columns, type and zone; SA-3 product name table, trailer plates, no-product-row rule; SA-4 customer role on inbound; SA-5 avulsa flag; SA-7 stored discount kg / `measured_value` / "largest" rule / other discount ids; cancelled or deleted flag (Q-8); a change column (would only narrow the window).
