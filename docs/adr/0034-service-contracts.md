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
- **Delta 11 (2026-12-01, D15; round 1 fixes folded):** the per-contract waiver switch (S7, #84 Q-6, Q-9) is replaced: a withdrawal of the client is waived automatically up to the final weight of the inbound tickets linked to the client's contracts, until `delivery_until` + 30 days inclusive, FIFO with spill-over across contracts in `finance.withdrawal_waiver_allocations` (the second use of ADR 0037 D0, the one shared allocation pattern); one withdrawal pays the fee on the charged quantity; a measured quantity that falls below the waived one creates `WaiverShortfallCharge`s that finance approves or dismisses; the two waiver columns are dropped in a second release (approved). Decisions of 10:31, 10:38 and 11:43. Q-W12..Q-W15 answered 2026-12-01 17:40 (Delta 12). **For ADR 0037:** D15.12. D15 replaces D6, D13.8 and the waiver parts of D1, D7, D9 and D10.
- **Delta 12 (2026-12-01, the user's answers of 17:40, `docs/delivery/decisions.md` B):** Q-W12..Q-W15 decided and folded into D15: Q-W12 a new Settings field "Prazo da cobrança de isenção" (`shortfall_charge_term_business_days`, business days 0..365, `add_business_days`; due = approval date + term, editable at approval) (D15.3, D15.5, D15.9); Q-W13 a reverted or removed linked ticket is a correction to 0 (D15.2); Q-W14 dismissed sacks are never charged again (D15.3); Q-W15 any fall of the uncovered quantity (a rise of measured, or a waived withdrawal canceled or reversed) cancels pending charges newest first, whatever the cause, and **reduces** the newest pending charge reached when the fall is smaller than it, recorded in `finance.waiver_shortfall_charge_reductions` with its cause (D15.3, D15.6, D15.7, D15.9). Nothing in D15 is pending now. **Re-check:** the Database Architect on D15.9 (the new table, columns and Settings column) and the Code Reviewer + QA [Security] on D15.3 (the reduction, its `version` and its audit).
- **Delta 13 (2026-12-01, review round 2 on `0b52b46b` and the PO's points):** Q-W15's "whatever the cause" written as decided: the leveling runs on **every** fall of the uncovered quantity, a waived withdrawal's cancel or reversal included (rev2 DBA M1, CR M1; causes `withdrawal_canceled`, `withdrawal_reversed`; D15.2, D15.3, D15.6, D15.9); the charge's Fields list aligned (CR L1); the cancel's ticket, withdrawal and movement on the charge (DBA L6); `NOT NULL` on the reductions table (CR L2); its index `(company_id, charge_id)` (DBA N2); the two `version`s told apart (DBA N1); the reductions' storage and export stated (PO).
- **Delta 14 (2026-12-02, aligned with S3-F1 and S3-F2 as built and approved on `agent/wv1` 92416bd7; Maestro decisions of 2026-12-02 03:57 and 07:12 on #84):** D15.9 the migrations as built (`20261202100000`, `100200`, `100300`, `100400`; `titles_origin_check` validated in its own migration), `LOCK TABLE` in the app's lock order at the top of the two migrations that create tables and columns, the `measured_grams` backfill counting a link's final weight only for an existing, not deleted ticket with a stock movement (`posted` or `reversal_requested`), else 0, a missing ticket 0, the charges' `partner_id` and `product_id` columns and the foreign-key indexes (DBA r2); D15.4 the company index `(company_id, withdrawal_id)` (as ADR 0037 D0, Delta 6); D15.1 a fully waived withdrawal keeps fee 0 when a fee is set later; D15.2 a link made before S3-W has no `entry_movement_id`, and its reversal is matched by the ticket; D15.10 new slice S3-F3 (the finance-side API), release A ships S3-F1..S3-F3, S3-A and S3-FE together, and its release notes.
- **Delta 15 (2026-12-02, #123, ADR 0039 D2; user Q-2 of 2026-12-02):** D15.1 gains the sócio exception: while Settings `shareholder_withdrawals_fee_free` is on, a withdrawal of a producer in `shareholder_ids` at its creation is exempt (`fee_exemption` = `shareholder`) **before** the waiver and takes no waiver allocation, so it never consumes a contract's remaining and never moves `waived(c)`. **Re-check:** Code Review on D15.1.
- **Delta 16 (2026-12-02, #84 S3-A; Maestro decision of 2026-12-02 12:33, LGPD, Security r4 and Code Review r4):** D15.3's assistant previews: the dismissal's reason never appears in the preview (lines, before or after) nor in logs, only in the apply envelope, whose body the API keeps only as a hash; the approve preview's pt-BR lines (client, sacks, fee, value, due date, the contract's number with `service_contract:read`); the dismiss preview's (client, sacks, value, the contract's number with `service_contract:read`, and that a reason was given, never its text), as built on `agent/wv1` 7b2de710. Approve and dismiss answer 403 "Neither the owner nor withdrawal:update". Rejected: echoing the reason in the structured preview.
- **Delta 17 (2026-12-30, EST-18 and EST-P4, the user's answers of 2026-12-29 and 2026-12-30):** D15.1, a withdrawal larger than the producer's balance is waived and charged only on what was his.
- **Delta 10 (2026-11-26, the user's answer on a negative moisture):** a **negative** measured moisture is treated like one above 100: `ticket_moisture_ambiguous`, not billable on the drying line, flagged for correction at the scale (D3). Exactly 0 and exactly 100 are accepted. Rejected: accepting it with the points floored to 0. **For `backend-dev`:** on `agent/s84f` the check is in `backend/crates/finance/src/…/tickets.rs` (around line 95), which today refuses two moisture discounts and a value above 100 on a `per_sack_per_moisture_point` line; it adds `< 0` to the same refusal, with tests for -0.001, 0, 100 and 100.001. **Re-check:** Code Review on D3.

**Spec:** `docs/product/features/service-contracts.md`, backlog **#84** (AC-1..AC-28, S1–S19, S5, S9.1, #84 Q-1..Q-4). **Rules:** `backend/crates/finance/docs/service-contracts.md` and the finance and weighing docs, aligned by the PO with the first version of this ADR in cdad0afb. "Notes for the PO" lists what Delta 1 changes again.
**User decisions applied:** S1–S19, S5 and S9.1 (2026-11-23/24), and #84 Q-1..Q-7 (2026-11-25; code review CR-13: the spec's numbering, so they don't clash with #85's Q-S1), recorded in `docs/delivery/decisions.md`. Q-3.1 and Q-9 (later 2026-11-25, Delta 8). None open.
**Base:** `build/first-round` (production lineage). **Related:** ADR 0011 (contracts totals), ADR 0013 (negative balances), ADR 0016 (attachments, D14 `original_name`), **ADR 0019** (partner contracts; Note 3, optimistic versions; **Note 4, the binding "third attachment parent" limit**), ADR 0004 (assistant classes).
**Contract fragment:** `docs/adr/0034-service-contracts.openapi.yaml`.

## Context

- A cerealista cleans and dries grain it doesn't own. The grain stays the client's balance in `inventory`. The company bills a fee per ticket at the client's negotiated prices. First case: Prado Cereais.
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

## D11. Prado Cereais (S6, AC-28)

- **Prepared, never applied without the user's "pode aplicar".** One read-only query, prepared in the delivery task, never in a migration, the code or the repository (security I3). It:
  - runs in `SET TRANSACTION READ ONLY`;
  - takes the company id as a literal;
  - returns ids, dates, weights, amounts and statuses only, with no names or documents;
  - covers Prado Cereais' linkable inbound soybean tickets of November 2026, and its November 2026 withdrawals that charged the fee, with the status, title and settlement.
- **Its output** stays out of the repository, `docs/delivery/` and agent reports. It goes to the user only.
- **Even the read-only run** waits for the user's go.
- **After the user registers the Prado contract with its price and says "pode aplicar":**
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

The user changed Q-3 from the recommendation: grain under a service contract (Prado Cereais') is not grain the cerealista can buy, so counting it in "Grão de terceiros" inflates what the company must keep cash for and lowers "Você ainda pode receber". Re-check: Code Review; the DBA on the query.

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

## D15. Withdrawal fee waiver limited to the measured quantity (Delta 11, 2026-12-01; round 1 fixes)

**Replaces** D6, D13.8, the waiver parts of D1 (`PATCH` on a closed contract), D7 (audit of the switch), D9 (the "Isenta até" preview) and D10 (the waiver columns, `CHECK`s and index), and #84 S7, Q-6 and Q-9. **Sources** (`docs/delivery/decisions.md`, 2026-12-01): 10:31 "automatic withdrawal-fee waiver limited to the measured quantity"; 10:38 "Q-W1 to Q-W4"; 11:43 "Q-W5 to Q-W10 and pending-charge rules". Track **Full**. Storage withdrawals of other producers don't change.

**One pattern.** The waiver's allocation is the second use of **ADR 0037 D0** (the shared allocation pattern, `docs/adr/0037-sale-allocations.md` on `agent/alarch`); D15 adds only what D0 leaves to each use. Names and rules match the module docs written by the PO (`backend/crates/finance/docs/service-contracts.md` on `agent/wfpo`: Withdrawal fee waiver, `WithdrawalWaiverAllocation`, `WaiverShortfallCharge`).

**Round 1 (2026-12-01):** the Database Architect's and the Code Reviewer + QA [Security]'s findings on D15 (@ `1329bc90`) are folded in, each marked "(rev DBA x)" or "(rev CR x)". What needs ADR 0037 is listed in D15.12; the business choices are in D15.13.

**Decided:** all of D15. Q-W12 (the term), Q-W13 (a reverted ticket), Q-W14 (a dismissed charge) and Q-W15 (the automatic cancel's reach, with the partial reduction) were answered on 2026-12-01 17:40 (Delta 12, D15.13). **Re-check:** the Database Architect and the Code Reviewer + QA [Security] on all of D15, and on Delta 12's changes.

### D15.1 The rule

- **No switch and no field.** A withdrawal (step 4 of `docs/stock-and-pricing.md`, created by the `System` from `inventory`'s exit event) whose producer is a service contract's client and whose product is the contract's product is waived automatically, **only up to the remaining** of the client's eligible contracts. The rest pays the Settings fee like any producer's withdrawal.
- **Eligible contracts:** of the withdrawal's company, **not removed**, **open or closed**, `partner_id` = the producer, `product_id` = the product, and `delivery_from ≤ withdrawn_on ≤ delivery_until + 30 days`, **both ends included** (until 30/11 waives until 30/12; 31/12 pays). `withdrawn_on` is the Brasília date. **The harvest is not compared** (client and product only).
- **Measured, waived, remaining** (Q-W1, Q-W4, Q-W5):
  - `measured(c)`: Σ of the linked inbound tickets' **final weight** (net, dry and clean: after moisture and impurity discounts), as recorded on each link (`measured_grams`, D15.2), billed or not. A statement is never waited for, and its confirm or reverse never changes it.
  - `waived(c)`: Σ `quantity` of the contract's **active** waiver allocations **whose withdrawal is `pending` or `priced`** (ADR 0037 D0 invariant 3). A canceled or reverted withdrawal doesn't end its allocations (history is kept); its status takes them out of the sum, so its sacks **return to the remaining**. (rev DBA B1, rev CR B1)
  - `remaining(c) = measured − waived`, **signed** (may be below 0).
  - The withdrawal side is the same weight: `withdrawal.quantity` is what the exit took from the stock, the net weight with no discounts (`weighing/docs/stock.md`).
  - Grams internally, exact; shown in 60 kg sacks (`grams / 60 000`, 2 decimals).
- **FIFO with spill-over:** the eligible contracts in `(created_at, id)` order, skipping those with `remaining ≤ 0`; each covers `min(its remaining, what is left of the withdrawal)`, one allocation each, `position` 1, 2, … in that order. What is left is the **charged quantity**. `(created_at, id)` is the FIFO order only; locks go by `id` (D15.6; rev DBA S2).
- **One withdrawal** (Q-W2): never split. It records the waived quantity (`waived_quantity`, a mirror of Σ of its allocations), the charged quantity (`quantity − waived_quantity`, derived), and the covering contracts (its allocations; `waived_by_service_contract_id` = position 1).
- **The value:** fully waived: `Priced`, `fee_per_sack` 0, value 0, no title, even without a Settings fee. Partly waived: the Settings fee, `value = value_of(charged_quantity, fee)`, with its receivable; without a Settings fee, `Pending` as today. A later fee `update` values only the charged quantity; a fully waived withdrawal stays at fee 0 and value 0, also when a Settings fee is set after it (Delta 14).
- **Grain the producer did not have** (Delta 17): the waiver and the fee use only the part of the withdrawal his balance covered (`withdrawals.covered_quantity`, nullable; empty means the whole quantity), so the charged quantity is `covered − waived`. The rest is grain he has to buy, and it pays no fee. None covered: `Priced`, fee 0, no title.
- **A statement never creates a fee**, and the waiver never touches a withdrawal of another producer or product.
- **Sócios first** (Delta 15, ADR 0039 D2, #123 Q-2): while Settings `shareholder_withdrawals_fee_free` is on, a withdrawal whose producer is in `shareholder_ids` when it is created is exempt as a sócio's before this rule runs: no allocation, `waived_quantity` 0, no `waived_by_service_contract_id`; its sacks never count in `waived(c)`, and its cancel or reversal runs no leveling. Every other withdrawal follows this section.
- **Never recalculated** (Q-W3): only creation writes a withdrawal's allocations, and they never change afterwards (no replace or correction for this use). A measured quantity that falls below the waived one creates **shortfall charges** (D15.3).

### D15.2 What changes `measured`

| Event | Effect on the link | Shortfall charges (D15.3) |
|---|---|---|
| Link a ticket | new link, `measured_grams` = the ticket's final weight | measured rises: automatic cancel or reduction (Q-W15 (b), cause `ticket_linked`) |
| Unlink a ticket (only unbilled links, D5) | the link is deleted | measured falls: `ticket_unlinked` |
| The linked ticket's weight corrected **down** at the scale | `measured_grams` lowered | measured falls: `ticket_corrected` |
| The linked ticket's weight corrected **up**, or reposted after a revert | `measured_grams` raised | measured rises: automatic cancel or reduction (cause `ticket_corrected_up`) |
| The linked ticket **reverted or removed** at the scale | a correction down to 0 (Q-W13 (a)): `measured_grams` = 0; the link stays (with its `entry_movement_id`), so a repost is an upward correction | measured falls: `ticket_corrected` |
| A statement confirmed or reversed | none (a reversal keeps the links, D5) | none |
| A waived withdrawal canceled or reverted | none | waived falls, so `uncovered` falls: the leveling cancels or reduces pending charges (Q-W15 (b), "whatever the cause"; cause `withdrawal_canceled` for a member's cancel, `withdrawal_reversed` for a stock reversal) |

**How `finance` learns a correction** (the PO's `docs/stock-and-pricing.md` step 6). A correction at the scale is a revert (`TicketStockReversalRequested` → `inventory` reverses the entry) and a repost (`TicketStockRequested` with the new final weight → a new entry). `finance` already consumes `inventory`'s `MovementRegistered` (`movement/apply.rs`) and adds, as the `System`:
- an `Entry` of category grain whose `source_ticket_id` is a linked ticket: the link's `measured_grams` becomes the entry's positive delta for the contract's partner and product (0 when they no longer match), and `entry_movement_id` the movement's id;
- a `Reversal` whose `reverses_id` is a link's `entry_movement_id`: the ticket is reverted (a removal of a posted ticket at the scale reaches `finance` the same way), and it is a correction down to 0 (Q-W13 (a), decided): `measured_grams` becomes 0, origin `ticket_corrected`. The repost that follows is an upward correction, so a revert-and-repost of the same weight leaves no pending charge (the charge it created is canceled, or reduced if the new weight is lower). A ticket removed and never reposted keeps a link of 0 until someone unlinks it; the unlink then changes nothing (measured does not fall again).
- `entry_movement_id` is known at link time from `find_service_tickets`, which gains `stock_movement_id` (additive in `weighing`, as D3). A redelivered event changes nothing (the inbox).
- **A link without `entry_movement_id`** (made before S3-W, or a ticket with no movement when linked; Delta 14): a `Reversal` is matched to the link by its ticket (`source_ticket_id`); when the link has `entry_movement_id`, the reversal counts only if its `reverses_id` equals it.
- **For `backend-dev` to confirm against the code:** that an inbound ticket's entry movement carries `source_ticket_id`, and that its reversal carries `reverses_id` = that entry.

### D15.3 `WaiverShortfallCharge` (Q-W3; 11:43 items 5, 6 and "New")

A new aggregate in `finance`, "Cobrança pendente por isenção excedida": the fee owed on sacks that left with the waiver beyond what is now measured. Created `Pending`; finance **approves** it (a receivable) or **dismisses** it (a written reason); the system **cancels** or **reduces** it automatically whenever `uncovered` falls (D15.3, Q-W15). It never changes a withdrawal. Fields and texts as the PO's `WaiverShortfallCharge` (wfpo); the table is `finance.waiver_shortfall_charges`. (rev DBA B1, rev CR B1)

**Fields:** `id`; `company_id`; `service_contract_id`; `partner_id`, `product_id` (copied); `quantity` (grams > 0, the current quantity, lowered by reductions); `original_quantity` (the quantity at creation, never changed; Delta 12); `origin` (`ticket_unlinked`, `ticket_corrected`); `ticket_id`; `fee_per_sack` (the Settings fee copied at creation, `NULL` when unset; approval may change it); `status` (`pending`, `approved`, `dismissed`, `canceled`; all but `pending` final); `due_on` (set on approval); `decided_by` (`NULL` for the `System`), `decided_at`; `reason` (required on dismiss, 1..500 characters trimmed, personal; on an automatic cancel the system's text for its `cancel_cause`, below); `title_id` (approved with a value > 0); `cancel_cause` (`ticket_linked`, `ticket_corrected_up`, `withdrawal_canceled`, `withdrawal_reversed`; set only on an automatic cancel, which is the only cancel); `cancel_ticket_id`, `cancel_withdrawal_id`, `cancel_movement_id` (what caused the cancel, as a reduction row records it; rev2 DBA L6); `created_by` (who unlinked; `NULL` for the `System`); `version` (bumped by every decision, cancel and reduction); `created_at`.

**Creation and automatic cancel or reduction ("leveling"), one function, run in the same transaction as every change of `measured(c)` **or of `waived(c)`** (D15.2: link, unlink, correction, and a waived withdrawal's cancel or reversal; Delta 12, the PO's reading of Q-W15's "whatever the cause"), after the locks of D15.6. A new withdrawal raises `waived` only within the remaining (`waived ≤ measured` before and after its allocation), so it never creates a charge and needs no leveling:**
- `uncovered(c) = max(0, waived(c) − measured(c))`;
- `covered(c)` = Σ `quantity` of the contract's charges `pending`, `approved` **and `dismissed`** (Q-W14, decided: dismissed sacks are never charged again); a pending charge counts at its current (possibly reduced) `quantity`;
- **measured fell:** if `uncovered > covered`, one new `pending` charge for the difference, with the event's origin and ticket. The unlink or correction itself still succeeds.
- **uncovered fell** (measured rose, or waived fell; Q-W15 (b), decided: whatever the cause): `excess = covered − uncovered`; while `excess > 0`, the contract's `pending` charges are taken **newest first** (`created_at DESC, id DESC`):
  - a charge whose `quantity ≤ excess` is **canceled** (`canceled`, `decided_at`, `decided_by` = the user who linked or canceled the withdrawal, `NULL` for the `System`; `reason` the system's text for the cause; `cancel_cause` the cause), and `excess` falls by its quantity;
  - a charge whose `quantity > excess` is **reduced**, not canceled: it stays `pending`, its `quantity` becomes `quantity − excess`, one row is written in `finance.waiver_shortfall_charge_reductions` (below), and `excess` becomes 0.
  - `approved` and `dismissed` charges are never touched, so `covered` may stay above `uncovered` (no refund in v1; the dismissed sacks stay handled).
  - The old rule (cancel the last charge whole, then create a new `pending` charge for the rest) is replaced by the reduction: a charge's identity, origin and ticket are kept.
- **The cause** of a cancel or reduction, from the event that lowered `uncovered`: `ticket_linked` (a link registered), `ticket_corrected_up` (an upward correction, a repost after a revert included), `withdrawal_canceled` (a member's `POST /withdrawals/{id}/cancel` of a waived withdrawal), `withdrawal_reversed` (the stock reversal of a waived withdrawal's movement, `Canceled` or `Reverted`). The system's texts (`reason` on a cancel, shown on a reduction) are the PO's; proposed: "Novo ticket vinculado ao contrato", "Peso do ticket corrigido para cima", "Retirada isenta cancelada", "Retirada isenta estornada". The ticket or the withdrawal that caused it is recorded with the cause.
- **A reduction** (`finance.waiver_shortfall_charge_reductions`): `id`, `company_id`, `charge_id`, `quantity_before`, `quantity_after` (`0 < after < before`), `cause`, `ticket_id` (the ticket, for `ticket_*` causes; `NULL` otherwise), `withdrawal_id` (the withdrawal, for `withdrawal_*` causes; `NULL` otherwise), `movement_id` (the entry for a correction, the reversal for `withdrawal_reversed`; `NULL` for a link or a member's cancel), `created_at`, `created_by` (the user who linked or canceled; `NULL` for the `System`). Written once, never changed. **Storage of the history:** this table only, one row per reduction; the charge holds only `original_quantity` and the current `quantity`. The charge keeps `original_quantity` (its quantity at creation, never changed) beside `quantity` (the current one), so `original_quantity − quantity` = Σ of its reductions (a domain invariant and a `DO` check in tests). A reduction bumps the charge's `version`, as a cancel does, so an approval or dismissal sent with the old `version` answers 409 `conflict` and the screen reloads the new quantity.
- `approved` and `dismissed` charges never change. Repeated corrections never charge the same sacks twice. A canceled charge is never reopened; a later fall creates a new charge.

**Approve** (`POST /waiver-shortfall-charges/{id}/approve`, owner or `withdrawal:update`, else 403 "Neither the owner nor withdrawal:update", body `{ version, fee_per_sack?, due_on? }`, `deny_unknown_fields`):
- `fee_per_sack`: required when the charge has none (else 422 `invalid`), otherwise optional; > 0, `capped_money`.
- `due_on`: proposed as `add_business_days(approval date in Brasília, shortfall_charge_term_business_days)` (Q-W12, decided; the existing function in `finance::enterprise::value_objects::payment_terms`, weekends and national holidays skipped), the approval date when the Settings field is unset or 0; editable at approval, not before the approval date in Brasília (else 422 `invalid`). The charge's `get` answers the proposal as `proposed_due_on`, for the approve dialog.
- Only `pending`, else 422 `shortfall_charge_decided`; stale `version` 409 `conflict`; another company's or nonexistent 404.
- The receivable's quantity is the charge's current `quantity` (after any reduction). One receivable from the client: origin `WaiverShortfallCharge(id)` (new `TitleOrigin`, stored `waiver_shortfall_charge`); system category `DryingCleaningFee`; described `Taxa de secagem e limpeza de {product}: isenção excedida em {dd/mm/aaaa}` (the approval date); one installment on `due_on`; value `quantity × fee_per_sack / 60 000` in `i128`, half up. A value of 0 creates no title. A generated title: `remove` refuses it (`title_generated`), `origin_status` is the charge's status. An approved charge isn't undone in v1.
- The approval takes D15.6's lock on the contract's client and product, so it can't race a leveling that would cancel it.

**Dismiss** (`POST /waiver-shortfall-charges/{id}/dismiss`, owner or `withdrawal:update`, else 403 "Neither the owner nor withdrawal:update", body `{ version, reason }`): `reason` required (blank: 422 `invalid` on `reason`); only `pending`, else 422 `shortfall_charge_decided`.

**Reads** (owner or `withdrawal:read`): `GET /waiver-shortfall-charges` (filters `status`, `service_contract_id`, `partner_id`; `created_at DESC, id DESC`; paged ≤ 100) and `/{id}`, with the contract number (`null` without `service_contract:read`, as D13.6), `partner_name`, `product_name`, the value, the origin, who created and decided, the reason, and the receivable's `TitleSummaryData` when approved, plus `original_quantity`, `cancel_cause`, `proposed_due_on` (pending only) and `reductions: [{ quantity_before, quantity_after, cause, ticket_id, ticket_scale_code, created_at, created_by_name }]` (by `created_at`; `get` only, the list carries `reduced: bool`).

**Warning:** ticket link remove answers `shortfall_charge` (the charge created, `null` when none); ticket link register answers `canceled_shortfall_charge_ids` (`[]` when none) and `reduced_shortfall_charges: [{ id, quantity_before, quantity_after, cause }]` (`[]` when none; an array as the designer asked, for symmetry with the canceled ids, though one leveling reduces at most one charge: only the last charge reached). The screen warns before an unlink with the ticket's final weight and the contract's `waiver_balance`. A correction comes through an event: the contract detail lists its pending charges.

**Audit:** `finance.waiver_shortfall_charge.register` / `.approve` / `.dismiss` / `.cancel` / `.reduce` (entity `waiver_shortfall_charge`; `.reduce` carries the charge before and after and the reduction row, with the cause and ticket; `.cancel` carries `cancel_cause`; before and after; `register`, `cancel` and `reduce` in the transaction that changed `measured`, the actor who linked or unlinked or the `System`; `approve` with the title's id). `subject_ids`: the client. `personal_fields`: `/reason`.

**Assistant:** `finance_waiver_shortfall_charge_list` / `_get` `read`; `_approve` and `_dismiss` `write` (Delta 16). The approve preview shows, in pt-BR lines, the client, the sacks, the fee, the value, the due date, and the contract's number when the member can read service contracts (`service_contract:read`). The dismiss preview shows the client, the sacks, the value, the contract's number under the same rule, and that a reason was given, never its text. **The dismissal's reason never appears in any part of the assistant's preview** (its lines, before or after) nor in logs: it is personal data (audit `personal_fields`: `/reason`); only the apply envelope carries the body, and the API keeps only its hash.

### D15.4 The withdrawal's allocations: `finance.withdrawal_waiver_allocations` (ADR 0037 D0)

D0's columns, indexes, invariants, shared value object (`allocation.rs`) and deferred sum trigger, with `withdrawal_id` (source) and `service_contract_id` (target). (rev DBA B1, rev CR B1)

```sql
CREATE TABLE finance.withdrawal_waiver_allocations (
  id                  UUID PRIMARY KEY,
  company_id          UUID NOT NULL,
  withdrawal_id       UUID NOT NULL,
  service_contract_id UUID NOT NULL,
  quantity            BIGINT NOT NULL,
  position            SMALLINT NOT NULL,
  created_at          TIMESTAMPTZ NOT NULL,
  created_by          UUID,
  ended_at            TIMESTAMPTZ,
  ended_by            UUID,
  end_reason          TEXT,
  correction_note     TEXT,
  CONSTRAINT withdrawal_waiver_allocations_withdrawal_fkey FOREIGN KEY (withdrawal_id, company_id)
    REFERENCES finance.withdrawals (id, company_id),
  CONSTRAINT withdrawal_waiver_allocations_contract_fkey FOREIGN KEY (service_contract_id, company_id)
    REFERENCES finance.service_contracts (id, company_id),
  CONSTRAINT withdrawal_waiver_allocations_quantity_check CHECK (quantity > 0),
  CONSTRAINT withdrawal_waiver_allocations_position_check CHECK (position > 0),
  CONSTRAINT withdrawal_waiver_allocations_end_reason_check CHECK (end_reason IN ('replaced', 'corrected')),
  CONSTRAINT withdrawal_waiver_allocations_end_check CHECK ((ended_at IS NULL) = (end_reason IS NULL)),
  CONSTRAINT withdrawal_waiver_allocations_note_check CHECK (correction_note IS NULL OR end_reason = 'corrected'),
  CONSTRAINT withdrawal_waiver_allocations_note_length_check CHECK (char_length(correction_note) <= 500),
  CONSTRAINT withdrawal_waiver_allocations_id_withdrawal_key UNIQUE (id, withdrawal_id)
);
CREATE UNIQUE INDEX withdrawal_waiver_allocations_active_key
  ON finance.withdrawal_waiver_allocations (withdrawal_id, service_contract_id) WHERE ended_at IS NULL;
CREATE UNIQUE INDEX withdrawal_waiver_allocations_position_key
  ON finance.withdrawal_waiver_allocations (withdrawal_id, position) WHERE ended_at IS NULL;
CREATE INDEX withdrawal_waiver_allocations_target_idx
  ON finance.withdrawal_waiver_allocations (service_contract_id) WHERE ended_at IS NULL;
CREATE INDEX withdrawal_waiver_allocations_company_idx
  ON finance.withdrawal_waiver_allocations (company_id, withdrawal_id);
CREATE CONSTRAINT TRIGGER withdrawal_waiver_allocations_within_source
  AFTER INSERT OR UPDATE OF quantity, ended_at ON finance.withdrawal_waiver_allocations
  DEFERRABLE INITIALLY DEFERRED FOR EACH ROW WHEN (NEW.ended_at IS NULL)
  EXECUTE FUNCTION finance.check_allocations_within_source('withdrawals', 'withdrawal_id', 'quantity');
```

- **Composite foreign keys with `company_id`** on both sides: `withdrawals_id_company_key` (since `20261108100000_add_partner_contracts`) and `service_contracts`' `UNIQUE (id, company_id)` already exist (rev DBA B1). D0's column table now says composite for every use (ADR 0037 @ 41ba8279; rev DBA S4, rev CR S4): resolved.
- **Named `CHECK`s and keys** exactly as D0's column table: `_quantity_check`, `_position_check`, `_end_reason_check`, `_end_check`, `_note_check`, `_note_length_check`, and D0's `UNIQUE (id, <source>_id)` (no child row references a waiver share today; it is there so the table is D0's) (DBA DB-4; rev DBA N4; ADR 0037 41ba8279).
- **The trigger** (kept in both uses, the DBA's answer to the old alignment item 1; rev DBA N3): D0's shared function, created once by whichever use is built first (`CREATE OR REPLACE`, the same body in both migrations). Its body builds the query with `format('%I.%I', …)` from `TG_ARGV`, is declared `SET search_path = pg_catalog, finance`, and is not `SECURITY DEFINER` (rev CR nit). It sits only on the allocation table by D0 invariant 7 (`withdrawals.quantity` is immutable; if it ever becomes writable, `withdrawals` gets the trigger too) (rev DBA N2, rev CR nit).
- **Not used by this use:** `end_reason` and `correction_note` stay `NULL` (allocations are written once, invariant 6's replace never runs), and `created_by` is `NULL` (the `System`). They exist so the table is D0's, unchanged.
- **Mirrors on `withdrawals`** (D0 invariant 5), written only by the aggregate from the shares, never read for a rule:
  - `waived_by_service_contract_id` (exists, D10 migration 2): the contract at position 1, `NULL` without allocations;
  - **new `waived_quantity BIGINT NOT NULL DEFAULT 0`**, `CHECK withdrawals_waived_quantity_check (waived_quantity BETWEEN 0 AND quantity)`: Σ of the active allocations (rev DBA B1).
  - Invariant (domain, repository test and D15.9's `DO` check): `waived_quantity > 0` ⇔ allocations exist ⇔ `waived_by_service_contract_id IS NOT NULL`.
- **The link:** `finance.service_ticket_links` gains `measured_grams BIGINT NOT NULL` (`CHECK service_ticket_links_measured_grams_check (measured_grams >= 0)`) and `entry_movement_id UUID` (D15.2). Link still refuses a final weight ≤ 0 (`ticket_not_linkable`).

### D15.5 API changes (the OpenAPI fragment is updated with the code, by S3-A)

- **Service contract `register` and `PATCH`:** `waives_withdrawal_fee` and `waives_withdrawal_fee_until` are **removed**; sending either is **400 `bad_request`** (`deny_unknown_fields`; a test each). The frontend ships in the same release.
- **`PATCH` on a closed contract** changes only `number` (D1, D13.9). D13.8's waiver 422s are gone.
- **Service contract `get` and `list`:** both fields are removed.
- **Service contract `get`** gains `waiver_balance: { measured_quantity, waived_quantity, remaining_quantity, until }` (grams, `remaining_quantity` signed; `until` = `delivery_until + 30 days`, included) and the contract's pending shortfall charges (count and list link). Not in `list`. (names as wfpo; rev CR B1)
- **Ticket link register / remove** answer `canceled_shortfall_charge_ids` / `shortfall_charge` (D15.3).
- **Withdrawal `get` and `list`:** `waived_by_service_contract: { id, number } | null` stays (D13.6); new `waived_quantity` and `charged_quantity` (grams, with `withdrawal:read`); new `waiver_allocations: [{ id, service_contract_id, number, quantity, position }]` by `position`, `null` without `service_contract:read` (they name contracts). The list reads them in one batched query.
- **New routes** (D15.3), behind `company_kind::serving(…, SERVICE_COMPANY_KINDS)`: `GET /waiver-shortfall-charges`, `GET …/{id}`, `POST …/{id}/approve`, `POST …/{id}/dismiss`.
- **New code:** 422 `shortfall_charge_decided`.
- **Settings** (Q-W12, decided): `GET` and `PATCH /finance/settings` gain `shortfall_charge_term_business_days` (`integer | null`, 0..365, else 422 `invalid` on the field; `null` clears it), label "Prazo da cobrança de isenção" (dias úteis). Owner only, as the other Settings fields. A change applies to the next approvals' proposal only; an approved charge's `due_on` never moves.
- **Charge reads:** `original_quantity`, `cancel_cause`, `proposed_due_on`, `reductions` (`get`: date, sacks before and after, cause, ticket, who, as the designer asked), `reduced` (list) (D15.3).
- **The Settings field's name** stays `shortfall_charge_term_business_days`, not the designer's `withdrawal_fee_term_business_days`: the term applies only to a waiver shortfall charge's due date; a withdrawal's own fee receivable stays due on the withdrawal's date (`docs/stock-and-pricing.md`, Titles), and a name with `withdrawal_fee` would read as a term for every withdrawal fee. The label "Prazo da cobrança de isenção" is unchanged.

### D15.6 Computing and guarding the remaining

- **Never stored.** `measured(c) = SUM(measured_grams)` of `c`'s links; `waived(c) = SUM(a.quantity) FROM finance.withdrawal_waiver_allocations a JOIN finance.withdrawals w ON w.id = a.withdrawal_id AND w.company_id = a.company_id WHERE a.company_id = $co AND a.service_contract_id = c AND a.ended_at IS NULL AND w.status IN ('pending', 'priced')` (rev DBA B1). Served by `withdrawal_waiver_allocations_target_idx` and the links' contract index.
- **The use case** (`movement/apply.rs`, `exit`) reads `ServiceContractRepository::waiver_balances(company_id, partner_id, product_id, on)` (eligible contracts in FIFO order with their remaining), builds the allocations with D0's `Allocations::replace` from an empty set (positions in FIFO order), and values the charged quantity. This replaces `waiving(...)`.
- **One lock step, first in every transaction that moves a remaining** (D0's concurrency: global order targets (by `id`) → source; the waiver uses D0's form (b), `FOR UPDATE` and the check recomputed after the lock; rev DBA S2):
  1. `SELECT id FROM finance.service_contracts WHERE company_id = $co AND partner_id = $p AND product_id = $pr AND deleted_at IS NULL ORDER BY id FOR UPDATE` — the client's contracts of the product, in `id` order;
  2. then the write's own steps: the contract's `version` CAS for a user write on the contract (link, unlink), the source rows (`withdrawals`, links, charges). A waived withdrawal's cancel or reversal takes step 1 (for its producer and product) **before** its `withdrawals` row, so it orders as the withdrawal's creation does; a withdrawal without allocations skips it;
  3. recompute inside the transaction: a withdrawal whose allocation exceeds a contract's remaining fails with a retryable error and rolls back (the inbox redelivers); a link, unlink, correction, or a waived withdrawal's cancel or reversal runs D15.3's leveling on the recomputed values; an approval or dismissal re-reads the charge's status and `version` (a reduction or cancel in between answers 409 `conflict`).
- **Step 1 comes before the CAS `UPDATE`** (rev CR S6): link and unlink used to update their contract (B) first; a withdrawal holding A and waiting for B, and an unlink holding B and waiting for A, would deadlock. With step 1 first, every path takes the same rows in the same order. The paths: the withdrawal's creation, a waived withdrawal's cancel (`CancelWithdrawalUseCase`) and reversal (`movement/apply.rs`, step 5), link, unlink, the correction handler, approve and dismiss.
- **No service contract `version` bump** by a withdrawal, a correction or a leveling (D0 leaves it per use); the **charge's own** `version` is bumped by a cancel or a reduction (D15.3) (rev2 DBA N1), so the office's open contract forms and statement previews aren't made stale by the system.
- **`40P01` and `40001`** from a commit that touches the waiver: a user write answers 409 `conflict`, a `System` write a retryable error, never 500 (D0's deadlock rule; rev DBA S1).
- **Tests (Postgres):** two concurrent withdrawals over a remaining that covers one; an unlink and a withdrawal at once, on two contracts, in both orders (no deadlock); a correction and a withdrawal at once; an approval and a leveling that would cancel the same charge.

### D15.7 Assistant, export, audit, purge

- **Assistant.** Existing lines stay; their schemas follow `openapi.json`, so the removed fields leave the tools. D9's preview loses "Isenta até". Four new lines (D15.3).
- **Export** (names as wfpo and D0's naming rule, rev DBA N7):
  - `contratos_de_servico.csv`: `Isenta de taxa de retirada` and `Isenta até` stay in release A and leave in release B with the columns (D15.9).
  - `retiradas.csv`: after `Isenta pelo contrato de serviço`, `quantidade_isenta_kg` and `quantidade_cobrada_kg` (PO's names; values in kg with 3 decimals from grams).
  - `alocacoes_de_isencao_das_retiradas.csv`: every column of `withdrawal_waiver_allocations`.
  - `cobrancas_de_isencao_excedida.csv`: every column of `waiver_shortfall_charges` (`original_quantity` and `cancel_cause` included), the status as `Pendente`, `Aprovada`, `Dispensada`, `Cancelada`.
  - `reducoes_das_cobrancas_de_isencao.csv`: every column of `waiver_shortfall_charge_reductions`, the cause in pt-BR (texts the PO's). The reductions are **not** repeated in `cobrancas_de_isencao_excedida.csv`, which carries each charge's `original_quantity` and current quantity; the reductions file joins by the charge's id (one row per reduction, so a charge reduced twice isn't flattened into one cell).
  - `configuracoes`: the Settings export (if it lists the fields) gains `prazo_cobranca_isencao_dias_uteis`.
  - `tickets_dos_contratos_de_servico.csv` gains `Peso medido` at the end.
  - Each read in pages by keyset on its primary key; `backend/crates/data_export/docs/contents-and-format.md` by the integration task.
- **Audit.** `finance.withdrawal.register` carries its allocations (contract, quantity, position), `waived_by_service_contract_id`, `waived_quantity` and `charged_quantity`; `.update` and `.cancel` before and after. `finance.service_contract.*` snapshots lose the two waiver fields (old records keep them). `finance.service_ticket_link.register` carries `measured_grams`; a correction writes `finance.service_ticket_link.measure` (the `System`, before and after, the movement id). D15.3's four actions.
- **Purge** (D0: after whatever references the share, before the source): `waiver_shortfall_charge_reductions` before `waiver_shortfall_charges`; `waiver_shortfall_charges` before `titles` (its foreign key `(title_id, company_id)` → `titles`) and before `withdrawals`; `withdrawal_waiver_allocations` before `withdrawals`; then `withdrawals`, then the six service tables as D7. (`CompanyFinanceCounts` includes all three.) The PO's order (wfpo) lists them after `withdrawals`, which the foreign keys refuse: **for the PO**, move `waiver_shortfall_charges` before `DELETE FROM finance.titles` and `withdrawal_waiver_allocations` before `DELETE FROM finance.withdrawals` (rev DBA r2 nit).

### D15.8 Tests

- A statement confirm or reversal creates no withdrawal, fee, title or charge.
- Inside the remaining and the window: fee 0, value 0, `Priced`, no title, one allocation at position 1, `waived_quantity = quantity`, `charged_quantity = 0`.
- The excess pays: remaining 100 sc, withdrawal 150 sc, fee R$ 2,00/sc → waived 100 sc, charged 50 sc, value R$ 100,00.
- Spill-over: A (older) 40 sc, B 100 sc, withdrawal 70 sc → A 40 (position 1), B 30 (position 2), fee 0, `waived_by_service_contract_id` = A; withdrawal 160 sc → charged 20 sc.
- Window: `delivery_until` + 30 days waived, + 31 pays; another harvest of the same client and product is waived; another product pays.
- The measured weight is the final weight (34.300 kg net with 857,5 kg of discounts measures 33.442.500 g).
- A canceled or reverted waived withdrawal keeps its allocations active and its sacks return to the remaining; an export still lists them.
- The deferred trigger refuses allocations whose active sum exceeds the withdrawal's quantity (a direct insert).
- Charges: unlink to −20 sc creates 20 sc `ticket_unlinked`; a further unlink to −50 sc creates 30 sc; a downward correction creates `ticket_corrected`; an upward correction, a relink or a new ticket linked cancels pending charges newest first (Q-W15 (b)); a waived withdrawal canceled by a member, and one reversed, cancel or reduce pending charges (causes `withdrawal_canceled`, `withdrawal_reversed`); a rise smaller than the newest pending charge reduces it (status `pending`, `quantity` lowered, `original_quantity` kept, one reduction row with cause and ticket, `version` bumped, an approve with the old `version` 409); a rise covering two charges and part of a third cancels two and reduces the third; approved and dismissed charges untouched; a dismissed charge's sacks are never charged again (Q-W14); a reverted ticket creates a `ticket_corrected` charge and its repost at the same weight cancels it, at a lower weight reduces it (Q-W13); `due_on` proposed with the Settings term over a weekend and a national holiday, unset = the approval date (Q-W12); Settings term 366 or −1 422; approve with and without `fee_per_sack`; `due_on` before today 422; dismiss without `reason` 422; a second decision 422 `shortfall_charge_decided`; 403 without `withdrawal:update`; 404 for another company's; no withdrawal changes.
- The 400s for the removed fields; `remaining_quantity` negative; isolation between companies in every sum; D15.6's concurrency tests.

### D15.9 Migrations (Database Architect view)

The user approved dropping `finance.service_contracts.waives_withdrawal_fee` and `waives_withdrawal_fee_until` (10:31 item 4; production that day: 1 service contract, waiver off, 0 withdrawals of its client). The previous version may still serve while `app` runs the migrations, reading both columns, so the drop is **two releases**.

**Release A (expand), with the code of D15** (as built on `agent/wv1` 92416bd7, Delta 14). Every migration starts with `SET LOCAL lock_timeout = '5s'`; the two that create tables and columns (1 and 3) take `LOCK TABLE … IN ACCESS EXCLUSIVE MODE` at the top, in the app's lock order (D15.6: service contracts first, then the rows that hang on them):

1. **`20261202100000_add_withdrawal_waiver_allocations`** (S3-F1): `LOCK TABLE finance.service_contracts, finance.withdrawals, finance.service_ticket_links`.
   - `CREATE OR REPLACE FUNCTION finance.check_allocations_within_source()` (D0's body, identical to ADR 0037's `20261201100000`; whichever runs second replaces it with the same text).
   - `CREATE TABLE finance.withdrawal_waiver_allocations`, its indexes and trigger (D15.4).
   - `ALTER TABLE finance.withdrawals ADD COLUMN waived_quantity BIGINT NOT NULL DEFAULT 0` (catalog only), `ADD CONSTRAINT withdrawals_waived_quantity_check … NOT VALID`.
   - **Backfill** (non-production; production has no waived withdrawal): for each withdrawal with `waived_by_service_contract_id IS NOT NULL`, one allocation `(gen_random_uuid(), company_id, id, waived_by_service_contract_id, quantity, position 1, created_at, NULL)`, **active whatever the withdrawal's status** (D0 invariant 3; rev DBA B1), and `waived_quantity = quantity` (D6 waived the whole withdrawal: meaning kept). A `DO` block compares the counts and the quantity sums of the withdrawals, the allocations and `waived_quantity`, checks D15.4's mirror invariant, and raises when they differ.
   - `ALTER TABLE finance.service_ticket_links ADD COLUMN measured_grams BIGINT, ADD COLUMN entry_movement_id UUID`; when `to_regclass('weighing.tickets') IS NOT NULL` (rev DBA N8; tests that migrate only `finance` skip it, and `weighing::migrate` runs before `finance::migrate` in `app/src/main.rs`), filled from `weighing.tickets` and `weighing.ticket_stock`: `measured_grams` = the ticket's `final_weight_grams` **only when the ticket exists, is not deleted and has a stock movement** (`posted`, or `reversal_requested`: it counts until the reversal is done, then Q-W13 applies), else 0; a link whose ticket is missing gets 0 instead of aborting the deploy (Maestro, 2026-12-02 03:57); `entry_movement_id` = the ticket's `stock_movement_id`. A `DO` block raises when Σ `measured_grams` differs from Σ final weight of the linked, not deleted tickets with a movement. Then `ADD CONSTRAINT service_ticket_links_measured_grams_check CHECK (measured_grams >= 0) NOT VALID`.
   - `CREATE INDEX service_contracts_client_product_idx ON finance.service_contracts (company_id, partner_id, product_id, id) WHERE deleted_at IS NULL` (tiny table), for D15.6's lock and the eligibility read.
   - **Old columns untouched.** Release A's code neither reads nor writes them; inserts leave their defaults (`false`, `NULL`), which every waiver `CHECK` accepts.
   - **Down:** `LOCK … ACCESS EXCLUSIVE` on the touched tables; raises while any withdrawal has allocations other than one of its whole quantity at position 1 (the old model can't hold them); drops what the up added (the function only if no other table's trigger uses it).
2. **`20261202100200_validate_waiver_constraints`** (S3-F1): `VALIDATE` `withdrawals_waived_quantity_check` and `service_ticket_links_measured_grams_check`; then `ALTER COLUMN measured_grams SET NOT NULL`. The `withdrawals` row-count condition of D10 migration 4 applies. Down: `DROP NOT NULL`.
3. **`20261202100300_add_waiver_shortfall_charges`** (S3-F2; rev DBA S6, rev CR S7): `LOCK TABLE finance.service_contracts, finance.withdrawals, finance.titles, finance.settings` (DBA r2 L1).
   - `CREATE TABLE finance.waiver_shortfall_charges` (D15.3): `partner_id UUID NOT NULL`, `product_id UUID NOT NULL` (copied from the contract), `ticket_id UUID NOT NULL`, `original_quantity BIGINT NOT NULL`, `cancel_cause TEXT`, `cancel_ticket_id UUID`, `cancel_withdrawal_id UUID`, `cancel_movement_id UUID` (Delta 12, Delta 13), `version BIGINT NOT NULL`; `UNIQUE (id, company_id)`; foreign keys `(service_contract_id, company_id)` → `service_contracts`, `(title_id, company_id)` → `titles` (`titles_id_company_key`), `(cancel_withdrawal_id, company_id)` → `withdrawals`; named `CHECK`s: `status IN ('pending', 'approved', 'dismissed', 'canceled')`; `origin IN ('ticket_unlinked', 'ticket_corrected')`; `quantity > 0`; `quantity <= original_quantity` (a reduced charge may later be approved, dismissed or canceled at its reduced quantity); `cancel_cause IN ('ticket_linked', 'ticket_corrected_up', 'withdrawal_canceled', 'withdrawal_reversed')` and `(cancel_cause IS NOT NULL) = (status = 'canceled')`; `status = 'canceled' OR num_nonnulls(cancel_ticket_id, cancel_withdrawal_id, cancel_movement_id) = 0`; `status <> 'canceled' OR num_nonnulls(cancel_ticket_id, cancel_withdrawal_id) = 1` (rev2 DBA L6); `fee_per_sack IS NULL OR fee_per_sack > 0`; `(status = 'pending') = (decided_at IS NULL)`; `status <> 'approved' OR (fee_per_sack IS NOT NULL AND due_on IS NOT NULL)`; `title_id IS NULL OR status = 'approved'`; `status NOT IN ('dismissed', 'canceled') OR char_length(reason) BETWEEN 1 AND 500`; indexes `(company_id, created_at DESC, id DESC)`, `(service_contract_id, created_at DESC, id DESC)` over **all** the contract's charges (not partial: the leveling's newest-first walk and the contract's list; DBA r2 nit), and the foreign-key indexes `(title_id) WHERE title_id IS NOT NULL` and `(cancel_withdrawal_id) WHERE cancel_withdrawal_id IS NOT NULL` (DBA r2 nit).
   - `CREATE TABLE finance.waiver_shortfall_charge_reductions` (Delta 12): `id UUID PRIMARY KEY`, `company_id UUID NOT NULL`, `charge_id UUID NOT NULL`, `quantity_before BIGINT NOT NULL`, `quantity_after BIGINT NOT NULL`, `cause TEXT NOT NULL`, `ticket_id UUID`, `withdrawal_id UUID`, `movement_id UUID`, `created_at TIMESTAMPTZ NOT NULL`, `created_by UUID` (rev2 CR L2); foreign keys `(charge_id, company_id)` → `waiver_shortfall_charges (id, company_id)` and `(withdrawal_id, company_id)` → `withdrawals (id, company_id)`; named `CHECK`s `_quantity_check (quantity_after > 0 AND quantity_after < quantity_before)`, `_cause_check (cause IN ('ticket_linked', 'ticket_corrected_up', 'withdrawal_canceled', 'withdrawal_reversed'))`; `_subject_check (num_nonnulls(ticket_id, withdrawal_id) = 1 AND (cause LIKE 'ticket_%') = (ticket_id IS NOT NULL))` (rev2 DBA M1); indexes `(charge_id, created_at)`, `(company_id, charge_id)` (purge and the export's pages; rev2 DBA N2) and the foreign-key index `(withdrawal_id) WHERE withdrawal_id IS NOT NULL` (DBA r2 nit). Insert only (no `UPDATE` or `DELETE` path but the purge).
   - `ALTER TABLE finance.settings ADD COLUMN shortfall_charge_term_business_days INTEGER` (nullable, catalog only) with `CHECK settings_shortfall_charge_term_check (shortfall_charge_term_business_days BETWEEN 0 AND 365)` (Q-W12, Delta 12). No backfill: unset = due on the approval date.
   - Widens `titles_origin_check` by content, as `20261111190000`: read `pg_get_constraintdef`; accept **the current set with or without ADR 0037's `'sale_allocation'`**, raise on anything else; rename the old constraint, `ADD` the new one (the read set plus `'waiver_shortfall_charge'`) `NOT VALID`, drop the old one. The down removes only `'waiver_shortfall_charge'`, refusing while such a title exists, and drops the two tables and the Settings column, refusing while any charge exists. So the two ADRs' migrations run in either order. `commissions_origin_check` is not touched by this use.
4. **`20261202100400_validate_waiver_charge_constraints`** (S3-F2): `VALIDATE CONSTRAINT titles_origin_check`, in its own migration after the widening (DBA L3 on S3-F1).

**Release B (contract), its own task, after release A is in production and no previous version runs:**

5. **`drop_service_contract_waiver_columns`** (`SET LOCAL lock_timeout = '5s'`): `LOCK TABLE finance.service_contracts IN ACCESS EXCLUSIVE MODE`; a `DO` block that **raises when any row has `waives_withdrawal_fee` or a `waives_withdrawal_fee_until`** (then nothing changes and the user is asked); `DROP CONSTRAINT` the three waiver `CHECK`s; `DROP INDEX finance.service_contracts_waiver_idx`; `DROP COLUMN` both. The export columns leave in the same release. **Down (development only):** the columns, `CHECK`s and index back, all off.
- Production rolls forward only. **Meaning:** no existing withdrawal's fee, value, status or waiving contract changes.

### D15.10 Slices

| Slice | Owner | Files |
|---|---|---|
| S0-W | product-owner (wfpo) | the module docs and spec #84, aligned with D15 (the purge order of D15.7; `canceled_shortfall_charge_ids`; Q-W15) |
| UX-W | ux-ui-designer | remove "Taxa de retirada", "Mudar a isenção", "Isenta até"; the waiver balance; the withdrawal's waived and charged sacks and allocations; the unlink warning; the pending charges, approve and dismiss |
| S3-F1 | backend-dev (`Owns: finance`) | D15.1, D15.4, D15.6 for withdrawals; migrations 1 and 2 (`20261202100000`, `20261202100200`). Uses D0's `allocation.rs` and trigger function if ADR 0037's B1 is merged, else builds them as D0 says (one owner at a time: whichever is built first) |
| S3-F2 | the same instance | D15.2, D15.3, the charges and reductions tables, the Settings column; migrations 3 and 4 (`20261202100300`, `20261202100400`) |
| S3-F3 | the same instance (`Owns: finance`) | the finance-side API of D15.5 and D15.7 (Delta 14): the Settings field `shortfall_charge_term_business_days` (`GET`, `PATCH`, audit); the charge routes (list, get, approve, dismiss); the link register and remove answer fields; the service contract API stops accepting and returning `waives_withdrawal_fee` and `waives_withdrawal_fee_until` (D15.5: `register` and `PATCH` answer 400 when either is sent, `get` and `list` drop them); the withdrawal reads gain `waived_quantity`, `charged_quantity` and `waiver_allocations` (D15.5); `entry_movement_id` written on link from `find_service_tickets`' `stock_movement_id`; the export of the three tables (`withdrawal_waiver_allocations`, `waiver_shortfall_charges`, `waiver_shortfall_charge_reductions`) |
| S3-W | backend-dev (`Owns: weighing`) | `stock_movement_id` in `find_service_tickets` |
| S3-A | backend-dev (Integration) | `WeighingTicketDirectory`, `openapi.json`, the fragment, `assistant-operations.txt` (four lines), `data_export/docs/contents-and-format.md` |
| S3-FE | frontend-dev | UX-W's screens; stop sending the two fields |
| S4-F | backend-dev, release B | migration 5 and the export columns |

Order: Q-W12..Q-W15 answered 2026-12-01 17:40 (Delta 12) → S0-W (the PO folds Delta 12 into the module docs: the reduction, `original_quantity`, the causes and their texts, the Settings field) → UX-W, re-checks → S3-W and S3-F1 → S3-F2 → backend-qa + Code Review → S3-F3 → S3-A → S3-FE → frontend-qa → QA [Security] → release A → S4-F → release B.

**Release A ships S3-F1, S3-F2, S3-F3, S3-A and S3-FE together** (Delta 14; Maestro, 2026-12-02 07:12): they stay on their branch, off `main`, until the whole release is approved, then merge once, so a partial #84 (allocations and charges without their API, the old waiver fields accepted with no effect) never reaches production through an unrelated deploy. **Release notes (DevOps):** the row count of production's `finance.withdrawals` before the release (D10's condition, for migration 2's `VALIDATE`); no instance overlap during the deploy (stop-then-start: a previous instance must not serve after migrations 1 to 4; CR L3, DBA L4).

### D15.11 Risks

- **Linking discipline:** the remaining exists only once tickets are linked; a client whose tickets aren't linked yet pays.
- **A correction is two events** (revert, then repost): between them a pending charge may exist for a moment and is then canceled or reduced (Q-W13 (a)); the audit shows both.
- **A reduced charge in an open dialog:** the reduction bumps the charge's `version`, so finance approving the old quantity gets 409 and sees the new one.
- **Retries under contention:** a withdrawal losing the race is retried; many exits of one client in seconds could exhaust the retries (the failed-event alert covers it).
- **Charges nobody decides:** no deadline; the contract detail and the list are the only reminders.
- **ADR 0037 is Proposed:** a change to D0 in its review is mirrored here (D15.12).
- **Two releases:** the old columns live one release longer, unread.

### D15.12 For the other architect (alarch, ADR 0037 D0)

Round 1's requests were folded in ADR 0037 at 41ba8279 (composite FKs, global lock order targets → source, `40P01`/`40001`, the trigger function, the export rule, the origin widening with or without the other value, `waived_quantity` in invariant 5), and D15 follows that D0. Still asked:

1. **Resolved by ADR 0037 @ 97cdfab5** (D0: "Whoever changes a target's capacity…"; rev DBA r2 nit). Was: **D0's concurrency, last sentence of "How a target is locked":** "Writes that change a target's capacity (contract quantity update, ticket unlink) update the target row and so wait for that lock" doesn't hold for the waiver, whose lock covers **all** the client's contracts of the product: an unlink that updates contract B first and then needs A deadlocks with a withdrawal holding A and waiting for B (rev CR S6). Requested wording: "Writes that change a target's capacity take the use's target lock step first, in `id` order, before their own `version` CAS on the target (for the waiver: ticket link, unlink and weight correction lock every contract of the client and product, D15.6)."
2. **The header reference** to this ADR: `wfarch` at this round's commit.

### D15.13 Questions for the user (decided 2026-12-01 17:40)

- **Q-W12, the default term** (the PO's Q-W12): Settings has no default term for a receivable (`buyer_payment_business_days` and `producer_payment_business_days` are used only by the receiving capacity). **Recommendation** (PO and Architect): a new optional Settings field in business days, 0 to 365, unset = due on the approval date, computed with `add_business_days`. Until answered, `due_on` is proposed as the approval date and is editable. **Decided:** as recommended, label "Prazo da cobrança de isenção"; due = approval date + term, editable at approval (D15.3, D15.5, D15.9).
- **Q-W13, a linked ticket reverted or removed at the scale** (not just corrected): (a) treat it as a correction down to 0 (a `ticket_corrected` charge if the remaining goes negative; a later repost is an upward correction that cancels it), or (b) ignore it until someone unlinks the ticket. **Recommendation: (a)**: the grain is no longer in the client's balance, and (b) would leave the remaining overstated with no warning. **Decided: (a)**, a reverted or deleted linked ticket = weight corrected to zero (D15.2).
- **Q-W14, a dismissed charge:** counted as handled, so a later shortfall charges only the new part and never the sacks already dismissed? **Recommendation: yes** (it is what "never double-charge" needs; otherwise every new event would re-raise the dismissed sacks). **Decided: yes**, dismissed sacks are never charged again (D15.3).
- **Q-W15, how far the automatic cancel reaches** (rev CR B1: the PO's leveling goes beyond the 11:43 wording): when `measured` rises, (a) cancel only the pending charges **of the same ticket** (relinked or corrected up), as the user wrote; or (b) cancel the contract's pending charges, newest first, up to the sacks covered again, **whatever ticket raised it** (the PO's leveling: linking a new ticket also clears them). **Recommendation: (b)**: the charge is about the contract's sacks, not the ticket's; under (a) a client who brings a new load of the same grain would keep a pending charge for sacks that are now measured, and finance would have to dismiss it by hand. Both run through the same function (D15.3); only its cancel scope changes. **Decided: (b)**, newest first whatever the cause, **plus**: when the drop is smaller than the newest pending charge, that charge is reduced, not canceled whole, recording the reduction and its cause (D15.3, D15.9).

## Consequences

- (+) Trading figures can't see service contracts, except the receiving capacity's deliberate exclusion (D14). No existing table, `CHECK` or row changes, besides the widened origin `CHECK` (`service_statement`, and D15's `waiver_shortfall_charge`), the nullable `finance.withdrawals.waived_by_service_contract_id`, and D15's columns: `finance.withdrawals.waived_quantity` (`BIGINT NOT NULL DEFAULT 0`, `CHECK` between 0 and `quantity`) and `finance.service_ticket_links.measured_grams` (`NOT NULL` after its backfill, `CHECK >= 0`) and `entry_movement_id` (D15.4, D15.9); and release B's approved drop of the two waiver columns.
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
- **17:40 (Delta 12):** Q-W12 Settings "Prazo da cobrança de isenção" in business days 0..365, due = approval + term, editable; Q-W13 a reverted or deleted linked ticket = weight corrected to 0; Q-W14 dismissed sacks never charged again; Q-W15 cancel pending charges newest first whatever the cause, reducing the newest one when the drop is smaller, with the reduction and its cause recorded.
- **11:43:** a canceled waived withdrawal returns its sacks; the window includes its last day; spill-over across contracts with ADR 0037's allocation pattern; the harvest isn't compared; a downward correction is an unlink, never charged twice; the charge's permissions, fee and due date editable at approval, dismissal with a written reason; automatic cancel on relink or upward correction.

## Questions for the user

None open. Delta 11's Q-W12..Q-W15 were answered on 2026-12-01 17:40 (Delta 12, "Answered 2026-12-01").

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
