# ADR 0034: Service contracts (cleaning and drying) in `finance`

**Status:** **proposed** (2026-11-24), for the user's approval.
- **Reviews approved:** Code Review, QA [Security] and the Database Architect approved Delta 1 (08c942a2). Their first-round findings are folded in Delta 1 (Code Review CR-1..CR-16, security M1..M3, L1..L6, I1..I4, DBA DB-1..DB-9), and their re-check notes in Delta 2 (marked "code review re-check N-n", "security re-check N-n", "DBA re-check"). Each fix is marked where it lands.
- **Delta 3 (2026-11-24, D13):** the read additions the screens need (design 6420ed3e, `frontend/docs/design/screens/finance/service-contract-messages.md` §4–§5). Items marked **re-check** in D13 change something the reviewers approved and need their re-check: Code Review on D13.1, D13.4, D13.5, D13.6 and D13.9; QA [Security] on D13.1, D13.4 and D13.6; the Database Architect on D13.1. The other items need none.
- **Delta 4 (2026-11-24):** the re-checks of Delta 3 (02b793c2): QA [Security] and the Database Architect approved; Code Review asked for N1..N6, folded here (marked "code review D3 re-check N-n"), with the DBA's optional D3-2 and a security test note. Code Review approved it; its one nit (D13.1's wording) is folded.
- **All reviews approved:** Code Review, QA [Security] and the Database Architect, through Delta 4.
- **Delta 5 (2026-11-25, wording only, no decision change):** after S1-W was built and approved, D3 states that only tickets and aliases carry `company_id` (the child tables are reached through the company-filtered ticket), and corrects the `final_weight_grams` note.
- **Pending only:** the user's answers to #84 Q-1..Q-7 ("Questions for the user").

