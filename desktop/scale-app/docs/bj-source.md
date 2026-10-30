# BJ source adapter (`crates/source-bj`)

Reads the Balanças Jundiaí scale program's (`gerenciadorpesagem.exe`) SQL Server database and yields brand-free `ScaleTicket`s through the core's `ScaleSource` trait ([ADR 0006](../../../docs/adr/0006-scale-desktop-app.md) Decision 3). It only reads. Spec: [scale-app](../../../docs/product/features/scale-app.md) ("Mapping", "Skip rules", AC-8 to AC-22).

**Status:** mapping, read-only login script and fixtures are written from the intake (the n8n flow). Read tests run by the user on 2026-10-29 (`inbox/balanca/guia-banco-bj-2026-10-29.md`, "Resultados dos testes") confirmed SA-1, SA-2, SA-5 and the weighing order (marked **CONFIRMED** below). Everything else is still **ASSUMED** and tied to a spec question (SA-n); the real schema is a change to one file, see below.

## Where the schema lives

All table and column names are constants in one module, `crates/source-bj/src/schema.rs`; the SQL text is built from them once, in `crates/source-bj/src/queries.rs`. No other file names a column. When the real schema arrives, edit `schema.rs` and `tests/fixtures/bj/schema.sql`; the mapping code changes only if a rule changes (a unit, a time type, a new flag).

## Mapping

| `ScaleTicket` field | Source | Status |
|---|---|---|
| `external_id` | `Tickets.Id` as text | from the n8n |
| `scale_code` | `Tickets.Codigo`; empty → waits | from the n8n |
| `direction` | `Tickets.TicketType`: 0 inbound, 1 outbound; **3 and 4 → `Skipped` (`UnsupportedTicketType`, never sent, counted), tested first of all (AC-16a): before `Codigo`, the weights and the other columns, and the row decode reads only `TicketType` and `Codigo` for them, so a fractional weight or a missing code does not matter**; other → error "tipo de ticket desconhecido ({valor})" (AC-16) | from the n8n |
| `gross_weight_kg`, `tare_weight_kg` | `Tickets.PesoBruto`, `Tickets.PesoTara`, whole kg | unit **CONFIRMED** kg (SA-1, 2026-10-29: 3540 × 13% = 460,2 kg); the integer type of `PesoBruto`/`PesoTara` is not stated by the tests |
| (check) | `Tickets.PesoLiquido` > 0 and `= PesoBruto − PesoTara`, else error (AC-14). **`PesoFinalTotal` check (AC-18a), inbound only:** expected = `PesoLiquido` minus the discount kg **as computed (not rounded, not the kg sent)**; a difference **above the tolerance** holds the ticket as `SourceRead::Held` with `TicketProblem::FinalWeightMismatch` ("o peso final não bate com o da balança (sistema {x} kg, balança {y} kg)."); a **negative** value (even within the tolerance) as `FinalWeightNegative` ("peso final negativo na balança ({y} kg)."); `-0.0` is 0, not negative. A held ticket carries the mapped ticket, so "Reenviar" sends it as it is. A **NULL** value makes the ticket `Open` with `closing_since` = the tare time (watched; BJ may fill it at closing), in SQL and in Rust. **Outbound: never compared** (AC-18a), NULL or negative included. The tolerance is the setting `final_weight_tolerance_kg` (default 1 kg, `schema::FINAL_TOTAL_TOLERANCE_KG`; 0 to 100 kg, at most 3 decimal places: PROVISIONAL bounds). Relation confirmed 2026-10-29: `PesoFinalTotal = PesoLiquido × (1 − Σ Porcentagem / 100)`, with float noise (825,599999999999) | from the n8n / spec |
| `first_weighing_at`, `second_weighing_at` | inbound: `DataPesoBruto` then `DataPesoTara`; outbound: `DataPesoTara` then `DataPesoBruto`; `datetime` read as local time of the setup's IANA zone (Decision 8), second never before first | order **CONFIRMED** (SA-2, 2026-10-29): inbound gross before tare (653 of 655), outbound tare before gross (382 of 387); the few reversed tickets (1 + 1) are expected to fail "second never before first"; column names, type and zone as in the SA-2 line of "Open" |
| `tractor_plate` | `Tickets.PlacaCavalo`, empty → none | from the n8n |
| `trailer_plates` | `PlacaCarreta` then `PlacaCarreta2`, trimmed, blank dropped | from the survey (`PlacaVagao` not read) |
| `product` | `ProdutoTicket` rows (composite key, no `Id` column; ordered by ticket and product) of the ticket, distinct ids (AC-13a): all excluded → skipped; excluded + exactly one other → that product plus a `ProductIgnored` note; more than one other → invalid "tem mais de um produto"; none → no product. Name from `Produtos.Nome` | id from the n8n; name table **ASSUMED** (SA-3) |
| `participants` producer | `Pessoas` where `Id = Tickets.ProdutorId`, `external_id = Id`, `name = Nome`; no id → none; id without row or empty `Nome` → code only (AC-20) | from the n8n |
| `participants` customer | same with `Tickets.ClienteFornecedorId` | role for inbound is SA-4 (Q-5 provisional) |
| `discounts` | inbound only: `DescontoGraoTickets` where `TicketId = Tickets.Id`; ids 1 "Umidade", 2 "Impureza", 3 "Ardido", 4 "Quebrado", 5 "Avariado"; highest `Porcentagem` per id → `discount_percentage`; `weight_kg` = `Porcentagem` / 100 × `PesoLiquido` in exact decimal, rounded half up to 3 places when longer and the rounding reported (Q-11); other ids (not 1 to 5) not sent and reported (AC-17); total above net → error (AC-18) | from the n8n; no stored kg column assumed (SA-7a), no `measured_value` (SA-7c) |
| `third_party` | `false`; **CONFIRMED** (SA-5, 2026-10-29): there is no standalone weighing. Customer/Fornecedor = buyer of the corn (outbound); equal to the producer = producer stocking own grain (inbound) | SA-5 closed |

