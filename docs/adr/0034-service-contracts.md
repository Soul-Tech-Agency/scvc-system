# ADR 0034: Service contracts (cleaning and drying) in `finance`

**Status:** **accepted (2026-11-25)**. The user approved this ADR and answered #84 Q-1..Q-7 (`docs/delivery/decisions.md`, "User decisions (2026-11-25)"); the answers are folded below (Delta 6). Proposed 2026-11-24.
- **Reviews approved:** Code Review, QA [Security] and the Database Architect approved Delta 1 (08c942a2). Their first-round findings are folded in Delta 1 (Code Review CR-1..CR-16, security M1..M3, L1..L6, I1..I4, DBA DB-1..DB-9), and their re-check notes in Delta 2 (marked "code review re-check N-n", "security re-check N-n", "DBA re-check"). Each fix is marked where it lands.
- **Delta 3 (2026-11-24, D13):** the read additions the screens need (design 6420ed3e, `frontend/docs/design/screens/finance/service-contract-messages.md` §4–§5). Items marked **re-check** in D13 change something the reviewers approved and need their re-check: Code Review on D13.1, D13.4, D13.5, D13.6 and D13.9; QA [Security] on D13.1, D13.4 and D13.6; the Database Architect on D13.1. The other items need none.
- **Delta 4 (2026-11-24):** the re-checks of Delta 3 (02b793c2): QA [Security] and the Database Architect approved; Code Review asked for N1..N6, folded here (marked "code review D3 re-check N-n"), with the DBA's optional D3-2 and a security test note. Code Review approved it; its one nit (D13.1's wording) is folded.
- **All reviews approved:** Code Review, QA [Security] and the Database Architect, through Delta 4.
- **Delta 5 (2026-11-25, wording only, no decision change):** after S1-W was built and approved, D3 states that only tickets and aliases carry `company_id` (the child tables are reached through the company-filtered ticket), and corrects the `final_weight_grams` note.
- **Delta 6 (2026-11-25, the user's answers):** Q-1 (a) the number's own sequence (D4, built in S1-F); Q-2 and Q-7 final (D3); **Q-3 changed: the receiving capacity leaves out the balances of clients with an open service contract** (D14, slice S1-C); Q-4 the assistant follows the purchase and sale contract rules (D9 final, D7, D13.6); Q-5 (b) "Reabrir contrato" (D13.7, built); Q-6 (b) the waiver's own end date "Isenta até" (D13.8, built in migration 1; D6). **Re-check:** Code Review on D4, D9, D13.7, D13.8 and D14; QA [Security] on D9 and D13.8; the Database Architect on D13.8 (migration 1, the waiver index) and D14's query. Q-3.1 was answered later the same day (Delta 8).
- **Delta 7 (2026-11-25, re-checks of Delta 6):** Code Review (changes requested, medium): M1 (in ADR 0033), M2 (D13.8 validated on the merged contract), M3 (`assistant_scope.rs` owned by #85's S1-U), L1 (D13.6), L4 (D14 tests), L5 (S1-C's base). QA [Security] (approved with changes, low): L4 (new question #84 Q-9), I1 (assistant previews). DBA (approved): DB-1 (as M2), DB-2 (`service_contracts_open_client_idx`), DB-3 (suggested-number retries), DB-4 (`NOT NULL`, named `CHECK`s). Each is marked where it lands. Documentation catching up: S1-F already started with these findings in its brief.
- **Delta 8 (later 2026-11-25, the user's answers to Q-3.1 and Q-9):** Q-3.1: the receiving capacity's answer and panel list the service clients left out (D14, new field `service_clients`, S1-C now also owns `openapi.json` after S1-A); Q-9 (c): "Isenta até" at most `delivery_until` + 1 year, and always visible (D13.8, D10). **Re-check:** Code Review on D14 and D13.8; QA [Security] on D14's new field; the DBA on the new `CHECK`.
- **Delta 9 (2026-11-25, QA [Security] re-check of Delta 8, approved with low notes):** L4 the waiver `CHECK` names as built on `agent/s84f` (D10, D13.8); I1 D14's partner-name call and isolation test.
- **Delta 11 (2026-12-01, D15):** the user replaced the per-contract waiver switch (S7, #84 Q-6, Q-9): a withdrawal of the client is waived automatically up to the final weight of the inbound tickets linked to the client's contracts, until `delivery_until` + 30 days inclusive, FIFO with spill-over across contracts (withdrawal allocations, the pattern of ADR 0037); one withdrawal pays the fee on the charged quantity; an unlink or a downward weight correction that leaves the balance negative creates a pending waiver charge that finance approves (fee and due date editable) or dismisses with a reason, and a relink or an upward correction cancels it; the two waiver columns are dropped in a second release (approved). Decisions of 10:31, 10:38 and 11:43. **Open:** D15.12. D15 replaces D6, D13.8 and the waiver parts of D1, D7, D9 and D10. **Re-check:** Code Review on D15; QA [Security] on D15.3, D15.5, D15.7; the DBA on D15.4, D15.6, D15.9; alarch on D15.4.
- **Delta 10 (2026-11-26, the user's answer on a negative moisture):** a **negative** measured moisture is treated like one above 100: `ticket_moisture_ambiguous`, not billable on the drying line, flagged for correction at the scale (D3). Exactly 0 and exactly 100 are accepted. Rejected: accepting it with the points floored to 0. **For `backend-dev`:** on `agent/s84f` the check is in `backend/crates/finance/src/…/tickets.rs` (around line 95), which today refuses two moisture discounts and a value above 100 on a `per_sack_per_moisture_point` line; it adds `< 0` to the same refusal, with tests for -0.001, 0, 100 and 100.001. **Re-check:** Code Review on D3.

**Spec:** `docs/product/features/service-contracts.md`, backlog **#84** (AC-1..AC-28, S1–S19, S5, S9.1, #84 Q-1..Q-4). **Rules:** `backend/crates/finance/docs/service-contracts.md` and the finance and weighing docs, aligned by the PO with the first version of this ADR in cdad0afb. "Notes for the PO" lists what Delta 1 changes again.
**User decisions applied:** S1–S19, S5 and S9.1 (2026-11-23/24), and #84 Q-1..Q-7 (2026-11-25; code review CR-13: the spec's numbering, so they don't clash with #85's Q-S1), recorded in `docs/delivery/decisions.md`. Q-3.1 and Q-9 (later 2026-11-25, Delta 8). None open.
**Base:** `build/first-round` (production lineage). **Related:** ADR 0011 (contracts totals), ADR 0013 (negative balances), ADR 0016 (attachments, D14 `original_name`), **ADR 0019** (partner contracts; Note 3, optimistic versions; **Note 4, the binding "third attachment parent" limit**), ADR 0004 (assistant classes).
**Contract fragment:** `docs/adr/0034-service-contracts.openapi.yaml`.

## Context

- A cerealista cleans and dries grain it doesn't own. The grain stays the client's balance in `inventory`. The company bills a fee per ticket at the client's negotiated prices. First case: Porto Cereais.
- What this lineage already has, and this ADR builds on:
  - `finance` contracts with the number (#43) and signed copies (#68, `finance.contract_attachments`, the `signed` mark).
  - Partner contracts (ADR 0019): their own aggregate, tables and number sequence, and a second attachment table. The attachment pipeline's shared functions live in `contract_attachment`.
  - Titles with `TitleOrigin`, and `titles_origin_check` widened by content (`20261111190000`, `NOT VALID`, then `VALIDATE` in its own migration).
  - The withdrawal created from `inventory`'s movement event (`docs/stock-and-pricing.md`, step 4).
  - `app` mounts several `finance` routers, each through `company_kind::serving(router, kinds)`: the per-router gate already exists.
  - `weighing::find_tickets` (used by `finance` and `fiscal`), the `moisture` mark on `DiscountAlias` (#38), and `measured_value` as `NUMERIC(9,3)` with no upper bound.
- **Use cases and transactions in this lineage** (code review CR-2): a use case reads through ports, each on its own connection. Its writes go to the unit of work, and `commit` owns the transaction. Concurrency is optimistic: a `version` compare-and-swap (CAS) at commit, as ADR 0019 Note 3 replaced `FOR UPDATE`.

## D1. A separate aggregate in `finance`

**The aggregates.**
- `ServiceContract` (with its `ServiceLine`s), `ServiceTicketLink` and `ServiceStatement` (with its items) are new aggregates in new tables.
- They are never a `Contract` nor a `ContractKind`: `finance.contracts`, its `CHECK`s, rows and reads are untouched (spec C8).
- **Why not a third `kind`:** every trading read (coverage, margin, contracts totals #70, harvest position #21/#32, receiving capacity #31, partner contracts #75, `contratos.csv`) reads `finance.contracts`, and each would have to filter the kind out, now and in every future read. Separate tables keep them out by construction (AC-6), as ADR 0019 did. The one read that looks at service contracts on purpose is the receiving capacity's exclusion of the clients' balances (D14, #84 Q-3); it reads `finance.service_contracts`, never through `finance.contracts`.
- **AC-6 is still tested:** each read gets a test with a service contract, a link and a statement present; the receiving capacity changes only as D14 says (spec AC-6a). `ContractLink` register with a service contract's id is 404.

**The request body** (AC-4; code review CR-12).
- **Trading fields are refused, not ignored.** The register and `PATCH` body types are `deny_unknown_fields`, with no `serde(flatten)`. They declare each trading field (`pricing`, `price_per_sack`, `premium`, `quantity`, `brokerage`, `quality_items`, `additional_buyer_ids`, `barter`, `on_fixation`) as a "present" marker that tells absent from present, an explicit `null` included (for example `Option<Option<serde_json::Value>>` with `#[serde(default, deserialize_with = …)]`). The use case answers 422 `invalid` on the first one present: `"price_per_sack": null` is 422, never ignored.
- **`on_fixation`** is both a field name in that list and a value of `payment_modality`. `payment_modality: "on_fixation"` is 422 `invalid` on `payment_modality` (S16).
- **Any other unknown field is 400 `bad_request`.** That includes read-only fields: `id`, `company_id`, `closed_at`, `deleted_at`, `status`, `figures`, `created_at`, and `version` on register. Each has a test.
- **`PATCH` lines** replace the whole set: `lines`, when sent, is the full new list, with the same rules as register. It is allowed only while the contract has no `Confirmed` statement (`service_contract_billed`).
- **`partner_id` or `product_id`** can't change while the contract has any link: 422 `service_contract_in_use` (provisional text; code review CR-14, security M2). Re-validating every linked ticket was rejected as heavier, for a change the user can make by removing the links first.

**A closed contract** (designer's D-2, Delta 3; Delta 6). `PATCH` on a closed contract changes only `number` (which the number rules let change also when closed, D4), `waives_withdrawal_fee` and `waives_withdrawal_fee_until` (the waiver outlives the contract's open state, #84 Q-6, D13.8). Any other field **whose value changes** is 422 `service_contract_closed`; a field echoed with its current value is accepted and changes nothing, so a form that sends the whole contract works (code review D3 re-check N4). Partner contracts refuse changes once closed the same way (`partner_contract_closed`). Anything else needs "Reabrir contrato" first (D13.7, #84 Q-5).

**Optimistic version** (ADR 0019 Note 3; code review CR-2). `ServiceContract.version` is bumped by every write that touches the contract or what hangs on it: update, close, reopen, remove, link, unlink, statement confirm and reverse. `PATCH` carries `version`, and a stale one is 409 `conflict`.

## D2. Company-kind gate (S15)

- `finance` exports `pub const SERVICE_COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::GrainMerchant];` and `finance::service_contracts_router(...)`, which holds every route of D8.
- `app` mounts it through `company_kind::serving(…, finance::SERVICE_COMPANY_KINDS)`, so a `Farm` gets 404. No middleware change.
- Use cases never check the kind. The withdrawal waiver (D6) runs in an inbox handler, not a route, and needs no kind check: only a grain merchant can have a service contract.
- Refusing to grant `service_*` to a farm's member waits for #59 (spec C9).

## D3. Ports to `weighing`

`find_tickets` stays as it is: widening it would put the discount and alias joins on every `finance` and `fiscal` call. `weighing` adds two queries, only adding code (spec C11). Both filter tickets and aliases by `company_id`; the child tables (participants, products, discounts, stock) have no `company_id` and are reached only through the company-filtered ticket (security L1; wording corrected in Delta 5).

| Query (`weighing`, public) | Returns |
|---|---|
| `find_service_tickets(company_id, ids)` | per ticket of the company, not removed: `id`, `scale_code`, `direction`, `third_party`, `net_weight_kg` (`i32`), `final_weight_grams` (`Option<i64>`), `owner_id` (the partner linked to the `Producer` participant's alias; `None` if unlinked or `own_stock`), `product_id` (the product linked to its product alias, if any), `stock_status` (text), `moisture_values` (`Vec<Decimal>`: the `measured_value` of each discount whose alias is marked `moisture`, `NULL`s left out), `second_weighing_at` |
| `search_service_tickets(company_id, owner_id, product_id, from, until, after, limit)` | the same summaries for `inbound` tickets not removed and not `third_party`, **with `stock_status = posted`** (in SQL), whose `Producer` alias is linked to `owner_id` and product alias to `product_id`, with `second_weighing_at` from the start of `from` to the end of `until` (Brasília time); ordered by `(second_weighing_at, id)`; **keyset paging**: `after = (second_weighing_at, id)` of the last row seen, `limit` 1..200 (code review CR-1) |

**`final_weight_grams`** comes from `weighing.tickets`, a generated `NOT NULL` column, so it is always present in practice; the `Option` stays only in the type (code review CR-7, DBA DB-8; Delta 5 drops the "missing join row" wording, which was inaccurate).

**The ports.** `finance`'s `TicketDirectory` gains `service_tickets(company_id, ids)` and `search_service_tickets(...)`, returning its own `ServiceTicketInfo`, with its own `TicketStockStatus`: `Posted` or `Other`. `app`'s `WeighingTicketDirectory` adapts both.

**Suggestions** (code review CR-1).
- `GET /service-contracts/{id}/ticket-suggestions?after=&limit=` (`limit` up to 100).
- `finance` pages through `search_service_tickets` over the contract's period. It drops tickets already linked to any service contract (one lookup by `ticket_id`, filtered by `company_id`) and fills the page from the following weighing pages, reading at most 5 of them per request.
- The answer is the page plus `next_cursor` (`null` at the end). A run of linked tickets can make a page short, but the cursor always moves on, so the list never gets stuck.
- **The cursor is parsed strictly** (security re-check N3): an opaque encoding of `(second_weighing_at, id)`. A malformed, tampered or out-of-range one is 422 `invalid` on `after`, never a 500. It carries no company or contract and is applied only inside the caller's company and contract.

**Linkable (AC-8)** is decided in `finance` from the summary, in this order (security L1):
1. `service_tickets(company_id, ids)`. A ticket it doesn't return (another company's, removed, nonexistent) is `ticket_not_linkable`.
2. Preview and confirm only: a ticket of the company not linked to this contract is `ticket_not_linked` (security re-check N1). It comes after step 1, so a foreign ticket never reaches it.
3. `direction = inbound`, not `third_party`, `stock_status = posted`, `owner_id = contract.partner_id`, `product_id = contract.product_id`; otherwise `ticket_not_linkable`.
4. Link only: the "already linked" lookup, filtered by `company_id`: `ticket_already_linked`. Preview and confirm instead check the link's `statement_id`: `ticket_billed`.
5. Preview and confirm only: the basis weight and the moisture (below).

A foreign ticket, linked or not, and a nonexistent id give **identical 422 bodies** on link, preview and confirm, with no weight or moisture in them. Tests cover all three.

**Basis weight** (code review CR-7).
- `NetBeforeDiscounts`: `net_weight_kg × 1000` grams.
- `FinalAfterDiscounts`: `final_weight_grams`.
- A basis weight that is missing or ≤ 0 is `ticket_not_linkable`: never billed, never a `CHECK` violation and a 500.

**Moisture** (S11, AC-12; code review CR-5):
- exactly one value in `moisture_values` is the measured moisture;
- none: `ticket_without_moisture`;
- more than one marked discount carrying a value: `ticket_moisture_ambiguous` (#84 Q-2, decided 2026-11-25: several moisture codes per scale stay allowed; the ticket isn't billed on the drying line until the marks or the ticket are fixed);
- above 100: `ticket_moisture_ambiguous` too (#84 Q-7, decided 2026-11-25: not billable on the drying line, flagged for correction at the scale; `measured_value` has no upper bound, DBA);
- below 0: `ticket_moisture_ambiguous` too, like above 100 (Delta 10, decided 2026-11-26; `measured_value` has no lower bound either). Exactly 0 and exactly 100 are accepted.
- These checks apply only on a `per_sack_per_moisture_point` line, as `ticket_without_moisture`.

**Changed after billing** (S10, AC-17). It applies only to billed tickets, computed on read: the query no longer returns the ticket, or it isn't `posted`, or its basis weight differs from the item's. An unbilled ticket in that state is `ticket_not_linkable` (AC-17).

**Weights without `ticket:read`** (security I4). `service_contract:read` and `service_statement:*` show a ticket's weights, moisture and weighing time without `ticket:read`, always of the same company and only for tickets that can be or are linked. The spec's screens need it, so it is accepted as part of those permissions.

## D4. Number, `signed` and signed copies (S9, S9.1)

**Number.**
- `number TEXT NOT NULL` on `finance.service_contracts`, following the rules of Contract number in `docs/contracts.md`: trimmed, 1–30 characters, no control characters, unique among the company's service contracts not removed compared without case, changeable any time (also when closed), never back to `null`, not personal data.
- A repeated number is 409 `service_contract_number_in_use`.
- No existing contract changes.
- **Its own sequence per company and year (#84 Q-1 (a), decided 2026-11-25)**, by the rules of Contract number in `docs/contracts.md` and as partner contracts do (`docs/partner-contracts.md`); a number may repeat between books, as between sale and purchase. Built in S1-F:
  - the suggestion is the highest `NNN/AAAA` sequence among the company's service contracts of the year of registration (Brasília), removed ones included, plus 1; `001/{year}` when there is none; a typed number in that format counts, any other text doesn't;
  - **`register` without `number`** takes the suggestion at commit under `pg_advisory_xact_lock(hashtextextended('finance.contract_number:' || company_id || ':service_contract:' || year, 0))`, checks it again inside the transaction, and **on any unique conflict of the suggested number** (the index, whatever made it: a typed number, a concurrent register) retries with a fresh suggestion, at most 5 times, then answers the generic 409 `conflict` (DBA DB-3). `service_contract_number_in_use` is only for a **typed** number already taken. Test: a typed `005/2026` committed between the suggestion and the insert of a register without number makes that register retry and get `006/2026`, never `service_contract_number_in_use`;
  - **`GET /service-contracts/next-number`** (`service_contract:create`) answers `{ "data": { "number": "005/2026", "label": "Contrato de prestação de serviço" } }`, read-only; the number saved may be a later one;
  - `label` "Contrato de prestação de serviço" in every contract answer too, as partner contracts;
  - tests: two concurrent registers without a number get consecutive numbers; a removed contract's number is never suggested again; `010/2026` typed makes `011/2026` next; `CT-9` doesn't count; another company's numbers don't count; a sale contract's `001/2026` doesn't move the service sequence.

**Signed copies.**
- A table of their own, `finance.service_contract_attachments`, with the columns, `CHECK`s, limits and rules of `finance.contract_attachments`, `original_name` included.
- **`original_name`** (code review CR-15). Security verified that the pipeline reuses the contract-attachment handling: the name is cleaned by the kernel's `OriginalName`, and never goes into a key, path, header or log. #68's precedent (contract attachments keep it under ADR 0016 D14) applies, unlike ADR 0019 Note 5.
- Keys are `finance/<company_id>/<attachment_id>[.preview]`, so the purge's prefix delete covers them.
- **Widening `finance.contract_attachments`** was rejected: its foreign key would become a polymorphic parent, a narrowing of an existing constraint.
- **ADR 0019 Note 4 applies:** this is the third attachment parent. Slice S1-K first extracts the `AttachmentParent` use case and moves contract and partner-contract attachments onto it. Their existing tests must pass unchanged. No third copy of `send`.
- **Upload limits** (code review CR-4, security M1):
  - The service router keeps `DefaultBodyLimit` = `contract_attachment::BODY_LIMIT` on the upload route.
  - In `app/src/middleware/timeout.rs`, the private `is_attachment_upload` feeds the `pub fn`s `is_media_upload` and `is_upload`. `upload_limit.rs` imports `is_media_upload` (and `is_file_upload`) from there. `is_attachment_upload` gains the anchored prefix `/service-contracts/`, so both middlewares see the route (code review re-check N5). Tests mirror the `/partner-contracts/` ones in `timeout.rs` and `upload_limit.rs`.
  - `app/docs/middleware.md` says so.
  - DevOps extends the reverse proxy's upload body-timeout and min-rate rule to `/service-contracts/*/attachments`.
- `signed`, the `signed=` filter, the permissions (send and remove with `service_contract:update`, view with `:read`), removal with the contract, the file name `contrato-<número>-<n>.<ext>`, and the export at `financeiro/contratos-assinados/servico/` all follow #68.

## D5. Statements and titles (S4, S5, S10, S12, S13)

**Preview** (`POST /service-statements/preview`).
- It takes `service_contract_id` and either `ticket_ids` (1..500) or a period `{from, until}` (code review CR-12, security L3).
- A period resolves to the contract's linked, unbilled tickets weighed in it (Brasília dates), at most 500 by `(second_weighing_at, id)`, with `truncated: true` when there are more. Their links come from `finance`'s own table, and their summaries from `service_tickets`, called in batches of at most 500 ids. With the 500-ticket cap, that is one `weighing` call per preview (code review re-check N3).
- A missing, removed or other company's contract is 404 on preview and confirm (code review re-check N4).
- **The answer** has:
  - `contract_version`;
  - the items;
  - per-ticket `flags`: `ticket_not_linkable`, `ticket_not_linked` (same company, but not linked to this contract; new, provisional text), `ticket_billed`, `ticket_without_moisture`, `ticket_moisture_ambiguous`;
  - the billable `ticket_ids`;
  - the `total`.
- It writes nothing.

**Confirm** (`POST /service-statements`) takes:
- `service_contract_id`;
- `contract_version` (from the preview);
- `ticket_ids` only (1..500, the preview's billable list, never a period);
- `issued_on`, not in the future;
- `category_id`: an `Income` category of the actor's company, not removed. Another company's id answers as a nonexistent one, under test (security L6).
- `total`.

**Error mapping, one for preview, confirm and link** (code review CR-5):
- **The preview never refuses a ticket** (code review re-check N1). It answers 200 and reports each refused ticket in `flags`. **Link and confirm** answer 422 for the first refused ticket.
- **Confirm's check order** (code review re-check N2):
  1. the contract: 404, or 422 `service_contract_closed`;
  2. a stale `contract_version`: 409 `statement_changed`;
  3. each ticket in the order of D3: 422 with `error.ticket_id` and its code (security L1);
  4. a recomputed total different from the preview's: 409 `statement_changed`.
- **409 `statement_changed`** therefore means only a stale version or a different total (the contract, its links or its statements changed since the preview). Every other refusal is 422.
- **422 `service_contract_closed`** when the contract is closed.
- `ticket_changed_after_billing` belongs to billed tickets only (contract `get`, the links list), never to a preview or confirm.

**Values** (AC-11, AC-16), exact integers:
- `points_milli = (measured − base) × 1000`, floored at 0 (both have 3 decimals);
- `per_sack`: `grams × price / 60 000`;
- `per_ton`: `grams × price / 1 000 000`;
- `per_sack_per_moisture_point`: `grams × price × points_milli / 60 000 000`;
- each in `i128`, rounded half up to the cent per ticket and line, then summed;
- an `i64` overflow of the total is 422 `invalid`.

**Confirm's flow** (code review CR-2, security M2).
1. Read the contract (with `version`), the tickets (`service_tickets`) and the links.
2. Recompute and compare with the preview's `contract_version` and `total`.
3. At commit, in the unit of work's transaction:
   1. `UPDATE finance.service_contracts SET version = version + 1 WHERE id = $id AND company_id = $co AND version = $v AND closed_at IS NULL AND deleted_at IS NULL`. Zero rows means `statement_changed`, or `service_contract_closed` / 404 when a re-read shows why.
   2. `UPDATE finance.service_ticket_links SET statement_id = $statement WHERE company_id = $co AND service_contract_id = $id AND ticket_id = ANY($ids) AND statement_id IS NULL`. A row count different from `ids.len()` is `statement_changed` and rolls back.
   3. Insert the statement and its items.
   4. If `total > 0`, insert the receivable, by the rules below.
   5. Write the `ActionPerformed`.
- **A concurrency test is required:** a `PATCH` of the prices between preview and confirm makes the confirm 409 `statement_changed`, and nothing is billed at the old prices.

**The receivable** (step 3.4):
- partner: the client; origin `ServiceStatement(id)`; the chosen category;
- described `Prestação de serviço de {produto} em {dd/mm/aaaa}` (`issued_on`);
- one installment due by the contract's terms from `issued_on`: `Term` days or date, never before `issued_on`; `OnDelivery` on `issued_on`.

**"Billed once"** (AC-14, S19) is a database fact. The link's `statement_id` (DBA DB-2) plus the unique `ticket_id` mean a ticket is linked once, and so billed once.

**Reverse** (`POST /service-statements/{id}/reverse`).
- A `Reversed` statement answers 422 `statement_reversed`, a rule code (code review CR-12).
- A title with a settlement answers 422 `title_has_settlements`.
- At commit:
  1. the contract's version CAS (step 3.1, without the open check: reverse is allowed on a closed contract; to bill the tickets again, the user reopens it, D13.7, #84 Q-5);
  2. the title removed with its own `version` CAS: a settlement in between bumps it, and the reverse answers 409 `conflict`;
  3. the statement set `Reversed` with `reversed_at`;
  4. its links' `statement_id` cleared;
  5. the `ActionPerformed`.
- A statement with total 0 has no title and is reversed the same way.

**Link and unlink** (code review CR-2).
- **Link:** the contract's version CAS, then the inserts. The unique `ticket_id` turns a race into 409 `conflict`.
- **Unlink:** the contract's version CAS, then `DELETE … WHERE ticket_id = $t AND service_contract_id = $id AND statement_id IS NULL`. Zero rows is `ticket_billed`, or 404 when there is no link.

**Titles of origin `service_statement`** are generated titles (`docs/titles-and-settlements.md`):
- title `remove` refuses them (`title_generated`); only the reverse removes one;
- title `update` changes what it changes on any generated title;
- `origin_status` is the statement's status;
- they settle like any receivable, and appear in the titles' lists, the `origin` filter and the category report (AC-21);
- no dashboard change (S17).

**Payment in grain later** (S5, AC-18). How a statement is paid lives only in its title, which points back by `origin`. A second settlement mode would be a new, optional "grain settlement" of a statement, with no change to `service_statements` or its items. Nothing is built or reserved for it.

**Derived (AC-15)** in `get`/`list`:
- billed quantity: each billed ticket's basis weight, counted once even with two lines;
- billed amount: the sum of the `Confirmed` statements' totals;
- received: what was settled on their titles;
- open: billed amount − received;
- progress: billed quantity ÷ `estimated_quantity`.

**Changed-ticket flags are bounded** (code review CR-12, security L4):
- `GET /service-contracts/{id}/tickets` is paginated (`per_page` ≤ 100), and each link on the page carries `changed_after_billing`;
- contract `get` carries `flagged_tickets`, computed over at most the first 1 000 billed links by `(created_at, id)`, in `service_tickets` calls of 500 ids, with `flagged_truncated` when it stopped early.

**Categories** (S13; code review CR-8, DBA DB-7, security L6):
- "Receita de limpeza" and "Receita de secagem" (income, ordinary) are created when the company has **no service contract row at all**, removed ones included, in that register's transaction;
- `INSERT … ON CONFLICT (company_id, name) WHERE deleted_at IS NULL DO NOTHING` (the index `categories_name_key`);
- audited with the existing action `finance.category.register_defaults`, **only for rows actually inserted** (no new `.seed` action).

## D6. Withdrawal fee waiver (S7, AC-19, AC-20)

> **Replaced by D15 (Delta 11, 2026-12-01).** Kept as the record of what was built in S1-F.

- **The column.** `finance.withdrawals.waived_by_service_contract_id` is new, nullable, with a composite foreign key with `company_id` (DBA DB-4). No row is filled.
- **The lookup.** In the inbox handler that creates a withdrawal (step 4), before the Settings fee is read, find the service contracts that match:
  - of the company, not removed, with `waives_withdrawal_fee`, **open or closed** (#84 Q-6 (b), decided 2026-11-25);
  - `partner_id` = the producer and `product_id` = the product;
  - `delivery_from ≤ withdrawn_on ≤ waives_withdrawal_fee_until` (the waiver's own end date, "Isenta até", D13.8).
- **The effect.** The oldest match (`created_at, id`) gives the withdrawal fee 0, value 0, `Priced`, no title, with the column set, even when the Settings fee isn't set. Otherwise the withdrawal is created exactly as today (AC-19).
- **Only creation reads the option** (AC-20). Changing it or its end date, closing or reopening the contract, or changing its dates never touches an existing withdrawal. A later fee `update` keeps the column as history. A `Reversal` cancels as today.
- **Audit** (code review CR-10, security I1):
  - the `finance.withdrawal.register` record (`withdrawal_json` in `movement/apply.rs`) carries `waived_by_service_contract_id`;
  - contract `update` records `waives_withdrawal_fee` and `waives_withdrawal_fee_until` before and after, in its full snapshots.
- **Export.** `retiradas.csv` gains the column **appended at the end** (code review CR-10).
- **Lookup index:** `(company_id, partner_id, product_id) WHERE waives_withdrawal_fee AND deleted_at IS NULL` (no `closed_at` condition, #84 Q-6).
- **Tests:** a withdrawal after `delivery_until` and up to `waives_withdrawal_fee_until` is waived; one day after it is charged; a closed contract still waives inside its dates; a removed one doesn't; turning the waiver off or moving its date leaves existing withdrawals as they are.

## D7. Permissions, audit, events, export, purge

**Permissions** (S14, AC-24).
- `service_contract:create/read/update/delete` and `service_statement:create/read/delete` (`delete` = reverse). `contract:*` grants nothing here, and the reverse holds too.
- Link, unlink, close and attachments need `:update`. Suggestions need `:read`. Preview and confirm need `service_statement:create`.
- **Integration keys** follow `auth`'s default rules. Security confirmed no change is needed (security I2).
- **Assistant scopes** (security M3; #84 Q-4, decided 2026-11-25: as purchase and sale contracts). `"service_contract:read"` and `"service_statement:read"` are added to `READ_PERMISSIONS` in `backend/crates/auth/src/enterprise/value_objects/assistant_scope.rs`, beside `"contract:read"`; neither prefix goes into `NEVER_GRANTED`. So a `read` connection reaches the read operations with the member's permissions, a `full` one the writes of D9, and `app`'s test `every_read_permission_is_in_an_assistant_scope_or_never_granted` passes. **Owner: ADR 0033's S1-U** (#85), this wave's one owner of that file, which adds both with `camera:read` (code review M3, the Maestro's decision); #84's S1-A doesn't touch it, and is integrated after (or with) S1-U.

**Audit** (AC-23), each in the write's transaction:

| Action | Entity (id) | Notes |
|---|---|---|
| `finance.service_contract.register` / `.update` / `.close` / `.reopen` / `.remove` | `service_contract` | full contract with its lines; `update`, `close` and `reopen` before and after (who reopened is the record's actor, #84 Q-5); a no-op writes nothing |
| `finance.service_ticket_link.register` / `.remove` | `service_contract` (the contract's id) | one record per call, the ticket ids in `after` (code review CR-11) |
| `finance.service_statement.register` / `.reverse` | `service_statement` | the statement with its items and the title's id |
| `finance.service_contract_attachment.create` / `.remove` | `service_contract_attachment` | as `finance.contract_attachment.*` |
| `finance.category.register_defaults` | `category` | D5, only for rows inserted |

- `subject_ids`: the client.
- `personal_fields`: `/notes` on every record, `update` included, by the convention of `contract/update.rs` (code review CR-9), and an attachment's `/original_name`. The number and prices are not personal.

**Events.**
- None published.
- None newly consumed: `CompanyPurged` is already consumed, and its handler grows. `PartnerPurged` is **not consumed by `finance`** (`finance/docs/integration.md`), so service rows keep the partner id as history, like contracts; the audit anonymizes (code review CR-9).
- `inventory`'s movement event is handled as today, plus D6.

**Export** (AC-22). Stored data only, each table read in pages by keyset on its primary key (DBA):
- `contratos_de_servico.csv`;
- `linhas_dos_contratos_de_servico.csv`;
- `tickets_dos_contratos_de_servico.csv` (with `statement_id`);
- `medicoes.csv`;
- `itens_das_medicoes.csv`;
- `anexos_dos_contratos_de_servico.csv` and the files (D4);
- `retiradas.csv`, with the new column at the end.

**Purge** (code review CR-9, DBA DB-6, security L5).
- `CompanyPurged` deletes `finance/<company_id>/` first, as today.
- In `PURGE_ORDER` (`company_data_repository.rs`), the six tables come **after `DELETE FROM finance.withdrawals` and before categories**, in this order: `service_statement_items`, `service_ticket_links`, `service_statements`, `service_contract_attachments`, `service_lines`, `service_contracts`.
- No `UPDATE` of withdrawals: they are already deleted.
- `CompanyFinanceCounts` and the `finance.company_purged` after-counts include the six tables.

## D8. Routes (contract: the OpenAPI fragment)

Every route takes the `Actor`, checks the permission first, filters by `actor.company_id()`, and answers 404 for another company's or a removed contract or statement.

| Route | operationId | Permission |
|---|---|---|
| `POST /service-contracts` | `finance_service_contract_register` | `service_contract:create` |
| `GET /service-contracts` | `finance_service_contract_list` | `service_contract:read` |
| `GET /service-contracts/{id}` | `finance_service_contract_get` | `service_contract:read` |
| `PATCH /service-contracts/{id}` | `finance_service_contract_update` | `service_contract:update` |
| `POST /service-contracts/{id}/close` | `finance_service_contract_close` | `service_contract:update` |
| `POST /service-contracts/{id}/reopen` | `finance_service_contract_reopen` | `service_contract:update`; body `{ version }` (D13.7) |
| `DELETE /service-contracts/{id}` | `finance_service_contract_remove` | `service_contract:delete` |
| `GET /service-contracts/next-number` | `finance_service_contract_next_number` | `service_contract:create` (D4) |
| `GET /service-contracts/{id}/tickets` | `finance_service_ticket_link_list` | `service_contract:read`; paginated, ≤ 100; `billed=true\|false` (D13.3) |
| `POST /service-contracts/{id}/tickets` | `finance_service_ticket_link_register` | `service_contract:update` |
| `DELETE /service-contracts/{id}/tickets/{ticket_id}` | `finance_service_ticket_link_remove` | `service_contract:update` |
| `GET /service-contracts/{id}/ticket-suggestions` | `finance_service_contract_ticket_suggestions` | `service_contract:read`; cursor |
| `POST /service-contracts/{id}/attachments`, `GET …/{attachment_id}`, `GET …/{attachment_id}/preview`, `DELETE …/{attachment_id}` | `finance_service_contract_attachment_send` / `_file` / `_preview` / `_remove` | update / read / read / update |
| `POST /service-statements/preview` | `finance_service_statement_preview` | `service_statement:create` |
| `POST /service-statements` | `finance_service_statement_register` | `service_statement:create` |
| `GET /service-statements` | `finance_service_statement_list` | `service_statement:read` |
| `GET /service-statements/{id}` | `finance_service_statement_get` | `service_statement:read` |
| `POST /service-statements/{id}/reverse` | `finance_service_statement_reverse` | `service_statement:delete` |

**Error codes.** Texts come from `ux-ui-designer`, approved by the user.
- **422:**
  - per ticket, with `error.ticket_id`: `ticket_not_linkable`, `ticket_not_linked` (new), `ticket_already_linked`, `ticket_billed`, `ticket_without_moisture`, `ticket_moisture_ambiguous` (#84 Q-2 and Q-7, and a negative moisture, Delta 10);
  - `service_contract_billed`, `service_contract_in_use` (also the partner or product change of D1), `service_contract_closed`, `service_contract_open` (reopen of a contract not closed, D13.7), `statement_reversed` (new), `title_has_settlements`;
  - `invalid` with `field`.
- **409:** `statement_changed`, `service_contract_number_in_use`, `conflict`.

**Bounds:** `ticket_ids` is 1..500 on link, preview and confirm (code review CR-12).

## D9. The assistant (#84 Q-4, decided 2026-11-25)

Every operation needs a line in `backend/assistant-operations.txt`. `mcp` reads that same file through `include_str!` (`mcp/src/operations.rs`), so there is no second edit (code review CR-3).

**The user chose the purchase and sale contract rules** (`finance_contract_*` lines): reads open; register, update, close, reopen, remove, link, generate and reverse a statement as writes (preview and confirmation); removing a signed copy and unlinking a ticket as hard deletes; sending and downloading a signed copy closed. S1-A writes:

```
finance_service_contract_attachment_file    closed     -        -
finance_service_contract_attachment_preview closed     -        -
finance_service_contract_attachment_remove  write      physical Remover via assinada do contrato de serviço
finance_service_contract_attachment_send    closed     -        -
finance_service_contract_close              write      -        Encerrar contrato de serviço
finance_service_contract_get                read       -        Consultar contrato de serviço
finance_service_contract_list               read       -        Listar contratos de serviço
finance_service_contract_next_number        read       -        Consultar próximo número de contrato de serviço
finance_service_contract_register           write      -        Cadastrar contrato de serviço
finance_service_contract_remove             write      soft     Remover contrato de serviço
finance_service_contract_reopen             write      -        Reabrir contrato de serviço
finance_service_contract_ticket_suggestions read       -        Sugerir tickets do contrato de serviço
finance_service_contract_update             write      -        Atualizar contrato de serviço
finance_service_statement_get               read       -        Consultar medição
finance_service_statement_list              read       -        Listar medições
finance_service_statement_preview           read       -        Simular medição
finance_service_statement_register          write      -        Gerar medição
finance_service_statement_reverse           write      soft     Estornar medição
finance_service_ticket_link_list            read       -        Listar tickets do contrato de serviço
finance_service_ticket_link_register        write      -        Vincular tickets ao contrato de serviço
finance_service_ticket_link_remove          write      physical Desvincular ticket do contrato de serviço
```

S1-A also:
- adds `finance_service_contract_attachment_remove` and `finance_service_ticket_link_remove` to the hard-coded set in `the_removals_that_delete_the_row_are_exactly_the_ones_checked_in_the_code`;
- adds the two read permissions to the `read` scope (D7), not to `NEVER_GRANTED`.

Every write goes through the assistant's preview and confirmation, as any `write` line. **The previews show in pt-BR what matters** (security I1): `finance_service_contract_update` (and `_register`) shows "Isenta até" (`waives_withdrawal_fee_until`, dd/mm/aaaa) whenever the waiver is on or changes; `finance_service_statement_register` shows the statement's total in reais, the client and the number of tickets, before confirmation. The statement preview is a `read` (it writes nothing), as `finance_preview_titles` is.

## D10. Migrations outline (for the Database Architect)

New tables, one nullable column, and one widened `CHECK`. Nothing existing is narrowed, so no user approval is needed. Every migration starts with `SET LOCAL lock_timeout = '5s'` and has its down. **The downs of migrations 1 and 2 lock their tables and raise while any row exists** (DBA DB-9).

**1. `add_service_contracts`** (DBA DB-1, DB-2, DB-3)
- **`service_contracts`**:
  - columns `id`, `company_id`, `number`, `partner_id`, `product_id`, `harvest_id`, `estimated_quantity`, `billing_basis`, `payment_modality`, `payment_term_days`, `payment_due_on`, `delivery_from`, `delivery_until`, `waives_withdrawal_fee BOOLEAN NOT NULL DEFAULT false`, `waives_withdrawal_fee_until DATE` (D13.8), `notes`, `closed_at`, `version BIGINT NOT NULL DEFAULT 0`, `created_at`, `deleted_at`;
  - **`NOT NULL`** (DBA DB-4) on every required column: `company_id`, `number`, `partner_id`, `product_id`, `harvest_id`, `billing_basis`, `payment_modality`, `delivery_from`, `delivery_until`, `created_at` (and `waives_withdrawal_fee`, `version` above). Nullable: `estimated_quantity`, `payment_term_days`, `payment_due_on`, `waives_withdrawal_fee_until`, `notes`, `closed_at`, `deleted_at`. The same rule holds on every table of this migration;
  - **every `CHECK` is named** (DBA DB-4), `<table>_<rule>_check` (e.g. `service_contracts_waiver_check`), so a later migration can find and widen it by name, as `titles_origin_check`;
  - `UNIQUE (id, company_id)`;
  - `CHECK`s:
    - `billing_basis IN ('net_before_discounts', 'final_after_discounts')`;
    - `payment_modality IN ('term', 'on_delivery')`;
    - `payment_term_days >= 0`;
    - the payment check of `contracts_payment_check`, without `on_fixation`: `term` with exactly one of days or date, `on_delivery` with neither;
    - `delivery_until >= delivery_from`;
    - `service_contracts_waiver_check`: `waives_withdrawal_fee = (waives_withdrawal_fee_until IS NOT NULL)` (D13.8);
    - `service_contracts_waiver_start_check`: `waives_withdrawal_fee_until IS NULL OR waives_withdrawal_fee_until >= delivery_from` (D13.8);
    - `service_contracts_waiver_end_check`: `waives_withdrawal_fee_until IS NULL OR waives_withdrawal_fee_until <= (delivery_until + INTERVAL '1 year')::date` (#84 Q-9, D13.8; immutable, so valid in a `CHECK`);
    - `estimated_quantity > 0`;
    - `char_length(number) BETWEEN 1 AND 30`;
  - indexes:
    - unique `(company_id, lower(number)) WHERE deleted_at IS NULL`;
    - `(company_id, created_at DESC, id DESC) WHERE deleted_at IS NULL`;
    - `(company_id, partner_id)`;
    - the waiver's partial index, without `closed_at` (D6);
    - `service_contracts_open_client_idx` on `(company_id, partner_id, product_id) WHERE closed_at IS NULL AND deleted_at IS NULL`, for the receiving capacity's read (D14; DBA DB-2).
- **`service_lines`**:
  - `company_id NOT NULL`;
  - primary key `(service_contract_id, service_type)`;
  - foreign key `(service_contract_id, company_id)` → `service_contracts (id, company_id)`;
  - `CHECK`s:
    - `service_type IN ('cleaning', 'drying')`;
    - `pricing IN ('per_sack', 'per_ton', 'per_sack_per_moisture_point')`;
    - `price > 0`;
    - `base_moisture NUMERIC(6,3)` between 0 and 100, set iff `per_sack_per_moisture_point`, which is allowed only on `drying`.
- **`service_statements`**:
  - `UNIQUE (id, company_id)` and `UNIQUE (id, service_contract_id)`;
  - foreign key `(service_contract_id, company_id)` → contracts;
  - `category_id` foreign key → `finance.categories`;
  - `CHECK`s: `status IN ('confirmed', 'reversed')`, `(status = 'reversed') = (reversed_at IS NOT NULL)`, `total >= 0`;
  - indexes `(company_id, issued_on DESC, id DESC)` and `(service_contract_id)`.
- **`service_statement_items`**:
  - `company_id NOT NULL`;
  - primary key `(statement_id, ticket_id, service_type)`;
  - foreign key `(statement_id, company_id)` → `service_statements (id, company_id)`;
  - the line's `CHECK`s on the copied `service_type`, `pricing`, `price > 0`;
  - `base_moisture`, `measured_moisture NUMERIC(9,3)` and `moisture_points NUMERIC(9,3)` all set iff `per_sack_per_moisture_point`, with `moisture_points >= 0`;
  - `basis_weight_grams > 0`, `value >= 0`;
  - `scale_code TEXT NOT NULL` and `second_weighing_at TIMESTAMPTZ NOT NULL`, the ticket's, copied at confirm (D13.1, Delta 3);
  - index on `ticket_id`.
- **`service_ticket_links`**:
  - `company_id NOT NULL`;
  - `ticket_id` unique;
  - foreign key `(service_contract_id, company_id)` → contracts;
  - `statement_id` nullable, foreign key `(statement_id, service_contract_id)` → `service_statements (id, service_contract_id)` (`MATCH SIMPLE`: no check while `NULL`);
  - indexes: `(service_contract_id, created_at, id)`, partial `(service_contract_id, created_at, id) WHERE statement_id IS NULL`, and `(statement_id)`. They serve the links list's sort and its `billed` filter (DBA D3-2).
- **`service_contract_attachments`**:
  - `company_id NOT NULL`;
  - foreign key `(service_contract_id, company_id)` → contracts;
  - every `CHECK` of `contract_attachments`: kind and content type; `sha256` format; `size_bytes > 0`; removal pair; `original_name` 1..255; `removed_at IS NULL OR original_name IS NULL`;
  - index on `service_contract_id`;
  - unique `(service_contract_id, sha256) WHERE removed_at IS NULL`.

**2. `add_withdrawal_service_waiver`** (DBA DB-4): `ADD COLUMN waived_by_service_contract_id UUID` (nullable, no default, no backfill), and the foreign key `(waived_by_service_contract_id, company_id)` → `service_contracts (id, company_id)` **`NOT VALID`**. Both are catalog-only.

**3. `add_service_statement_title_origin`** (DBA DB-5): only `titles_origin_check` is widened, by content, exactly like `20261111190000`:
- read `pg_get_constraintdef`, accept only the current 12-value set, raise on anything else;
- rename the old constraint, add the new one with `'service_statement'` as `NOT VALID`, drop the old one;
- **the down** takes `LOCK … ACCESS EXCLUSIVE`, refuses while any `service_statement` title exists, and removes only its own value;
- `titles_partner_check` is **unchanged**: a service receivable has a partner, so its existing branch covers it (code review CR-12, DBA DB-5).

**4. `validate_service_contract_constraints`**, run outside busy hours:
- `VALIDATE CONSTRAINT titles_origin_check`;
- `VALIDATE` the withdrawals' foreign key;
- then, as its last statement, `CREATE INDEX withdrawals_waived_by_service_contract_idx ON finance.withdrawals (waived_by_service_contract_id) WHERE waived_by_service_contract_id IS NOT NULL`.
- **The order is fixed** (DBA re-check N3): both `VALIDATE`s first, then the index.
- **Condition** (DBA re-check): DevOps reports the row count of production's `finance.withdrawals` before S1-F's migrations are written. Above about 1 million rows, the index moves to its own migration: `-- no-transaction`, the single statement `CREATE INDEX CONCURRENTLY IF NOT EXISTS …`, with a down of `DROP INDEX CONCURRENTLY IF EXISTS …`.

**For the DBA, still:** whether the suggestion query on `weighing.tickets` (owner alias, product alias, posted, `(second_weighing_at, id)`) needs an index. If it does, `weighing`'s slice adds it with `CREATE INDEX CONCURRENTLY` in its own migration.

## D11. Porto Cereais (S6, AC-28)

- **Prepared, never applied without the user's "pode aplicar".** One read-only query, prepared in the delivery task, never in a migration, the code or the repository (security I3). It:
  - runs in `SET TRANSACTION READ ONLY`;
  - takes the company id as a literal;
  - returns ids, dates, weights, amounts and statuses only, with no names or documents;
  - covers Porto Cereais' linkable inbound soybean tickets of November 2026, and its November 2026 withdrawals that charged the fee, with the status, title and settlement.
- **Its output** stays out of the repository, `docs/delivery/` and agent reports. It goes to the user only.
- **Even the read-only run** waits for the user's go.
- **After the user registers the Porto contract with its price and says "pode aplicar":**
  - the tickets are linked through `POST /service-contracts/{id}/tickets`;
  - unpaid fees go through withdrawal `cancel`, or `update` to 0;
  - all through the use cases, audited;
  - paid ones are listed for the user to decide.
- No price appears in code, seed, migration or test fixture (S1; tests use example values).

## D12. Slices and file ownership

Backend, UX and the frontend's MSW start in parallel. One writer per file. `backend-qa` and Code Review run on each backend merge, QA [Security] on the whole. **S1-W and S1-K are integrated** on `port/cameras-service-contracts` (73046e4f). Every open question that blocked a slice is answered (Delta 6): S1-N is folded into S1-F, and D13.7 and D13.8 are built there.

| Slice | Owner | Depends on | Files |
|---|---|---|---|
| S0 | product-owner | this ADR | the doc changes in "Notes for the PO"; the user's answers into the docs |
| DBA | Database Architect | this ADR | review of D10 with Delta 6 (`waives_withdrawal_fee_until`, its `CHECK`s, the waiver index without `closed_at`) and D14's query |
| UX | ux-ui-designer | S0 | `frontend/docs/design/**` (AC-27, the codes' texts, `service_contract_open`, "Isenta até", "Reabrir contrato", the capacity's help text) |
| S1-W | backend-dev A (`Owns: weighing`) | — | **integrated** |
| S1-K | backend-dev B (`Owns: finance`) | — | **integrated** |
| S1-F | backend-dev B (`Owns: finance`) | DBA (re-check of Delta 6) | `backend/crates/finance/**` except `docs/`: D1; D3 ports (`TicketDirectory` methods); D4 (number with its sequence, `register` without number, `next-number`, `label`; attachments as third parent, `BODY_LIMIT`); D5; D6 (waiver with its own end date); D7 (audit, export, purge); D8 routes in `service_contracts_router`, reopen included; D10 migrations 1–4 (with `waives_withdrawal_fee_until` in 1); D13.1–D13.10; tests first |
| S1-A | backend-dev C (Integration) | S1-F (works on its branch, merged into its worktree); #85's S1-U for the scope | `backend/app/**` (`WeighingTicketDirectory` for the two weighing queries, the mount through `company_kind::serving(…, SERVICE_COMPANY_KINDS)`, the permission catalog, `timeout.rs` and `upload_limit.rs` with tests, `app/docs/middleware.md`) (not `assistant_scope.rs`: #85's S1-U adds the two read permissions, D7, code review M3), `openapi.json`, `assistant-operations.txt` (D9's lines as written, with the removals test set), `crates/data_export/docs/contents-and-format.md` |
| S1-C | backend-dev B, after S1-F | S1-F's QA-approved revision (branched from it; any later S1-F fix is merged into S1-C before S1-C's review, code review L5) | `backend/crates/finance/src/application/usecases/receiving_capacity.rs`, `backend/crates/finance/src/infra/http/receiving_capacity.rs` (the `service_clients` field), the `open_client_products` read in the service-contract repository trait, its Postgres implementation and its fake (D14); and `backend/openapi.json` once S1-F + S1-A are integrated (S1-A owns it until then) |
| DevOps | DevOps | S1-A | the reverse proxy's upload body-timeout and min-rate rule for `/service-contracts/*/attachments` (D4); DevOps reports production's `finance.withdrawals` row count before S1-F writes migration 4 (D10) |
| S2-FE | frontend-dev | UX; MSW from the fragment at once; S1-A for the real API | `frontend/**` |
| S6 | backend-dev (read-only query), then the user | deployed, the user's go and "pode aplicar" | none in the repository |

**S1-F and S1-A integrate together** (code review CR-6). S1-F's port methods and routes don't build or pass `app`'s tests (the adapter, the `openapi.json` snapshot, the operations coverage, `NEVER_GRANTED`) without S1-A. So S1-A works on S1-F's branch, merged into its worktree, and DevOps integrates them as one merge after `backend-qa` and Code Review pass on both.

**Note for UX and the frontend** (code review re-check N6): any link, unlink, confirm, reverse, update, close or reopen bumps the contract's `version`. An open form (`PATCH`) or a preview read before it gets 409 (`conflict` or `statement_changed`) on submit. Plan a message that reloads the contract or redoes the preview and lets the user retry, as on other versioned screens.

**S1-C** touches no file of S1-A until its last step (regenerating `openapi.json` on top of the S1-F + S1-A merge), so it runs in parallel with S1-A once S1-F is QA-approved (it branches from that revision; later S1-F fixes are merged into it before its review, code review L5), gets its own `backend-qa` and Code Review, and is integrated right after the S1-F + S1-A merge.

**Order:** accepted ADR → in parallel S0, DBA re-check, UX → S1-F → in parallel S1-A (with S1-F) and S1-C → backend-qa + Code Review → integrate S1-F + S1-A, then S1-C → S2-FE → frontend-qa → QA [Security] on the whole → release → S6.

## D13. Read additions for the screens (Delta 3)

These come from the designer's list (6420ed3e, `service-contract-messages.md` §4–§5). Each says whether it changes something the reviewers approved; those marked **re-check** need it.

**D13.1 Tickets named by their scale code** (blocking). **Re-check: Code Review, QA [Security], Database Architect.**
- `StatementItem` carries `scale_code` and `second_weighing_at`. They are **copied into `service_statement_items` at confirm**, two new `NOT NULL` columns of a new table (D10). They are not read live, so a statement keeps naming a ticket that `weighing` later removed (S10).
- The export `itens_das_medicoes.csv` gains both. The audit's `finance.service_statement.register` snapshot of the items gains them too; neither is personal data.
- **Preview flags** carry `scale_code` and `second_weighing_at` from `service_tickets` **only for tickets returned by step 1 and linked to this contract**, so a linked ticket that has since become unbillable is still named (code review Delta 4 nit). Linked tickets are the client's and of the product by construction (step 3 was checked at link time, and D1 refuses a partner or product change while links exist). Steps 2–3 are where these fields can appear (code review D3 re-check N2).
- **Every other id gets `null` for both**: another company's, removed (the company's own included), nonexistent, and a company ticket not linked to this contract (`ticket_not_linked`). So the preview shows no ticket data beyond what security I4 accepted, and the bodies of step 1 stay identical (security L1).
- **The L1 test** covers another company's ticket (linked or not), a nonexistent id, **and the company's own removed ticket**: same code, `null` fields, identical bodies (security D3 re-check).
- **Link and confirm 422s** keep only `ticket_id`. The screen names the ticket from the preview it already has.

**D13.2 Contract `get`'s `flagged_tickets`** carry `scale_code` (from the item's copy, D13.1) and `statement_id` (the link's). Read from `finance`'s own tables. No re-check.

**D13.3 `billed=true|false` on `GET /service-contracts/{id}/tickets`**: `statement_id IS NOT NULL` or `IS NULL`, served by the partial index of D10. No re-check.

**D13.4 A statement shows its receivable.** **Re-check: Code Review, QA [Security].**
- `Statement` reuses `TitleSummaryData` (`infra/http/common.rs`), as a withdrawal's answer does (code review D3 re-check N3):
  - its fields are `title_id`, `title_description`, `title_amount`, `title_status`, `title_overdue`, `title_next_due_on`, `title_installments_count` and `title_has_settlements`, all `null` without a title;
  - the statement adds `received_amount` (cents settled on the title; 0 without one).
- **The lookup is batched** (DBA D3-2): a list page reads its titles with one query, `origin = 'service_statement' AND origin_id = ANY($ids)`.
- **What changes:** `service_statement:read` now shows the receivable's status and settled amount without `title:read`. The withdrawal precedent already does this, and the contract's derived `received`/`open` (D5) already showed the same totals.

**D13.5 The contract list item names its partner, product and harvest.** **Re-check: Code Review.**
- `partner_name`, `product_name`, `harvest_name` beside the ids, and `lines[]` (already in the shape).
- Read through the existing ports `PartnerDirectory.names`, `ProductCatalog.find` and `HarvestCatalog.find`: one batched call each per page, as other finance lists do. No new cross-module query or join, and no audit change.

**D13.6 The withdrawal names the waiving contract** (AC-20, design §5). **Re-check: Code Review, QA [Security].**
- Withdrawal `get` and `list` carry `waived_by_service_contract: { id, number } | null`, read from `finance`'s own table, a removed contract included (history).
- **It is `null` when the caller lacks `service_contract:read`**: it depends **only** on `actor.has("service_contract:read")`, with no check of the connection kind (code review L1). An assistant connection's actor already carries its scope ∩ the member's permissions, so with #84 Q-4 decided it sees the field exactly when that actor holds the permission. Tests: an actor with `withdrawal:read` only gets `null` (fee 0 and status shown); an actor with both gets `{ id, number }`. This mirrors how the withdrawal answer hides `partner_contract` (`withdrawal.rs`, around lines 104–127). The fee of 0 and the status still show (code review D3 re-check N1).
- The client's name is not added: the client is the withdrawal's producer, whose name the answer already has.
- **What changes:** nothing beyond `service_contract:read`. A caller with it sees the waiving contract's id and number. The screen shows "Isenta pelo contrato…" and "Ver o contrato" only when the field is set. A caller without the permission sees the fee of 0 and the status only.
- No audit change: `withdrawal_json` already carries the id (D6). `retiradas.csv` keeps only the id.
- The withdrawal routes are in `finance`'s main router (both company kinds). The field is always `null` for a farm, which can't have a service contract.

**D13.7 Reopen** (design #6). **Built in S1-F: #84 Q-5 (b), decided 2026-11-25.** Re-check: Code Review.
- `POST /service-contracts/{id}/reopen` with `{ version }` (`deny_unknown_fields`), owner or `service_contract:update`.
- **Check order:** the permission; the contract of the company, not removed (else 404); a stale `version`, 409 `conflict`; not closed, 422 `service_contract_open` (new; text by UX). Not idempotent, unlike partner contracts: a second click on a stale screen tells the user it is already open.
- **At commit:** `UPDATE … SET closed_at = NULL, version = version + 1 WHERE id = $id AND company_id = $co AND version = $v AND closed_at IS NOT NULL AND deleted_at IS NULL` (zero rows: re-read for 404, 409 or 422), then `finance.service_contract.reopen` (the contract before and after; the reopening user is the record's actor; the client in `subject_ids`; `/notes` personal).
- **What reopening allows:** everything an open contract allows, by the same rules: links and unlinks, statement previews and confirms (the tickets a reversed statement freed can be billed again), and `PATCH` of any field (still under `service_contract_billed` and `service_contract_in_use`). It changes nothing already written: statements, titles, links and withdrawals stay as they are. The waiver doesn't depend on open or closed (D6), so reopening doesn't change it.
- `close` after a reopen sets a new `closed_at`; the audit keeps every close and reopen.
- **Tests:** reopen of a closed contract answers 200 with `status: open` and a bumped `version`; of an open one 422 `service_contract_open`; stale `version` 409; another company's or removed 404; without the permission 403; after reopen, a reversed statement's tickets confirm again; the audit record carries the actor.

**D13.8 The waiver's own end date, "Isenta até"** (design #7). **Replaced by D15 (Delta 11): the column is dropped in release B (D15.8).** **Built in S1-F: #84 Q-6 (b), decided 2026-11-25.** Re-check: Code Review, QA [Security], Database Architect.
- Nullable column `waives_withdrawal_fee_until DATE` on `service_contracts`, **in migration 1** (D10): answered before release, while the table doesn't exist in production, so no backfill and no data change (code review D3 re-check N5, DBA D3-1).
- `CHECK`s: set iff `waives_withdrawal_fee`; `waives_withdrawal_fee_until >= delivery_from`. It may be before or after `delivery_until`.
- **Validated on the merged contract** (code review M2, DBA DB-1): `PATCH` applies the body over the stored contract first, then checks every waiver rule on the result (`waives_withdrawal_fee` on ⇔ a date; the date ≥ the resulting `delivery_from`); a violation is 422 `invalid` on `waives_withdrawal_fee_until`, never a `CHECK` violation and a 500. So a `PATCH` that moves only `delivery_from` past the stored "Isenta até" is 422 on `waives_withdrawal_fee_until`.
- **Required while the waiver is on; the screen proposes the period end** (spec AC-20). On `register` and `PATCH`, a result with `waives_withdrawal_fee = true` and no `waives_withdrawal_fee_until` (sent or stored) is 422 `invalid` on `waives_withdrawal_fee_until`; the screen fills it with `delivery_until` when the switch is turned on. Turning the waiver off clears it (`null`; a `PATCH` that turns it off may omit the date or send `null`); a date with the waiver off is 422 `invalid`. Once set, it is the waiver's own date: a later change of `delivery_until` doesn't move it (but may make it exceed the bound below, then 422).
- **At most one year after the period end (#84 Q-9 (c), decided 2026-11-25):** `waives_withdrawal_fee_until ≤ delivery_until + 1 year` (calendar year; from 29/02 it is 28/02 of the next year, as Postgres' `date + interval '1 year'` and chrono's `checked_add_months(Months::new(12))` both give). Checked on the merged contract like the other waiver rules: a violation is 422 `invalid` on `waives_withdrawal_fee_until` ("A isenção pode valer até 1 ano depois do fim do período do serviço.", text by UX), also when a `PATCH` only moves `delivery_until` earlier. Backed by `service_contracts_waiver_end_check` (D10).
- **Always visible (#84 Q-9 (c)):** the list and `get` answers carry `waives_withdrawal_fee_until` for every contract, closed ones included (already in the shape); the screens show "Isenta até {dd/mm/aaaa}" on the contract list and the contract, also when closed (UX).
- D6's lookup is `delivery_from ≤ withdrawn_on ≤ waives_withdrawal_fee_until`, with no `closed_at` condition; the partial index has no `closed_at` (D6, D10).
- On a closed contract (D1), `PATCH` accepts the switch and the date. With a `Confirmed` statement, both stay changeable, as `waives_withdrawal_fee` was.
- Audited in the contract's snapshots. `contratos_de_servico.csv` gains the column (appended at the end). The contract answers carry it (OpenAPI fragment).
- **Note for UX and the frontend:** turning the switch off sends `waives_withdrawal_fee: false` **and** `waives_withdrawal_fee_until: null`.
- **Tests:** the switch on without a date is 422; a date one day past `delivery_until` + 1 year is 422 `invalid` on `waives_withdrawal_fee_until`, the day itself is accepted (and from 29/02/2028 the limit is 28/02/2029); a `PATCH` moving only `delivery_until` so the stored date exceeds the bound is 422; `service_contracts_waiver_end_check` refuses a direct insert past the bound (and `service_contracts_waiver_check`, `service_contracts_waiver_start_check` their cases); a `PATCH` moving only `delivery_from` past the stored date is 422 `invalid` on `waives_withdrawal_fee_until` (code review M2); off clears it; a date with the switch off is 422; a date before `delivery_from` is 422; changing `delivery_until` keeps the stored date; the `CHECK`s hold under a direct insert; D6's tests.

**D13.9 `PATCH` on a closed contract** (designer's D-2): only `number` may change; any other field whose value changes is 422 `service_contract_closed`, and echoed unchanged fields are accepted (D1).
- **Test** (code review D3 re-check N4): on a closed contract, a `PATCH` that echoes every field unchanged and changes `number` answers 200. Changing any one other field is 422 `service_contract_closed` with that field.

**D13.10 The contract answer's `label`** "Contrato de prestação de serviço" (D4). No re-check beyond D4's.

**D-3, unlinking** (designer's D-3): one ticket per `DELETE` in v1, as D8 has it. A bulk unlink (1 to 500 ids, all or none, one audit record) is a later addition, only if the first month shows wrong links by the dozen. No change.

## D14. Receiving capacity leaves out service clients' balances (#84 Q-3, decided 2026-11-25)

The user changed Q-3 from the recommendation: grain under a service contract (Porto Cereais') is not grain the cerealista can buy, so counting it in "Grão de terceiros" inflates what the company must keep cash for and lowers "Você ainda pode receber". Re-check: Code Review; the DBA on the query.

**Where.** `finance`'s `ReceivingCapacityUseCase` (`application/usecases/receiving_capacity.rs`, rules in `docs/receiving-capacity.md`, the PO's). Service contracts are `finance`'s own tables, so no cross-module port: a `finance`-internal repository read.

**The rule** (as the PO wrote it in `docs/receiving-capacity.md`, Grão de terceiros, and spec AC-6a):
- A balance from `StockDirectory.grain_balances` is left out of `third_party` when the company has a service contract **not removed and not closed** whose `partner_id` is the balance's owner and whose `product_id` is the balance's product.
- The whole balance of that owner and product leaves, of **every harvest and sem safra** (as `third_party` sums them today), whatever the contract's `harvest_id` and period: the inventory balance can't tell service grain from grain of the same client and product that could be sold.
- A closed or removed contract excludes nothing: the client's balance counts again from the next read (computed on read, never stored). A reopen (D13.7) excludes it again.
- The client's other products count as today. A sócio or the company itself is already out (`is_house`); being also a service client changes nothing.
- The exclusion runs **before** the per-product sums, so a product whose only third-party grain is a service client's has no `third_party` entry and is **not** in `missing_board_prices` unless it has a `Pending` purchase.
- Nothing else of the figure changes: `cash`, receivables, payables, `pending_purchases_value`, terms. Service receivables (origin `service_statement`) stay out of `receivable_titles` (only `Sale` and `Fixation` count), as the doc's "Not counted" says of drying fees.

**The read** (served by `service_contracts_open_client_idx`, D10, DBA DB-2). `ServiceContractRepository::open_client_products(company_id) -> Vec<(Uuid /* partner_id */, Uuid /* product_id */)>`: `SELECT DISTINCT partner_id, product_id FROM finance.service_contracts WHERE company_id = $1 AND closed_at IS NULL AND deleted_at IS NULL`. Its own connection, like the use case's other reads (a report, no snapshot needed). The fake repository implements it. The use case builds a `HashSet<(partner_id, product_id)>` and skips matching balances next to the `is_house` check.

**Answer: the service clients left out are listed (#84 Q-3.1, decided 2026-11-25), as the sócios are.** An additive field of `GET /finance/reports/receiving-capacity`, beside `shareholders`; every other field is unchanged:
- `service_clients`: an array, always present (empty when none), one entry per (client, product) left out **with a balance above 0**: `partner_id`, `partner_name` (`string | null`), `product_id`, `product_name` (`string | null`), `quantity` (grams: the sum of the balances above 0 left out, every harvest and sem safra). Ordered by `product_name`, then `partner_name`, then ids. A client with an open contract and no balance isn't listed.
- **Read**: the excluded balances come from the same `grain_balances` pass (no new call); names through the existing ports, one batched call each: `ports.partners.names(actor.company_id(), ids)` (security I1; always the actor's company, as `shareholders()` does) and the product names the figure already reads. Names are shown under the same rule as `shareholders`: with `receiving_capacity:read` (which the route requires) or `partner:read`.
- **What it shows (security):** a caller with `receiving_capacity:read` learns which partners are service clients of which product and their sacas, without `service_contract:read`. Accepted by the user's answer (listed "as the sócios are"); no contract id, number or price is shown.
- **Use case:** `ReceivingCapacity` gains `service_clients: Vec<ServiceClientGrain>`; `infra/http/receiving_capacity.rs` gains `ServiceClientData` and the field in `ReceivingCapacityData`, with its `utoipa` schema; `openapi.json` is regenerated (S1-C, D12).
- The screen shows the list under "Grão de terceiros" (UX; e.g. "Grão de clientes de serviço (não conta)", each with client, product and sacas with 2 decimals).

**Tests** (in `receiving_capacity.rs`, beside the existing ones):
- a client with an open service contract of soja: his soja balance (two harvests and sem safra) leaves `third_party`, his milho balance stays, and `capacity` rises by that soja's value;
- the same contract closed, then removed: the balance counts again; reopened: out again;
- another company's open service contract for the same partner and product excludes nothing;
- a product whose only third-party grain is a service client's, with no lousa in effect: not in `missing_board_prices`, `capacity` answered;
- the same product with a `Pending` purchase and no lousa in effect: it **stays** in `missing_board_prices` (from the purchase), and `capacity` is `null` (code review L4);
- spec AC-18 of `receiving-capacity-panel.md`: in the doc's example, João as client of an open service contract of Soja: terceiros 1.200 sc × R$ 120,00 = R$ 144.000,00, capacity R$ 658.000,00; closed or removed, his 800 sc count again (code review L4);
- the same partner as sócio and service client: counted once out, no error;
- the doc's example with Pedro as a service client of soja: terceiros 800 sc × R$ 120,00 = R$ 96.000,00, capacity R$ 706.000,00;
- `ReceivingCapacityUseCase` writes nothing and reads the company's rows only (the existing isolation test, extended: another company's partner, product and open service contract add nothing to `third_party` exclusion or `service_clients`; security I1); no partner name appears in a log line or the `RequestHandled` record (names travel only in the answer body);
- `service_clients` (#84 Q-3.1): lists the client with product, name and the grams left out (two harvests and sem safra summed); empty with no open contract; a client with an open contract and no balance isn't listed; a closed contract's client isn't listed; ordered by product, then client; the HTTP answer serializes it (an `infra/http` test).

**Slice S1-C** (D12): `finance` (use case, repository read, HTTP shape) plus the regenerated `backend/openapi.json`, after S1-F (it needs the table and the repository) and after the S1-F + S1-A merge (it takes `openapi.json` from S1-A then).

## D15. Withdrawal fee waiver limited to the measured quantity (Delta 11, 2026-12-01)

**Replaces** D6, D13.8, the waiver parts of D1 (`PATCH` on a closed contract), D7 (audit of the switch), D9 (the "Isenta até" preview) and D10 (the waiver columns, `CHECK`s and index), and #84 S7, Q-6 and Q-9. **Sources** (`docs/delivery/decisions.md`, 2026-12-01): 10:31 "automatic withdrawal-fee waiver limited to the measured quantity"; 10:38 "Q-W1 to Q-W4"; 11:43 "Q-W5 to Q-W10 and pending-charge rules". Track **Full**. Storage withdrawals of other producers don't change.

**Decided:** every rule below. **Open:** D15.12 (the Settings term field; the alignment with ADR 0037). **Re-check:** Code Review on all of D15; QA [Security] on D15.3, D15.5 and D15.7; the Database Architect on D15.4, D15.6 and D15.9; the Software Architect of ADR 0037 (alarch) on D15.4's alignment.

### D15.1 The rule

- **No switch and no field.** A withdrawal (step 4 of `docs/stock-and-pricing.md`, created from `inventory`'s exit event) whose producer is a service contract's client and whose product is the contract's product is waived automatically, **only up to the waiver balance** of the client's eligible contracts. The rest pays the Settings fee like any producer's withdrawal. The client may also store grain of its own, so the waiver never covers everything the client withdraws.
- **Eligible contracts:** of the withdrawal's company, **not removed**, **open or closed**, `partner_id` = the producer, `product_id` = the product, and `delivery_from ≤ withdrawn_on ≤ delivery_until + 30 days`, **both ends included** (a period until 30/11 waives until 30/12 inclusive; 31/12 pays). `withdrawn_on` is the withdrawal's Brasília date. **The harvest is not compared:** client and product only (11:43 item 4).
- **Waiver balance of a contract** = `measured − waived`:
  - `measured`: the sum of the linked inbound tickets' **net dry and clean weight** (final weight, after moisture and impurity discounts), as recorded on each link (`measured_grams`, D15.4), billed or not. A statement is never waited for (Q-W1, Q-W4).
  - `waived`: the sum of the contract's **active** withdrawal allocations (D15.4). A canceled or reverted withdrawal ends its allocations, so its sacks **return to the balance** (11:43 item 1).
  - The withdrawal side is the same weight: `withdrawal.quantity` is what the exit took from the stock, and an exit takes its net weight with no discounts (`weighing/docs/stock.md`), i.e. dry and clean grain (Q-W4).
  - Grams internally, exact; shown in 60 kg sacks (`grams / 60 000`, 2 decimals).
- **FIFO with spill-over** (11:43 item 3): the eligible contracts are taken in `(created_at, id)` order; each with a balance above 0 covers `min(what is left of the withdrawal, its balance)`, then the next one, until the withdrawal is covered or the balances run out. A withdrawal may be covered by **several contracts**, one allocation each. What is left is the **charged quantity** and pays the fee.
- **One withdrawal** (Q-W2): never split. It records the waived quantity (the sum of its allocations), the charged quantity (`quantity − waived`), and the contracts that covered it (the allocations; `waived_by_service_contract_id` names the first, D15.4).
- **A statement never creates a fee**, and the waiver never touches a withdrawal of another producer or product.
- **Only creation computes a withdrawal's waiver.** Later changes to links, ticket weights, statements or the contract never recalculate an existing withdrawal (Q-W3). A drop of the balance below zero creates a **pending waiver charge** (D15.3); a later rise can cancel one automatically.

### D15.2 What lowers or raises `measured`

| Event | Effect on the link | Effect on charges (D15.3) |
|---|---|---|
| Link a ticket | new link, `measured_grams` = the ticket's final weight | **raises**: cancels the pending charges of this ticket on this contract, if relinked |
| Unlink a ticket (only unbilled links, D5) | the link is deleted | **lowers**: may create a charge |
| The ticket's weight corrected **down** (11:43 item 5), including the ticket reverted at the scale | `measured_grams` lowered (0 when reverted) | **lowers**: treated like an unlink |
| The ticket's weight corrected **up**, including reposted after a revert | `measured_grams` raised | **raises**: cancels its pending charges (11:43 "New") |
| A statement confirmed or reversed | none: a reversal clears the link's `statement_id` but keeps the link (D5) | none |
| A waived withdrawal canceled or reverted | none (its allocations end) | none: the balance rises, no automatic cancel (the user named only relink and upward correction) |

**How `finance` learns a weight correction.** A scale correction is a revert (`TicketStockReversalRequested` → `inventory` reverses the entry) and a repost (`TicketStockRequested` with the new final weight → a new entry). `finance` already consumes `inventory`'s `MovementRegistered` (`movement/apply.rs`); it adds two cases, `finance`-only code:
- an `Entry` of category grain whose `source_ticket_id` is a linked ticket: the link's `measured_grams` becomes the entry's positive delta for the contract's partner and product (0 when the owner or product no longer match the contract);
- a `Reversal` whose `reverses_id` is that ticket's entry movement: `measured_grams` becomes 0.
- The link keeps `entry_movement_id` (the entry movement it measured) to match the reversal; at link time it comes from the ticket summary (`service_tickets` gains `stock_movement_id`, additive in `weighing`, the same pattern as D3). The same event redelivered changes nothing (the inbox).
- So a correction is seen as "down to 0, then up to the new weight": the first step may create a charge, and the second cancels it and leaves a charge only for what is still uncovered (D15.3's rule). Repeated corrections never charge twice.
- A billed ticket corrected keeps its billed items (statements are history) and is flagged `changed_after_billing` as today; only the waiver balance follows the new weight.

### D15.3 Pending waiver charge (Q-W3, 11:43 items 5, 6 and "New")

**What it is.** A `ServiceWaiverCharge`, a new aggregate in `finance`: the fee owed on sacks that were waived and later stopped being measured. Created **pending**; finance **approves** it (a receivable is created) or **dismisses** it (with a written reason); the system **cancels** it when its cause is undone. It never changes a withdrawal.

**One rule creates charges, so nothing is charged twice.** After every write that lowers `measured` (D15.2), in its transaction:
- `uncovered(c) = max(0, waived(c) − measured(c))`;
- `accounted(c)` = the sum of the contract's charges that are `pending`, `approved` or `dismissed` (a dismissed portion was decided and is not charged again; a `cancelled` one is no longer accounted);
- if `uncovered − accounted > 0`, one new pending charge of that quantity, with the ticket as its cause. The write itself still succeeds: the charge is the warning, not a refusal.

**Automatic cancel** (11:43 "New"). When a ticket is **relinked to the same contract** or its weight is **corrected up** (D15.2), in that transaction: every **pending** charge of that contract caused by that ticket is set `cancelled`, with `cancel_reason` `ticket_relinked` or `ticket_weight_corrected_up`, `decided_at`, and `decided_by` = the user who relinked, or `NULL` for the system's event handler. Then the creation rule runs again, so a partial upward correction leaves one pending charge for the part still uncovered. Approved and dismissed charges are never touched.

**Fields** (`finance.service_waiver_charges`):
- `id`, `company_id`, `service_contract_id`, `partner_id`, `product_id` (copied from the contract);
- `ticket_id` and `cause` (`ticket_unlinked`, `ticket_weight_corrected_down`);
- `quantity` (grams > 0), `balance_before`, `balance_after` (grams; `balance_after < 0`), shown in the warning;
- `proposed_fee_per_sack`: the Settings drying and cleaning fee at creation, `NULL` when unset;
- `status`: `pending`, `approved`, `dismissed`, `cancelled`;
- on approval: `fee_per_sack`, `value`, `due_on`, `title_id`;
- on any decision: `decided_by` (`NULL` only for a system cancel), `decided_at`, `decision_note` (approve: optional; dismiss: **required**, 1..500 characters; personal like `/notes`), `cancel_reason` (cancel only);
- `version`, `created_at`, `created_by` (the user who unlinked, or `NULL` for the event handler).

**Approve** (`POST /service-waiver-charges/{id}/approve`, `withdrawal:update`, body `{ version, fee_per_sack, due_on, note? }`, `deny_unknown_fields`):
- `fee_per_sack` (≥ 0, `capped_money`): the screen proposes `proposed_fee_per_sack`, editable (11:43 item 6).
- `due_on`: the screen proposes **the approval date plus the Settings default term** (D15.12), editable; not before the approval date (else 422 `invalid` on `due_on`).
- Only `pending`; otherwise 422 `waiver_charge_decided`. Stale `version` 409 `conflict`. Another company's or nonexistent 404.
- `value = value_of(quantity, fee_per_sack)`. With `value > 0`, a receivable: the client; origin `ServiceWaiverCharge(id)` (new `TitleOrigin`); the system category of the withdrawal fee (`DryingCleaningFee`); described `Taxa de retirada sobre isenção excedida do contrato {number}`; one installment on `due_on`. With `value = 0`, approved with no title.
- The title is generated: title `remove` refuses it (`title_generated`), `update` changes what it changes on any generated title, `origin_status` is the charge's status. An approved charge isn't undone in v1; its title is corrected like any generated title.

**Dismiss** (`POST /service-waiver-charges/{id}/dismiss`, `withdrawal:update`, body `{ version, note }`): `note` required (1..500 characters, else 422 `invalid` on `note`); only `pending` (else 422 `waiver_charge_decided`). Nothing is charged.

**Reads** (`withdrawal:read`):
- `GET /service-waiver-charges?status=&service_contract_id=&partner_id=&page=&per_page=` (≤ 100), newest first, with the client's and product's names (batched ports, as D13.5) and the contract number (`null` without `service_contract:read`, as D13.6).
- `GET /service-waiver-charges/{id}`, with `TitleSummaryData` when approved (as D13.4).
- Contract `get` gains `pending_waiver_charges` (count).

**The warning.** The unlink's answer, and the link's answer for a relink, gain `waiver_charges: { created: [{ id, quantity, balance_after }], cancelled: [id] }`. A correction arrives through an event and has no answer: the contract screen shows a banner while any charge is pending, and finance has the list "Cobranças de isenção pendentes" (UX places it; the withdrawals screen is the natural home). No notification channel in v1.

**Permissions** (11:43 item 6): read `withdrawal:read`; approve and dismiss `withdrawal:update`. No new permission, no catalog or scope change. **Assistant:** `finance_service_waiver_charge_list` / `_get` `read`; `_approve` and `_dismiss` `write`; the previews in pt-BR show the client, the sacks, the fee, the value and the due date, or the reason for a dismissal.

**Audit:** `finance.service_waiver_charge.register` (actor: the user who unlinked, or the system; in the same transaction as the cause), `.approve`, `.dismiss`, `.cancel` (before/after; the reason). `subject_ids`: the client. `personal_fields`: `/decision_note`.

**Purge and export:** in `PURGE_ORDER` after withdrawals and before `service_ticket_links` and `service_contracts`; `CompanyFinanceCounts` includes it. Export `cobrancas_de_isencao.csv` (every column; keyset by `id`).

### D15.4 The withdrawal's allocations (aligned with ADR 0037)

The user asked for **one shared pattern** with the sale split across contracts (ADR 0037, `finance.sale_allocations`, `docs/adr/0037-sale-allocations.md` on `agent/alarch`, Proposed; first drafted as 0036). This table copies its shape, lifecycle and naming. It can't be the same physical table: the parents differ (`sales` / `withdrawals`) and so do the contracts (`contracts` / `service_contracts`), and a shared table would lose both foreign keys.

```sql
CREATE TABLE finance.withdrawal_allocations (
  id                  UUID PRIMARY KEY,
  company_id          UUID NOT NULL,
  withdrawal_id       UUID NOT NULL REFERENCES finance.withdrawals (id),
  service_contract_id UUID NOT NULL,
  quantity            BIGINT NOT NULL CONSTRAINT withdrawal_allocations_quantity_check CHECK (quantity > 0), -- grams
  created_at          TIMESTAMPTZ NOT NULL,
  created_by          UUID,                 -- NULL: created by the movement handler (system)
  ended_at            TIMESTAMPTZ,
  ended_by            UUID,
  end_reason          TEXT CONSTRAINT withdrawal_allocations_end_reason_check CHECK (end_reason IN ('withdrawal_undone')),
  CONSTRAINT withdrawal_allocations_end_check CHECK ((ended_at IS NULL) = (end_reason IS NULL)),
  CONSTRAINT withdrawal_allocations_contract_fkey FOREIGN KEY (service_contract_id, company_id)
    REFERENCES finance.service_contracts (id, company_id)
);
CREATE UNIQUE INDEX withdrawal_allocations_active_key
  ON finance.withdrawal_allocations (withdrawal_id, service_contract_id) WHERE ended_at IS NULL;
CREATE INDEX withdrawal_allocations_contract_idx
  ON finance.withdrawal_allocations (service_contract_id) WHERE ended_at IS NULL;
CREATE INDEX withdrawal_allocations_company_idx ON finance.withdrawal_allocations (company_id);
```

- **Same as ADR 0037 D1/D2:** a child of the parent aggregate, saved under `withdrawals.version`; grams; never deleted, only ended (`ended_at`, `ended_by`, `end_reason`); active = `ended_at IS NULL`; one active allocation per (parent, contract); `company_id` copied from the parent and filtered in every query; `Σ active quantity ≤ parent.quantity` checked by the domain; the remainder is answered, not stored (`unallocated_quantity` there, `charged_quantity` here).
- **Different, on purpose:**
  - the contract foreign key is composite with `company_id` (`service_contracts` has `UNIQUE (id, company_id)`; `contracts` doesn't, which is why ADR 0037 uses a simple one);
  - `end_reason` has one value: a withdrawal's allocations are fixed at creation (Q-W3), so there is no `replaced` or `corrected`, and no `correction_note`;
  - no items, titles or commissions hang on an allocation: the withdrawal keeps its one charge and title, valued on the charged quantity.
- **Ending:** a withdrawal `cancel` or a `Reversal` (`movement/apply.rs`) ends its active allocations (`withdrawal_undone`, `ended_by` = the actor, `NULL` for the system) in the same transaction (11:43 item 1).
- **The sum guard in the database:** if ADR 0037 keeps its deferred constraint trigger (`Σ active ≤ sales.quantity`), this table gets the same one on `withdrawals.quantity`, from the same function pattern; if the Database Architect drops it there, it is dropped here too (D15.12).
- **`finance.withdrawals.waived_by_service_contract_id`** (exists, D10 migration 2): kept, written once at creation as the **first** allocation's contract (the oldest in FIFO), `NULL` when nothing was waived. It is what the user named, and the screens' "Isenta pelo contrato…" shows it. Unlike ADR 0037's `sales.contract_id` mirror, it isn't dropped later: it never changes, because allocations never change. Invariant (domain, a test, D15.9's check): set ⇔ the withdrawal has allocations, and it equals the allocation of the oldest contract.
- **The withdrawal's waived quantity** = the sum of its allocations (ended ones included, so a canceled withdrawal still shows what it had waived); **charged quantity** = `quantity − waived`. Loaded with the withdrawal, not stored on `withdrawals`.
- **The value:**
  - fully waived: `Priced`, fee 0, value 0, no title, even without a Settings fee;
  - partly waived: the Settings fee, `value = value_of(charged_quantity, fee)`; without a Settings fee it waits `Pending`, its allocations already recorded;
  - a later fee `update` values only the charged quantity; a fully waived withdrawal stays at 0.
- **The link:** `finance.service_ticket_links` gains `measured_grams BIGINT NOT NULL` (`CHECK (measured_grams >= 0)`; 0 while the ticket is reverted) and `entry_movement_id UUID` (D15.2). Link still refuses a final weight ≤ 0 (`ticket_not_linkable`).

### D15.5 API changes (the OpenAPI fragment is updated with the code, by S3-A)

- **Service contract `register` and `PATCH`:** `waives_withdrawal_fee` and `waives_withdrawal_fee_until` are **removed**; sending either is **400 `bad_request`** (`deny_unknown_fields`; a test each). The frontend ships in the same release.
- **`PATCH` on a closed contract** changes only `number` (D1, D13.9). The waiver 422s of D13.8 are gone.
- **Service contract `get` and `list`:** both fields are removed.
- **Service contract `get`** gains, read-only, always present:
  - `withdrawal_fee_waiver: { measured_quantity, waived_quantity, remaining_quantity, valid_until }` (grams; `remaining_quantity = measured − waived` **may be negative**, shown as a warning; `valid_until = delivery_until + 30 days`, inclusive);
  - `pending_waiver_charges` (D15.3).
  - The screen shows "sacas medidas", "sacas retiradas com isenção", "sacas restantes" (texts by UX). Not in `list`.
- **Link and unlink** answer `waiver_charges` (D15.3).
- **Withdrawal `get` and `list`:**
  - `waived_by_service_contract: { id, number } | null` stays (D13.6);
  - new `waived_quantity`, `charged_quantity` (grams), shown with `withdrawal:read`;
  - new `allocations: [{ id, service_contract_id, number, quantity, ended_at }]`, FIFO order, `null` without `service_contract:read` (they name contracts, D13.6). The list reads them for its page in one batched query.
- **New routes** (D15.3), behind `company_kind::serving(…, SERVICE_COMPANY_KINDS)`: `GET /service-waiver-charges`, `GET …/{id}`, `POST …/{id}/approve`, `POST …/{id}/dismiss`.
- **Settings** gains the default term field (D15.12) in `GET` and `PATCH /finance/settings`.
- **New code:** 422 `waiver_charge_decided`.

### D15.6 Computing and guarding the balance

- **Never stored.** `measured(c) = SUM(measured_grams)` of `c`'s links; `waived(c) = SUM(quantity)` of `c`'s active allocations; both filtered by `company_id`, served by `withdrawal_allocations_contract_idx` and the links' contract index.
- **The use case** (`movement/apply.rs`, `exit`) reads `ServiceContractRepository::waiver_balances(company_id, partner_id, product_id, on)` (eligible contracts in FIFO order with their balances), and `Withdrawal::allocate(&balances)` (pure, unit-tested) builds the allocations by D15.1's FIFO; then the charged quantity is valued. This replaces `waiving(...)`.
- **One lock for every write that moves a balance** (two exits at once: the dispatcher's `claim` is `FOR UPDATE SKIP LOCKED` and two processes overlap during a deploy; or a link, unlink or correction between the read and the commit). In the unit of work's transaction:
  1. `SELECT id FROM finance.service_contracts WHERE company_id = $co AND partner_id = $p AND product_id = $pr AND deleted_at IS NULL ORDER BY created_at, id FOR UPDATE` (fixed order, no deadlock);
  2. recompute the balances inside the transaction and re-check the write: a withdrawal whose allocation exceeds a balance fails with a retryable error and rolls back, and the dispatcher retries the event (the inbox keeps it idempotent); a link, unlink or correction computes its charges (D15.3) from the recomputed values;
  3. write.
- Step 1 runs in the withdrawal's commit, the correction handler and the charge approval. Link and unlink already `UPDATE` the contract row (D5's CAS), which takes the same row lock, but they also run step 1 so that a client's other contracts are locked in the same order. A withdrawal or a correction doesn't bump `version`, so a contract form or a statement preview isn't made stale by them. (ADR 0037 bumps the touched contracts' `version` instead: its writes are a user's, and a contract `update` must see the new `delivered`. Here the writer is the system, and bumping would make the office's open forms fail on every withdrawal.)
- **Tests (Postgres):** two concurrent withdrawals over a balance that covers one; an unlink and a withdrawal at once; a correction and a withdrawal at once; no deadlock with two contracts.

### D15.7 Assistant, export, audit

- **Assistant.** Existing lines stay; their schemas follow `openapi.json`, so the removed fields leave the tools. D9's preview loses "Isenta até". Four new lines for D15.3. The read tools show the new fields under the same permissions as HTTP.
- **Export.**
  - `contratos_de_servico.csv`: `Isenta de taxa de retirada` and `Isenta até` stay in release A and are removed in release B with the columns (D15.9).
  - `retiradas.csv`: `Isenta pelo contrato de serviço` stays; `Quantidade isenta` and `Quantidade cobrada` (grams) are appended after it.
  - New `alocacoes_das_retiradas.csv` (every column of `withdrawal_allocations`; keyset by `id`), named like ADR 0037's sale allocations file if it adds one.
  - `tickets_dos_contratos_de_servico.csv` gains `Peso medido` at the end.
  - New `cobrancas_de_isencao.csv` (D15.3).
  - `backend/crates/data_export/docs/contents-and-format.md` by the integration task.
- **Audit.**
  - `finance.withdrawal.register` (`withdrawal_json`): adds `waived_quantity`, `charged_quantity` and `allocations` (`[{ service_contract_id, quantity }]`) beside `waived_by_service_contract_id`. `finance.withdrawal.update` and `.cancel` carry them before and after (cancel shows the allocations ended).
  - `finance.service_contract.*`: the snapshots lose the two waiver fields (old records keep them).
  - `finance.service_ticket_link.register` carries each ticket's `measured_grams`; a weight correction writes `finance.service_ticket_link.measure` (the system, the link before and after, the movement id).
  - D15.3's four actions.

### D15.8 Tests

- A statement confirm never creates a withdrawal, fee or title; a statement reversal changes no balance and creates no charge.
- Inside the balance and the window: fee 0, value 0, `Priced`, no title, one allocation, `charged_quantity = 0`.
- The excess pays: balance 100 sc, withdrawal 150 sc, fee R$ 2,00/sc → waived 100 sc, charged 50 sc, value R$ 100,00.
- Spill-over: contract A (older) 40 sc left, B 100 sc left, withdrawal 120 sc → allocations A 40, B 80, `waived_by_service_contract_id` = A, charged 0; with B at 50 sc → charged 30 sc.
- The window: `delivery_until` + 30 days waived, + 31 pays; a period until 30/11 waives on 30/12.
- Another harvest of the same client and product is waived; another product pays; the same product beyond the balances pays.
- The measured weight is the final weight (34.300 kg net with 857,5 kg of discounts measures 33.442.500 g).
- A canceled waived withdrawal ends its allocations and returns its sacks; a reversed one too.
- Charges: unlink to −20 sc creates 20 sc pending; a further unlink to −50 sc creates 30 sc; a downward correction (revert) creates one; the repost to the same weight cancels it (`ticket_weight_corrected_up`) and creates none; a repost to a lower weight cancels it and creates one for the part still uncovered; a dismissed portion is never charged again; a relink to the same contract cancels; a relink to another contract doesn't cancel the first contract's charge; approve with the proposed fee and term creates the receivable on `due_on`; `due_on` before today is 422; dismiss without a note is 422; a second decision 422 `waiver_charge_decided`; 403 without `withdrawal:update`; 404 for another company's.
- The 400s for the removed fields; `remaining_quantity` negative; isolation between companies in every sum; D15.6's concurrency tests.

### D15.9 Migrations (Database Architect view)

The user approved dropping `finance.service_contracts.waives_withdrawal_fee` and `waives_withdrawal_fee_until` (10:31 item 4; production that day: 1 service contract, waiver off, 0 withdrawals of its client). `production-data.md` forbids dropping in the release that stops using a column, and the previous version may still serve while `app` runs the migrations, reading both columns. So the drop is **two releases**.

**Release A (expand), with the code of D15:**

1. **`add_withdrawal_allocations`** (`SET LOCAL lock_timeout = '5s'`):
   - `CREATE TABLE finance.withdrawal_allocations` and its indexes (D15.4).
   - **Backfill** (non-production; production has no waived withdrawal): one active allocation `(gen_random_uuid(), company_id, id, waived_by_service_contract_id, quantity, created_at, NULL)` per withdrawal with `waived_by_service_contract_id IS NOT NULL` and status `pending`/`priced`, and an ended one (`withdrawal_undone`) for a canceled or reverted one (D6 waived the whole withdrawal: meaning kept). A `DO` block compares the counts and the quantity sums and raises when they differ.
   - `ALTER TABLE finance.service_ticket_links ADD COLUMN measured_grams BIGINT, ADD COLUMN entry_movement_id UUID`, filled from `weighing.tickets` (`final_weight_grams`, and `stock_movement_id` when posted, else `measured_grams` 0) by `ticket_id`, a one-off cross-schema read; a `DO` block raises if any link stays `NULL`; `ADD CONSTRAINT service_ticket_links_measured_grams_check CHECK (measured_grams >= 0) NOT VALID`.
   - `CREATE TABLE finance.service_waiver_charges` (D15.3): `UNIQUE (id, company_id)`; foreign keys `(service_contract_id, company_id)` → contracts, `title_id` → `finance.titles`; named `CHECK`s: `status IN ('pending', 'approved', 'dismissed', 'cancelled')`; `cause IN ('ticket_unlinked', 'ticket_weight_corrected_down')`; `quantity > 0`; `balance_after < 0`; `proposed_fee_per_sack IS NULL OR proposed_fee_per_sack >= 0`; `(status = 'pending') = (decided_at IS NULL)`; `decided_by IS NOT NULL OR status IN ('pending', 'cancelled')`; `(status = 'approved') = (fee_per_sack IS NOT NULL AND value IS NOT NULL AND due_on IS NOT NULL)`; `title_id IS NULL OR status = 'approved'`; `status <> 'dismissed' OR char_length(decision_note) BETWEEN 1 AND 500`; `(status = 'cancelled') = (cancel_reason IS NOT NULL)`, `cancel_reason IN ('ticket_relinked', 'ticket_weight_corrected_up')`; indexes `(company_id, created_at DESC, id DESC)`, `(service_contract_id, ticket_id) WHERE status = 'pending'`.
   - `ALTER TABLE finance.settings ADD COLUMN waiver_charge_business_days INTEGER CHECK (… BETWEEN 0 AND 365)` (nullable, catalog only; D15.12).
   - `CREATE INDEX service_contracts_client_product_idx ON finance.service_contracts (company_id, partner_id, product_id, created_at, id) WHERE deleted_at IS NULL` (tiny table).
   - **Old columns untouched.** Release A's code neither reads nor writes them; inserts leave their defaults (`false`, `NULL`), which every waiver `CHECK` accepts.
   - **Down:** `LOCK … ACCESS EXCLUSIVE`; raises while any charge exists or any withdrawal has allocations other than one of its whole quantity (the old model can't hold them); drops what the up added.
2. **`add_service_waiver_charge_title_origin`**: widens `titles_origin_check` with `'service_waiver_charge'` by content, like D10 migration 3 (accept only the current 13-value set; rename, add `NOT VALID`, drop the old one). If ADR 0037's `'sale_allocation'` lands first, the accepted set is 14 values: whichever migration runs second takes the other's value into its expected set (D15.12).
3. **`validate_service_waiver_constraints`**: `VALIDATE` `service_ticket_links_measured_grams_check` and `titles_origin_check`; then `ALTER COLUMN measured_grams SET NOT NULL`. Down: `DROP NOT NULL`.

**Release B (contract), its own task, after release A is in production and no previous version runs:**

4. **`drop_service_contract_waiver_columns`** (`SET LOCAL lock_timeout = '5s'`): `LOCK TABLE finance.service_contracts IN ACCESS EXCLUSIVE MODE`; a `DO` block that **raises when any row has `waives_withdrawal_fee` or a `waives_withdrawal_fee_until`** (then nothing changes and the user is asked); `DROP CONSTRAINT` the three waiver `CHECK`s; `DROP INDEX finance.service_contracts_waiver_idx`; `DROP COLUMN` both. The export columns go in the same release. **Down (development only):** the columns, `CHECK`s and index back, all off.
- Production rolls forward only. **Meaning:** no existing withdrawal's fee, value, status or waiving contract changes.

### D15.10 Slices

| Slice | Owner | Files |
|---|---|---|
| S0-W | product-owner (wfpo) | spec #84; `finance/docs/service-contracts.md`, `stock-and-pricing.md` step 4, `titles-and-settlements.md` (new origin), `board-price-and-settings.md` (new field) |
| UX-W | ux-ui-designer | remove "Taxa de retirada", "Mudar a isenção", "Isenta até"; the balance block; the withdrawal's waived and charged sacks and allocations; the link/unlink warning; the pending charges list, approve (fee, due date) and dismiss (reason) |
| S3-F1 | backend-dev (`Owns: finance`) | D15.1, D15.4, D15.6 (withdrawals and allocations), migration 1 without the charges table, migration 3 |
| S3-F2 | the same instance, after S3-F1 | D15.2 (measured, corrections), D15.3 (charges), the Settings field, migration 2 and the charges table |
| S3-W | backend-dev (`Owns: weighing`) | `stock_movement_id` in `find_service_tickets` (additive) |
| S3-A | backend-dev (Integration) | `WeighingTicketDirectory`, `openapi.json`, the fragment, `assistant-operations.txt` (four lines), `data_export/docs/contents-and-format.md` |
| S3-FE | frontend-dev | UX-W's screens; stop sending the two fields; the Settings field |
| S4-F | backend-dev, release B | migration 4 and the export columns |

Order: D15.12's answers → S0-W, UX-W, the DBA's re-check → S3-W and S3-F1 → S3-F2 → backend-qa + Code Review → S3-A → S3-FE → frontend-qa → QA [Security] → release A → S4-F → release B.

### D15.11 Risks

- **Linking discipline:** the balance exists only once tickets are linked; a client whose tickets aren't linked yet pays.
- **A correction is two events:** between the revert and the repost, a pending charge exists for a moment and is then cancelled; the audit shows both. A revert never followed by a repost leaves the charge pending, as it should.
- **Retries under contention:** a withdrawal losing the race is retried; many exits of one client in seconds could exhaust the retries (the existing failed-event alert covers it).
- **Charges nobody decides:** no deadline; the list and the contract banner are the only reminders.
- **Cross-schema backfill** of the links reads `weighing.tickets` from a `finance` migration (one-off; DBA to accept, else a one-off use case).
- **ADR 0037 is still Proposed:** if its allocation shape changes in review, D15.4 follows it (D15.12).
- **Two releases:** the old columns live one release longer, unread.

### D15.12 Still open

- **The Settings default term (for the user).** Settings has no default term for a receivable: `buyer_payment_business_days` and `producer_payment_business_days` exist, but they are documented as "only for the receiving capacity's terms" (`board-price-and-settings.md`). Needed: a new field. **Recommendation:** `waiver_charge_business_days` (0..365 business days, nullable, set on the Settings screen like the other two; the due date is the approval date plus those business days, by `add_business_days`; unset proposes the approval date itself). Alternative: reuse `buyer_payment_business_days`, which changes that field's meaning beyond the receiving capacity.
- **Alignment with ADR 0037 (for alarch and the DBA, not the user):** (1) the deferred sum trigger: kept or dropped in both; (2) the export file name pattern for allocations; (3) the order of the two `titles_origin_check` widenings (D15.9 migration 2); (4) any later change to `sale_allocations`' columns or lifecycle is mirrored here.

## Consequences

- (+) Trading figures can't see service contracts, except the receiving capacity's deliberate exclusion (D14). No existing table, `CHECK` or row changes, besides one widened origin `CHECK` and one nullable column.
- (+) "Billed once", the company of every child row, and a link's statement belonging to its contract are database facts. Every write on a contract is serialized by its version.
- (+) The third attachment parent pays down ADR 0019's duplication.
- (−) Two more `weighing` queries, and a second ticket shape in `finance`'s port.
- (−) The receiving capacity now reads `finance.service_contracts` (D14): a client's whole balance of the product leaves "Grão de terceiros" while his contract is open.
- **Reversibility:** new tables and a nullable column. Dropping them later is destructive and needs the user's approval.

## Answered 2026-11-25

The user answered #84 Q-1..Q-7 (record: `docs/delivery/decisions.md`, "User decisions (2026-11-25), ADR 0033 and ADR 0034 approved"). Folded above:

- **Q-1 (a)** the service contract's own number sequence per company and year (D4, built in S1-F).
- **Q-2** several moisture codes per scale kept; two marked discounts with a value make the ticket not billable on the drying line until fixed (D3).
- **Q-3 (changed from the recommendation)** the balances of clients with an open service contract are left out of the receiving capacity (D14, S1-C).
- **Q-4** the assistant follows the purchase and sale contract rules (D7, D9, D13.6).
- **Q-5 (b)** "Reabrir contrato", recording who reopened (D13.7).
- **Q-6 (b)** the waiver's own end date "Isenta até", starting equal to the period end, not tied to the contract being open (D6, D13.8, migration 1).
- **Q-7** a moisture above 100 makes the ticket not billable on the drying line, flagged for correction at the scale (D3). A negative moisture was added on 2026-11-26 (below).
- **Q-8** (not this ADR's) NFS-e is a backlog idea, high priority; the PO records it.

## Answered later on 2026-11-25

- **#84 Q-3.1** the receiving-capacity panel lists the service clients left out, with product and sacas, as it lists the sócios (D14, `service_clients`).
- **#84 Q-9 (c)** "Isenta até" at most 1 year after the end of the service period, and "Isenta até {data}" always visible on the list and the contract, also when closed (D13.8, D10).

Record: `docs/delivery/decisions.md`, "User decisions (2026-11-25), Funrural withholding competence …, #84 Q-3.1 and Q-9".

## Answered 2026-11-26

- **Negative moisture** (Delta 10): treated like a moisture above 100, `ticket_moisture_ambiguous`, not billable on the drying line, flagged for correction at the scale (D3). 0 and 100 accepted. Rejected: accepting it with the points floored to 0.

## Answered 2026-12-01

Record: `docs/delivery/decisions.md`, 2026-12-01 10:31, 10:38 and 11:43. Folded in D15:
- **Q-W1** measured = the inbound tickets linked to the contract; **Q-W2** one withdrawal, fee on the charged quantity, waived and charged quantity and the covering contract recorded; **Q-W3** no recalculation, a negative balance warns and creates a pending charge; **Q-W4** final (dry and clean) weight, 60 kg sacks, both sides.
- **11:43:** a canceled waived withdrawal returns its sacks; the window includes its last day; spill-over across contracts with ADR 0037's allocation pattern; the harvest isn't compared; a downward correction is an unlink, never charged twice; the charge's permissions, fee and due date editable at approval, dismissal with a written reason; automatic cancel on relink or upward correction.

## Questions for the user

- **Settings default term** (D15.12): a new field `waiver_charge_business_days` (recommended) or reuse `buyer_payment_business_days`.

## Notes for the PO (not questions for the user)

Doc changes Delta 1 needs (the PO owns these files; cdad0afb aligned them with the first version):

- **`finance/docs/service-contracts.md`:**
  - **Concurrency** (code review CR-2): replace "take `FOR UPDATE` on the contract's row" (Tables, items row) with the version CAS of D5. Every write on the contract bumps `version`. Unlink deletes only `WHERE statement_id IS NULL`.
  - **Audit:**
    - `/notes` only, not `/before/notes`, `/after/notes`;
    - the categories use `finance.category.register_defaults` (not `.seed`), only for rows inserted, and only when the company has no service contract row, removed ones included;
    - link records use entity `service_contract` with the contract's id;
    - the `finance.withdrawal.register` record carries `waived_by_service_contract_id`.
  - **Codes:**
    - add `ticket_not_linked` and `statement_reversed`;
    - add the error mapping of D5 (409 `statement_changed` only for a total or contract version change; otherwise 422 with `ticket_id`);
    - a basis weight ≤ 0 is `ticket_not_linkable`;
    - `ticket_changed_after_billing` is for billed tickets only;
    - a partner or product change with links is `service_contract_in_use`.
  - **Preview and confirm:** the preview returns `contract_version`, and confirm carries it. `ticket_ids` is at most 500. A period preview is capped at 500 with `truncated`.
  - **Suggestions:** cursor paging (`after`, `limit`, `next_cursor`), posted tickets filtered in `weighing`.
  - **Links list** paginated (≤ 100), with `changed_after_billing` per link. `get`'s `flagged_tickets` is bounded at 1 000 billed links, with `flagged_truncated`.
  - **`PATCH`:** `lines` replaces the whole set.
  - **Tables:**
    - `company_id` on lines, items and attachments, with the composite keys of D10;
    - `statement_id`'s foreign key is `(statement_id, service_contract_id)`;
    - add the attachments' `CHECK`s and indexes.
  - **Purge:** the six tables after withdrawals and before categories. Withdrawals are not updated.
  - **Export:** `retiradas.csv`'s new column is appended at the end.
- **`categories-and-report.md`:** `register_defaults`, `ON CONFLICT DO NOTHING`, and "first" meaning no service contract row at all (D5).
- **`weighing/docs/integration.md`:**
  - `search_service_tickets` takes `after` and `limit` and returns only `posted` tickets, replacing the 1 000-row cap;
  - both queries filter every joined table by `company_id`;
  - S1-W checks these rows, and the PO owns them.
- **Spec AC-12:** `ticket_moisture_ambiguous` for two marks (#84 Q-2), for a moisture above 100 (#84 Q-7) and for a negative moisture (Delta 10, 2026-11-26), all decided. The DBA raised the value's missing upper bound. **Delta 10:** `finance/docs/service-contracts.md` (Moisture, the 422 list) adds the negative value, and its provisional text for `ticket_moisture_ambiguous` ("o valor passa de 100%") should cover it, e.g. "o valor está fora de 0 a 100%" (texts by `ux-ui-designer`, approved by the user). **Delta 13 (b):** the text "o valor está fora de 0 a 100%" was approved by the user on 2026-11-27 and is no longer provisional.
- **AC-24 / authorization:** service permissions show ticket weights and moisture without `ticket:read`, same company (security I4).
- **AC-28:** the read-only query's rules of D11 (security I3).
- **Delta 3 (D13):**
  - `service-contracts.md`:
    - the items' copied `scale_code` and `second_weighing_at`;
    - `PATCH` on a closed contract changes only `number` (else `service_contract_closed`);
    - the links list's `billed` filter;
    - the statement's title fields;
    - the list's names.
  - `purchases-sales-withdrawals.md`: the withdrawal's answer carries `waived_by_service_contract { id, number }`. The withdrawal screen's texts are in design §5.
  - D13.7 (reopen, `service_contract_open`) and D13.8 (`waives_withdrawal_fee_until`) are decided (#84 Q-5, Q-6); the PO folded them on `agent/p8x-po` (b16a5ffa), with D14 (#84 Q-3, AC-6a). The ADR follows those docs: "Isenta até" required while the waiver is on (AC-20).