**Spec:** `docs/product/features/service-contracts.md`, backlog **#84** (AC-1..AC-28, S1–S19, S5, S9.1, #84 Q-1..Q-4). **Rules:** `backend/crates/finance/docs/service-contracts.md` and the finance and weighing docs, aligned by the PO with the first version of this ADR in cdad0afb. "Notes for the PO" lists what Delta 1 changes again.
**User decisions applied:** S1–S19, S5 and S9.1 (2026-11-23/24), recorded in `docs/delivery/decisions.md`. Open with the user: **#84 Q-1..Q-7** (code review CR-13: the spec's numbering, so they don't clash with #85's Q-S1). Nothing that depends on them is decided here: each is built provisionally as recommended, or not built, as stated where it lands.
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
- **Why not a third `kind`:** every trading read (coverage, margin, contracts totals #70, harvest position #21/#32, receiving capacity #31, partner contracts #75, `contratos.csv`) reads `finance.contracts`, and each would have to filter the kind out, now and in every future read. Separate tables keep them out by construction (AC-6), as ADR 0019 did.
- **AC-6 is still tested:** each read gets a test with a service contract, a link and a statement present. `ContractLink` register with a service contract's id is 404.

**The request body** (AC-4; code review CR-12).
- **Trading fields are refused, not ignored.** The register and `PATCH` body types are `deny_unknown_fields`, with no `serde(flatten)`. They declare each trading field (`pricing`, `price_per_sack`, `premium`, `quantity`, `brokerage`, `quality_items`, `additional_buyer_ids`, `barter`, `on_fixation`) as a "present" marker that tells absent from present, an explicit `null` included (for example `Option<Option<serde_json::Value>>` with `#[serde(default, deserialize_with = …)]`). The use case answers 422 `invalid` on the first one present: `"price_per_sack": null` is 422, never ignored.
- **`on_fixation`** is both a field name in that list and a value of `payment_modality`. `payment_modality: "on_fixation"` is 422 `invalid` on `payment_modality` (S16).
- **Any other unknown field is 400 `bad_request`.** That includes read-only fields: `id`, `company_id`, `closed_at`, `deleted_at`, `status`, `figures`, `created_at`, and `version` on register. Each has a test.
- **`PATCH` lines** replace the whole set: `lines`, when sent, is the full new list, with the same rules as register. It is allowed only while the contract has no `Confirmed` statement (`service_contract_billed`).
- **`partner_id` or `product_id`** can't change while the contract has any link: 422 `service_contract_in_use` (provisional text; code review CR-14, security M2). Re-validating every linked ticket was rejected as heavier, for a change the user can make by removing the links first.

**A closed contract** (designer's D-2, Delta 3). `PATCH` on a closed contract changes only `number`, which the number rules let change also when closed (D4). Any other field **whose value changes** is 422 `service_contract_closed`; a field echoed with its current value is accepted and changes nothing, so a form that sends the whole contract works (code review D3 re-check N4). Partner contracts refuse changes once closed the same way (`partner_contract_closed`). The form is read-only on a closed contract. Under #84 Q-6 (b), the waiver's end date is set before closing (D13.8).

**Optimistic version** (ADR 0019 Note 3; code review CR-2). `ServiceContract.version` is bumped by every write that touches the contract or what hangs on it: update, close, remove, link, unlink, statement confirm and reverse. `PATCH` carries `version`, and a stale one is 409 `conflict`.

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
- more than one: `ticket_moisture_ambiguous`, **provisional pending #84 Q-2** (the PO's proposal);
- above 100: **provisional pending #84 Q-7**, flagged and refused with `ticket_moisture_ambiguous` (the DBA notes `measured_value` has no upper bound).

**Changed after billing** (S10, AC-17). It applies only to billed tickets, computed on read: the query no longer returns the ticket, or it isn't `posted`, or its basis weight differs from the item's. An unbilled ticket in that state is `ticket_not_linkable` (AC-17).

**Weights without `ticket:read`** (security I4). `service_contract:read` and `service_statement:*` show a ticket's weights, moisture and weighing time without `ticket:read`, always of the same company and only for tickets that can be or are linked. The spec's screens need it, so it is accepted as part of those permissions.

## D4. Number, `signed` and signed copies (S9, S9.1)

**Number.**
- `number TEXT NOT NULL` on `finance.service_contracts`, following the rules of Contract number in `docs/contracts.md`: trimmed, 1–30 characters, no control characters, unique among the company's service contracts not removed compared without case, changeable any time (also when closed), never back to `null`, not personal data.
- A repeated number is 409 `service_contract_number_in_use`.
- No existing contract changes.
- **The sequence is not decided (#84 Q-1).** Until it is answered, `register` requires a typed number. The suggestion, `register` without a number, and `GET /service-contracts/next-number` are not built.
- **Provisional design for answer (a)**, built only on that answer (slice S1-N):
  - the suggestion is the highest `NNN/AAAA` sequence among the company's service contracts of that year, removed ones included, plus 1;
  - it is taken under `pg_advisory_xact_lock(hashtextextended('finance.contract_number:' || company_id || ':service_contract:' || year, 0))`, checked again in the transaction, with up to 5 retries, as partner contracts do;
  - `label` is "Contrato de prestação de serviço".
- Answer (b) or (c) shares the sale or purchase key and reads both tables in that kind's suggestion. That needs a delta of this ADR.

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
  1. the contract's version CAS (step 3.1, without the open check: reverse is allowed on a closed contract; see #84 Q-5);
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

- **The column.** `finance.withdrawals.waived_by_service_contract_id` is new, nullable, with a composite foreign key with `company_id` (DBA DB-4). No row is filled.
- **The lookup.** In the inbox handler that creates a withdrawal (step 4), before the Settings fee is read, find the service contracts that match:
  - of the company, not removed, not closed, with `waives_withdrawal_fee`;
  - `partner_id` = the producer and `product_id` = the product;
  - `delivery_from ≤ withdrawn_on ≤ delivery_until`.
- **The effect.** The oldest match (`created_at, id`) gives the withdrawal fee 0, value 0, `Priced`, no title, with the column set, even when the Settings fee isn't set. Otherwise the withdrawal is created exactly as today (AC-19).
- **Pending question.** Whether the waiver should have its own end date and not depend on the contract being open is **#84 Q-6**. It is built as stated here until answered.
- **Only creation reads the option** (AC-20). Changing it, closing the contract or changing its dates never touches an existing withdrawal. A later fee `update` keeps the column as history. A `Reversal` cancels as today.
- **Audit** (code review CR-10, security I1):
  - the `finance.withdrawal.register` record (`withdrawal_json` in `movement/apply.rs`) carries `waived_by_service_contract_id`;
  - contract `update` records `waives_withdrawal_fee` before and after, in its full snapshots.
- **Export.** `retiradas.csv` gains the column **appended at the end** (code review CR-10).
- **Lookup index:** `(company_id, partner_id, product_id) WHERE waives_withdrawal_fee AND closed_at IS NULL AND deleted_at IS NULL`.

## D7. Permissions, audit, events, export, purge

**Permissions** (S14, AC-24).
- `service_contract:create/read/update/delete` and `service_statement:create/read/delete` (`delete` = reverse). `contract:*` grants nothing here, and the reverse holds too.
- Link, unlink, close and attachments need `:update`. Suggestions need `:read`. Preview and confirm need `service_statement:create`.
- **Integration keys** follow `auth`'s default rules. Security confirmed no change is needed (security I2).
- **Assistant scopes** (security M3). Until #84 Q-4 is answered, `"service_contract:"` and `"service_statement:"` are added to `NEVER_GRANTED` in `backend/crates/auth/src/enterprise/value_objects/assistant_scope.rs`, as `"partner_contract:"` is. Otherwise `app`'s test `every_read_permission_is_in_an_assistant_scope_or_never_granted` fails. The answer's delta moves them into a scope. Owner: S1-A (D12).

**Audit** (AC-23), each in the write's transaction:

| Action | Entity (id) | Notes |
|---|---|---|
| `finance.service_contract.register` / `.update` / `.close` / `.remove` | `service_contract` | full contract with its lines; `update` before and after; a no-op writes nothing |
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
| `DELETE /service-contracts/{id}` | `finance_service_contract_remove` | `service_contract:delete` |
| `GET /service-contracts/next-number` | `finance_service_contract_next_number` | `service_contract:create`; **only after #84 Q-1** |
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
  - per ticket, with `error.ticket_id`: `ticket_not_linkable`, `ticket_not_linked` (new), `ticket_already_linked`, `ticket_billed`, `ticket_without_moisture`, `ticket_moisture_ambiguous` (provisional, #84 Q-2 and Q-7);
  - `service_contract_billed`, `service_contract_in_use` (also the partner or product change of D1), `service_contract_closed`, `statement_reversed` (new), `title_has_settlements`;
  - `invalid` with `field`.
- **409:** `statement_changed`, `service_contract_number_in_use`, `conflict`.

**Bounds:** `ticket_ids` is 1..500 on link, preview and confirm (code review CR-12).

## D9. The assistant (#84 Q-4, provisional)

Every operation needs a line in `backend/assistant-operations.txt`. `mcp` reads that same file through `include_str!` (`mcp/src/operations.rs`), so there is no second edit (code review CR-3).

**Until #84 Q-4 is answered**, S1-A writes every line `closed`. The two hard deletes are `closed soft`: `app/src/assistant_operations.rs`'s `every_removal_names_how_it_removes` allows `physical` only on class `write`.

**If the user accepts the recommendation**, the answer's delta writes:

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

That same delta:
- adds `finance_service_contract_attachment_remove` and `finance_service_ticket_link_remove` to the hard-coded set in `the_removals_that_delete_the_row_are_exactly_the_ones_checked_in_the_code`;
- moves the two permission prefixes out of `NEVER_GRANTED` (D7).

## D10. Migrations outline (for the Database Architect)

New tables, one nullable column, and one widened `CHECK`. Nothing existing is narrowed, so no user approval is needed. Every migration starts with `SET LOCAL lock_timeout = '5s'` and has its down. **The downs of migrations 1 and 2 lock their tables and raise while any row exists** (DBA DB-9).

**1. `add_service_contracts`** (DBA DB-1, DB-2, DB-3)
- **`service_contracts`**:
  - columns `id`, `company_id`, `number`, `partner_id`, `product_id`, `harvest_id`, `estimated_quantity`, `billing_basis`, `payment_modality`, `payment_term_days`, `payment_due_on`, `delivery_from`, `delivery_until`, `waives_withdrawal_fee BOOLEAN NOT NULL DEFAULT false`, `notes`, `closed_at`, `version BIGINT NOT NULL DEFAULT 0`, `created_at`, `deleted_at`;
  - `UNIQUE (id, company_id)`;
  - `CHECK`s:
    - `billing_basis IN ('net_before_discounts', 'final_after_discounts')`;
    - `payment_modality IN ('term', 'on_delivery')`;
    - `payment_term_days >= 0`;
    - the payment check of `contracts_payment_check`, without `on_fixation`: `term` with exactly one of days or date, `on_delivery` with neither;
    - `delivery_until >= delivery_from`;
    - `estimated_quantity > 0`;
    - `char_length(number) BETWEEN 1 AND 30`;
  - indexes:
    - unique `(company_id, lower(number)) WHERE deleted_at IS NULL`;
    - `(company_id, created_at DESC, id DESC) WHERE deleted_at IS NULL`;
    - `(company_id, partner_id)`;
    - the waiver's partial index (D6).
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

Backend, UX and the frontend's MSW start in parallel once this contract is accepted. One writer per file. `backend-qa` and Code Review run on each backend merge, QA [Security] on the whole.

| Slice | Owner | Depends on | Files |
|---|---|---|---|
| S0 | product-owner | this ADR | the doc changes in "Notes for the PO"; the user's answers into the docs |
| DBA | Database Architect | this ADR | review of D10 |
| UX | ux-ui-designer | S0 | `frontend/docs/design/**` (AC-27, the codes' texts) |
| S1-W | backend-dev A (`Owns: weighing`) | this ADR | `backend/crates/weighing/src/**` (D3 queries, their tests, an index migration if the DBA asks). The query rows in `weighing/docs/integration.md` are the PO's: S1-W only checks them (code review CR-6) |
| S1-K | backend-dev B (`Owns: finance`) | this ADR | `backend/crates/finance/src/**`: the `AttachmentParent` extraction only (D4), existing tests unchanged; merged before S1-F |
| S1-F | backend-dev B, after S1-K | S1-K, DBA | `backend/crates/finance/**`: D1, D3 ports, D4 (number, attachments as third parent, `BODY_LIMIT`), D5, D6, D7, D10 migrations, tests first |
| S1-A | backend-dev C (Integration) | S1-W, S1-F | `backend/app/**` (`WeighingTicketDirectory`, the mount, the permission catalog, `timeout.rs` and `upload_limit.rs` with tests, `app/docs/middleware.md`), `backend/crates/auth/src/enterprise/value_objects/assistant_scope.rs` (`NEVER_GRANTED`, D7; this wave's one owner of that file), `openapi.json`, `assistant-operations.txt` (all `closed`, D9), `crates/data_export/docs/contents-and-format.md` |
| S1-N | backend-dev B | #84 Q-1 answered | the number's suggestion, `next-number`, its assistant line |
| DevOps | DevOps | S1-A | the reverse proxy's upload body-timeout and min-rate rule for `/service-contracts/*/attachments` (D4) |
| S2-FE | frontend-dev | UX; MSW from the fragment at once; S1-A for the real API | `frontend/**` |
| S6 | backend-dev (read-only query), then the user | deployed, the user's go and "pode aplicar" | none in the repository |

**S1-F and S1-A integrate together** (code review CR-6). S1-F's port methods and routes don't build or pass `app`'s tests (the adapter, the `openapi.json` snapshot, the operations coverage, `NEVER_GRANTED`) without S1-A. So S1-A works on S1-F's branch, merged into its worktree, and DevOps integrates them as one merge after `backend-qa` and Code Review pass on both.

**Note for UX and the frontend** (code review re-check N6): any link, unlink, confirm, reverse, update or close bumps the contract's `version`. An open form (`PATCH`) or a preview read before it gets 409 (`conflict` or `statement_changed`) on submit. Plan a message that reloads the contract or redoes the preview and lets the user retry, as on other versioned screens.

**Order:** accepted ADR → in parallel S0, DBA, UX, S1-W, S1-K → S1-F → S1-A (with S1-F) → backend-qa + Code Review → S2-FE → frontend-qa → QA [Security] on the whole → release (with S1-N, once #84 Q-1 is answered) → S6.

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
- **It is `null` when the caller lacks `service_contract:read`**, and always `null` on an assistant connection until the #84 Q-4 delta. This mirrors how the withdrawal answer hides `partner_contract` (`withdrawal.rs`, around lines 104–127). The fee of 0 and the status still show (code review D3 re-check N1).
- The client's name is not added: the client is the withdrawal's producer, whose name the answer already has.
- **What changes:** nothing beyond `service_contract:read`. A caller with it sees the waiving contract's id and number. The screen shows "Isenta pelo contrato…" and "Ver o contrato" only when the field is set. A caller without the permission sees the fee of 0 and the status only.
- No audit change: `withdrawal_json` already carries the id (D6). `retiradas.csv` keeps only the id.
- The withdrawal routes are in `finance`'s main router (both company kinds). The field is always `null` for a farm, which can't have a service contract.

**D13.7 Reopen** (design #6). **Built only if the user answers #84 Q-5 (b).**
- `POST /service-contracts/{id}/reopen` with `{ version }`, owner or `service_contract:update`.
- It clears `closed_at` and bumps `version`. It is audited `finance.service_contract.reopen` (the contract before and after, the client in `subject_ids`, `/notes` personal).
- A contract not closed is 422 `service_contract_open` (new; text by UX).
- Assistant line, under #84 Q-4: `finance_service_contract_reopen  write  -  Reabrir contrato de serviço`, or `closed`.
- Its delta is re-checked by Code Review when written.

**D13.8 The waiver's own end date** (design #7). **Built only if the user answers #84 Q-6 (b).**
- New nullable column `waives_withdrawal_fee_until DATE` on `service_contracts`.
- **When it ships** (code review D3 re-check N5, DBA D3-1):
  - **If #84 Q-6 is answered before release**, the column goes into migration 1, in the same release, while the table has no production rows. No backfill is needed.
  - **If it is answered after release**, it is a later migration that changes data, so it **needs the user's explicit approval**: from then on, closed contracts with the waiver on would start waiving again. The migration:
    1. adds the column;
    2. backfills `waives_withdrawal_fee_until = delivery_until` where `waives_withdrawal_fee`, with a `DO` block that proves the counts (rows updated = contracts with the waiver on) and raises otherwise;
    3. adds the `CHECK`s below;
    4. swaps the partial index (the new one first, then the old one dropped).
- `CHECK (waives_withdrawal_fee_until IS NULL OR waives_withdrawal_fee_until >= delivery_from)`, and set iff `waives_withdrawal_fee`.
- The screen proposes `delivery_until` when the switch is turned on.
- D6's lookup becomes `delivery_from ≤ withdrawn_on ≤ waives_withdrawal_fee_until`, with no `closed_at` condition. The partial index drops `closed_at IS NULL`.
- On a closed contract (D1), `PATCH` also accepts the end date and the switch.
- Audited in the contract's snapshots. `contratos_de_servico.csv` gains the column.
- Its delta is re-checked by Code Review, QA [Security] and the Database Architect when written.

**D13.9 `PATCH` on a closed contract** (designer's D-2): only `number` may change; any other field whose value changes is 422 `service_contract_closed`, and echoed unchanged fields are accepted (D1).
- **Test** (code review D3 re-check N4): on a closed contract, a `PATCH` that echoes every field unchanged and changes `number` answers 200. Changing any one other field is 422 `service_contract_closed` with that field.

**D-3, unlinking** (designer's D-3): one ticket per `DELETE` in v1, as D8 has it. A bulk unlink (1 to 500 ids, all or none, one audit record) is a later addition, only if the first month shows wrong links by the dozen. No change.

## Consequences

- (+) Trading figures can't see service contracts. No existing table, `CHECK` or row changes, besides one widened origin `CHECK` and one nullable column.
- (+) "Billed once", the company of every child row, and a link's statement belonging to its contract are database facts. Every write on a contract is serialized by its version.
- (+) The third attachment parent pays down ADR 0019's duplication.
- (−) Two more `weighing` queries, and a second ticket shape in `finance`'s port.
- (−) Release waits for #84 Q-1.
- **Reversibility:** new tables and a nullable column. Dropping them later is destructive and needs the user's approval.

## Questions for the user

- **#84 Q-1 Numeração do contrato de serviço.** Você decidiu (S9, S9.1) que o contrato de serviço usa o número, a marca "Assinado" e a via assinada dos contratos de compra e venda, "com a mesma sequência". Aqui compra e venda já têm cada uma a sua sequência por ano (e os contratos de sócio também), então "a mesma sequência" pode querer dizer três coisas:
  - (a) uma sequência própria do contrato de serviço por companhia e ano, com o rótulo "Contrato de prestação de serviço" (um número pode se repetir entre livros, como já acontece entre compra e venda);
  - (b) a mesma sequência dos contratos de venda;
  - (c) a mesma dos contratos de compra.

  Recomendo (a), sabendo que isso não é literalmente "a mesma sequência": é a forma que segue o padrão de hoje, um livro por tipo de contrato. Se você quis dizer que o serviço deve continuar a numeração de compra ou de venda, a resposta é (b) ou (c). Até a resposta, o número é digitado no cadastro, e o sistema não sugere número.
- **#84 Q-2 Mais de um código "Umidade" na mesma balança.** Hoje a balança pode ter vários códigos de desconto marcados como umidade.
  - Recomendo manter assim: um ticket com dois descontos de umidade com valor fica sinalizado e não é cobrado na linha de secagem até o usuário corrigir as marcações ou o ticket.
  - A outra opção é permitir só um código marcado por balança, o que exige conferir os dados de produção e a sua aprovação se alguma balança já tiver vários.

  Pode ser como recomendo?
- **#84 Q-3 Capacidade de recebimento.** O grão do cliente do serviço é saldo de terceiro, e a capacidade de recebimento (#31) o conta como grão que pode ser vendido à empresa.
  - Recomendo deixar como está na primeira versão.
  - A alternativa é deixar fora os saldos dos clientes com contrato de serviço aberto daquele produto.
- **#84 Q-4 Assistente (Claude, pelo MCP).** Recomendo as mesmas regras dos contratos de compra e venda:
  - consultas liberadas;
  - cadastrar, alterar, encerrar, remover, vincular tickets, gerar e estornar medição com prévia e confirmação;
  - remover via assinada e desvincular ticket como exclusão definitiva;
  - enviar e baixar a via assinada fechados.

  A lista está na seção D9. Até a resposta, tudo fica fechado ao assistente.
- **#84 Q-5 Estornar e cobrar de novo num contrato encerrado.** Hoje uma medição de um contrato encerrado pode ser estornada, mas uma nova medição não pode ser gerada nele, então os tickets ficam sem cobrança. Opções:
  - (a) permitir gerar medição em contrato encerrado, só para tickets já vinculados;
  - (b) criar a ação "Reabrir contrato", como nos contratos de sócio.

  Recomendo (b): encerrar continua significando "nada novo", e reabrir deixa registro de quem reabriu.
- **#84 Q-6 Isenção da taxa de retirada.** Hoje a isenção vale só para retiradas com data dentro do período do contrato (início e fim do serviço) e enquanto ele está aberto. Mas a retirada do grão limpo pode acontecer depois do fim do serviço ou depois de o contrato ser encerrado. Opções:
  - (a) manter como está;
  - (b) a isenção ter a sua própria data final ("Isenta até", começando igual ao fim do período), sem depender de o contrato estar aberto.

  Recomendo (b), porque a retirada costuma vir depois do serviço.
- **#84 Q-7 Umidade acima de 100%.** A balança pode mandar um valor de umidade acima de 100 (erro de digitação ou de leitura). Recomendo tratar o ticket como não cobrável na linha de secagem, sinalizado para o usuário corrigir na balança, como na Q-2. Até a resposta, é assim que fica.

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
- **Spec AC-12:** besides `ticket_moisture_ambiguous` for two marks (#84 Q-2), a moisture above 100 is provisionally the same code (#84 Q-7). The DBA raised the value's missing upper bound.
- **Spec questions:** add #84 Q-5 (reopen), Q-6 (the waiver's end date) and Q-7 (moisture above 100) once the user answers. The questions are numbered #84 Q-n to avoid clashing with #85's.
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
  - The conditional D13.7 (reopen, a new code `service_contract_open`) and D13.8 (`waives_withdrawal_fee_until`) go into the docs only with the user's answers to #84 Q-5 and Q-6.