## Change feed (`read_changes`, ADR 0006 Decision 16)

Reads `dbo.TicketsLog` as a feed of `ChangeMark`s: `external_id` = `Id` (the ticket's id), `at` = `DataAlteracao` (a `datetime`, local time of the PC) converted with the setup's zone, `kind` from `Operacao`.

- **Query** (`queries::log_page`): `SELECT TOP (@limit+1) Id, Operacao, DataAlteracao FROM dbo.TicketsLog WHERE DataAlteracao > @t OR (DataAlteracao = @t AND Id > @id) ORDER BY DataAlteracao, Id`. Named columns, never `*`, no filter on `Operacao`, same session rules as every read (`READ COMMITTED`, lock timeout 2 s, `MAXDOP 1`). A failed query or an unreadable `DataAlteracao` fails the call; it is never "no changes".
- **Grant:** `GRANT SELECT ON dbo.TicketsLog (Id, Operacao, DataAlteracao)` and nothing else of that table. `tests/grants.rs` checks the line; `tests/mssql.rs` proves against SQL Server that `SELECT Observacoes`, `Codigo`, `SINCRONIZADO`, `SELECT *`, an insert and a delete on `TicketsLog` are refused with permission error 230 and that the three columns can be read.
- **`Operacao` mapping, exact:** `"ATUALIZA\u{C7}\u{C3}O"` → `Updated`, `"EXCLUS\u{C3}O"` → `Deleted`; everything else, trailing spaces, other case, decomposed accents, NULL included, → `Other(value)` (NULL → empty text, long values cut to 64 characters). No trim, no normalization, no case folding. A unit test checks that the constants' UTF-16LE bytes equal the guide's item 8.
- **Cursor** (opaque, owned here, raw local time, no zone): `r|<time>|<id>` when a call finished (the highest position read, never moving back), `c|<time>|<id>|<time>|<id>` while a call has more pages (where the next page starts, and the highest position before the call). The first page of a call starting from `r|…` begins **10 minutes before** its time (not before the setup date); the core drops the repeated marks. No cursor starts at the setup date (`since`); an unreadable cursor does too (more rows, never fewer).
- **Pages:** the page is cut so that it never ends inside a run of rows with the same `(DataAlteracao, Id)`; the run goes to the next call. When the whole page (limit + 1 rows) is one key, the adapter reads that key's rows with a second query (`WHERE DataAlteracao = @t AND Id = @id`, at most 1000 rows, see "Long series") and emits them all, with `more = true`. A `limit` below 2 is refused (`Config`). A row whose `Id` is NULL makes no mark and does not stop the cursor; a row whose `Id` cannot be read fails the call (`SourceError::Query`), because it could be a delete.
- **Long series:** `log_series` asks for `LOG_SERIES_CAP + 1` (1001) rows of one key; if more than 1000 come back the call fails with `SourceError::Query` (never a silent cut: the rows are ordered by `Operacao`, so a cut would drop the `EXCLUSÃO` rows after the `ATUALIZAÇÃO` ones). It does not happen in the real log; if it ever does, the feed stops on that key and the edit rescan and the absence path keep finding changes, later. A series page can therefore hold more marks than `limit` (all with the same id and time); the core does not assume `marks.len() <= limit`. A series is emitted with `more = true` and the cursor rests on its key, so it can be read again inside the 10-minute overlap of the next cycle: that costs one more query, nothing else (the core drops repeated marks).
- **Mark time:** `DataAlteracao` is a `datetime`, whose ticks are 1/300 s; the driver gives the exact tick (`.003333333`). The mark's `at` is rounded to the millisecond SQL Server shows (`.003`, `.007`), a pure function of the tick, so `(external_id, kind, at)` is the same in every cycle that re-reads a row. The cursor keeps the exact tick, and `CAST(@p AS datetime)` returns to that same tick.
- **Untrusted text:** an unknown `Operacao` goes to logs and the diagnostics screen, so control characters, line breaks and bidirectional controls (U+2028/2029, U+200E/F, U+061C, U+202A-202E, U+2066-2069) become U+FFFD before it is cut to 64 characters.
- **Clock faults:** (1) a log row dated more than 5 minutes after the PC's clock is counted in `ChangePage.future_rows` (distinct rows of the delivered page, for the last cycle only; the core shows that value, it does not add cycles up) and logged as a warning at most once an hour and the cursor never rests beyond the clock plus 5 minutes, so one bad row cannot park it in the future; the mark is still delivered. (2) If the PC's clock is set back by **more than the 10-minute overlap**, rows written after the correction carry earlier times than the cursor and are skipped by the feed until the clock catches up; the edit rescan (5 min) and the absence path find those tickets, only later (ADR 0006, Decision 16, item 5). This is a known limit, not detected by the adapter.
- **Fixtures:** `TicketsLog` in `schema.sql` (the three columns by the guide; the snapshot columns are assumed, only to prove the grant). `seed.sql` loads `Operacao` from the guide's exact bytes: an update, a delete with the ticket absent (77), a delete row with the ticket still present (2), an unknown value, a value with a trailing space, three ids and two operations of one id at one time, a NULL `Operacao`.

## Read results

| Case | `SourceRead` |
|---|---|
| `PesoTara`, `PesoBruto` or `PesoLiquido` ≤ 0, or empty `Codigo` | `Open` (watched, re-read each cycle) |
| product id in `skip_product_ids` (default `[2]`) | `Skipped` (reason shown on the status screen) |
| no product row | `Finished` without product (SA-3, until answered) |
| `TicketType` 3 or 4 | `Skipped` (reason `UnsupportedTicketType`) |
| inbound `PesoFinalTotal` off by more than the tolerance, or negative | `Held` ("Retidos (peso final)", not an error); "Reenviar" sends it anyway |
| unknown `TicketType` (NULL included: "vazio"), net mismatch, discounts above net | not sent; reported as an error with the spec's pt-BR text |
| otherwise | `Finished(ScaleTicket)` |

## Reading rules

- Fixed parameterized `SELECT`s only; each batch runs `SET LOCK_TIMEOUT 2000` at `READ COMMITTED` (no `NOLOCK`); error 1222 (lock timeout) skips the cycle and sends nothing (Decision 7).
- `read_since`: `Tickets.Id > cursor` in `Id` order (at most `limit`) plus the ids of the open set; the cursor is the highest `Id` read, as text.
- `read_window`: tickets whose second weighing time is on or after `since`, in `(second weighing time, Id)` order, paged with `after`; used for edit detection and for the setup's chosen start date (Q-1 as decided: every ticket since a date, oldest first).
- `read_one`: a ticket by `Id`, for "Reenviar".
- Child rows are loaded with the batch (`IN` lists of the batch's ids), not one query per ticket.

## Schema facts reflected in the code

`PesoBruto`, `PesoTara`, `PesoLiquido`, `PesoFinalTotal`, `Porcentagem` are `float` (weights must be whole kg, else the row is unreadable; floats become the shortest decimal, 12.7 stays 12.7); `Codigo` is `int` (text accepted); times are `datetime2` without zone (queries cast to `datetime2`, the "missing time" sentinel is `datetime2`, the paging token keeps 100 ns). `DescontoGraoTickets.Indice` is not read and not granted until SA-7c; a weight within 1e-6 of a whole number (31999.999999999996) is that number, any other fraction is unreadable; `Porcentagem` is rounded to 3 places, half up, before the kg is computed and sent (13.000000000000002 → 13), because the backend refuses more than 3.

## Fixtures and tests

`tests/fixtures/bj/` has the surveyed schema (`schema.sql`), anonymized rows (`seed.sql`), and a Docker Compose SQL Server with `load.sh` for a machine that has Docker. Cases: finished inbound with several discount rows (highest wins) and two trailers, finished outbound (tare first), open ticket, product 2, no `Codigo`, no product row and no people, net mismatch, empty person name, unknown type, customer without a `Pessoas` row, discount needing rounding, other discount id (9), types 3 and 4, final total off by 10 kg, negative final total, outbound final total ≠ net, five discounts with a 0.5 kg difference (accepted).

- `tests/mapping.rs`: pure mapping tests (`map_ticket` on plain rows); run everywhere, no database.
- `tests/mssql.rs`: one test against a real SQL Server, for GitHub Actions. It runs only when `SCALE_TEST_MSSQL_HOST`, `_PORT`, `_USER` and `_PASSWORD` are set (an admin login, e.g. `sa`); otherwise it prints a skip line and passes. It drops and recreates database `scale_test_bj` (only if it carries the test's own marker; it refuses a non-loopback host unless `SCALE_TEST_MSSQL_ALLOW_REMOTE=1`), loads `schema.sql` and `seed.sql`, runs the login script (variables substituted) for `scale_test_bj_reader`, then reads as it: window order and paging, `read_since` with the open set, `start_cursor`, `read_one`, wrong password (`Config`), a write refused to the reader, a child-table edit changing the output, and a lock held by another session (`LockTimeout` in about 2 s). It must not share a SQL Server with a database named `bj` that matters.

## Behaviors to know

- Connection: a new connection per call, TCP (host and port, or a named instance through SQL Browser), `EncryptionLevel::On`, 10 s connect timeout and 15 s per query (session dropped on expiry); `trust_server_certificate` is accepted only for `localhost`, `127.0.0.1`, `::1` (else a `Config` error). Each session sets `LOCK_TIMEOUT 2000`, `DEADLOCK_PRIORITY LOW`, `READ COMMITTED`; every query ends with `OPTION (MAXDOP 1)`; limits are clamped to 500.
- A row that cannot be decoded (NULL `TicketType`, bigint/float where an int is expected, float `Porcentagem`) becomes `Invalid` with the fixed message "linha do banco da balança em formato inesperado" and the batch goes on; a row whose `Id` cannot be read is skipped with a log line without data.
- `read_window` finds the lowest `Id` that can matter (first weighing within 2 days before the start date, or second weighing on or after it) and bounds the page query with `Id >=` that value. A ticket opened more than 2 days before the start date and still unfinished is not watched by `start_cursor`; the edit scan catches it once finished. Ties on the same second weighing are ordered by numeric `Id`; the `after` token is `"<second weighing, ms>|<Id>"`. If a full page has no row with a readable token the call fails with a `Query` error.
- `read_since` returns a fresh read of every open id that still exists, also beyond `limit`; the next cursor is the highest `Id` of the page after the cursor.
- A related row that cannot be used makes the ticket `Invalid` ("linha do banco da balança em formato inesperado") instead of being sent without it: a discount row with NULL `DescontoGraoId` or NULL `Porcentagem` (a missing discount would reach the stock), and a person (`Pessoas.Nome`) that cannot be decoded. A NULL or empty `Nome` is still allowed (code only, AC-20).
- The window sort key (second weighing, with a `1753-01-01` sentinel for NULL) is computed once per row in a `CROSS APPLY`. The key is an expression over two columns, so it cannot use an index; the `Id >=` bound limits the scan. Measure paging in the pilot.
- `count_window(since)` counts the finished tickets in the window that `read_window` would return, product-2 (skipped) and invalid ones included; it is not a count of tickets that will be sent.
- The lowest-`Id` lookup is computed once per scan and cached for 5 minutes per start date (`start_cursor` and the first page refresh it; later pages and `count_window` reuse it). A finished ticket with no second-weighing time is included (sorted first) and mapped to `Invalid` (horário ausente) while its `Id` is at or above that bound; one older than the bound is not found.
- The finished test is the same in SQL (`ISNULL`) and in Rust, so `read_window` never returns `Open`: `TicketType` 3 or 4, whatever the weights and the code (counted as `Skipped`); otherwise weights above 0 with NULL as 0, `Codigo` not empty after trimming spaces and, for an inbound ticket, a non-NULL `PesoFinalTotal`. A NULL `TicketType` is not inbound, so it reaches the mapping and is an error (`UnknownDirection` "vazio"), never a ticket left waiting forever.
- A `Porcentagem` with float noise that rounds to 0 at 3 places (1e-10, -0.0004) sends no discount and adds 0 kg to the check.
- A discount percentage below 0 or above 100 makes the ticket `Invalid` (`DiscountOutOfRange`); a discount whose kg is zero is not sent; percentages and kg are normalized so the column scale does not change the fingerprint. Where BJ has two rows of the same discount id it sums them in `PesoFinalTotal`, the app sends the highest, so the check holds that ticket (covered by a test).

## Read-only login

`sql/create-readonly-login-windows.sql` (preferred, no password) or `sql/create-readonly-login.sql` (SQL login, `CHECK_POLICY = ON`; admin password in `SQLCMDPASSWORD`, reader password in the `READER_PASSWORD` environment variable, never `-v`/`-P`). Both include `sql/readonly-grants.sql`: column-level `SELECT` on exactly the columns listed in `schema.rs::read_columns()` (a test keeps them equal). A value with a quote or bracket breaks the script on purpose.

## Open (needs the scale computer)

`TicketsLog` keys and indexes, and whether an edit made only to a discount writes a log row (ADR fact 11); SA-2 time columns, type and zone (order is confirmed);  SA-3 product name table, no-product-row rule; SA-4 customer role on inbound; SA-7 stored discount kg / `measured_value` / "largest" rule; cancelled or deleted flag (Q-8); a change column (would only narrow the window).
