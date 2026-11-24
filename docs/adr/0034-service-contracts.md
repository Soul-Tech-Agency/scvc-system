# ADR 0034: Service contracts (cleaning and drying) in `finance`

**Status:** **proposed** (2026-11-24), for the user's approval. Gates before it is accepted: Code Review, QA [Security] (money and titles, company isolation, the attachment pipeline, a widened `CHECK`), the Database Architect's review of D10, and the user's answers to "Questions for the user".

**Spec:** `docs/product/features/service-contracts.md`, backlog **#84** (AC-1..AC-28, S1–S19, S5, S9.1, Q-1..Q-4). **Rules:** `backend/crates/finance/docs/service-contracts.md`, and the finance and weighing docs the PO changed on this branch (`git diff origin/build/first-round -- backend docs/product`). Where this ADR differs from them, it says so, and "Notes for the PO" lists the doc change.
**User decisions applied:** S1–S19 (2026-11-24), S5 and S9.1 (2026-11-24), in `docs/delivery/decisions.md`. Open with the user: Q-1..Q-4 (this ADR's Q-S1..Q-S4). Nothing that depends on them is decided here: each is built provisionally as the PO recommends, or not built, as stated where it lands.
**Base:** `build/first-round` (production lineage). **Related:** ADR 0011 (contracts totals), ADR 0013 (negative balances), ADR 0016 (document attachments, D14 `original_name`), **ADR 0019** (partner contracts: a separate aggregate's precedent; Note 3, optimistic versions; **Note 4, the binding "third attachment parent" limit**), ADR 0004 (assistant classes).
**Contract fragment:** `docs/adr/0034-service-contracts.openapi.yaml`.

## Context

- A cerealista cleans and dries grain it doesn't own. The grain stays the client's balance in `inventory`. The company bills a fee per ticket, at the client's negotiated prices. First case: Porto Cereais.
- What this lineage already has, and this ADR builds on:
  - `finance` contracts with the number (#43: `NNN/AAAA`, its own sequence per kind and year, the suggestion under an advisory lock) and signed copies (#68: `finance.contract_attachments`, the `signed` mark).
  - Partner contracts (ADR 0019): their own aggregate and tables, their own number sequence, and a second attachment table. The attachment pipeline's shared functions live in `contract_attachment`. ADR 0019 Note 4 binds a **third** attachment parent to extract the `AttachmentParent` usecase instead of a third copy of the `send` orchestration.
  - Titles with `TitleOrigin`, and the `titles_origin_check` widened by content (`20261111190000`, `NOT VALID`, then `VALIDATE` in a migration of its own).
  - The withdrawal created from `inventory`'s movement event (`docs/stock-and-pricing.md`, Applying a movement, step 4), with the Settings fee.
  - `app` mounts several `finance` routers, each through `company_kind::serving(router, kinds)` (`app/src/middleware/company_kind.rs`): **the per-router gate already exists**; a router of another kind answers 404.
  - `weighing::find_tickets` (used by `finance` and `fiscal`), the `moisture` mark on `DiscountAlias` (#38), `measured_value` as `NUMERIC(9,3)`.

## D1. A separate aggregate in `finance`

- **`ServiceContract`** (with its `ServiceLine`s), **`ServiceTicketLink`** and **`ServiceStatement`** (with its items) are new aggregates of `finance`, in new tables. They are never a `Contract` and never a `ContractKind`: `finance.contracts`, its `CHECK`s, its rows and its reads are untouched (spec C8).
- **Why not a third `kind` on `Contract`:** `finance.contracts` carries the pricing `CHECK`s, quantity, coverage, links, fixations, barter, buyers and brokerage, and every trading read (coverage, margin, contracts totals #70, harvest position #21/#32, receiving capacity #31, partner contracts #75, `contratos.csv`) reads that table. A kind would have to be filtered out of each of them, now and in every future read. Separate tables keep them out by construction (AC-6), as ADR 0019 did for partner contracts.
- **AC-6 by construction, and still tested:** each read in AC-6 gets a test with a service contract, a link and a statement present. `ContractLink` register with a service contract's id on either side is 404 (the id isn't in `finance.contracts`).
- **Trading fields are refused, not ignored (AC-4).** The register and update bodies are `serde` types with `deny_unknown_fields`. That alone would answer 400 `bad_request`, but the spec wants 422 `invalid` with the field. So the body type declares each trading field (`pricing`, `price_per_sack`, `premium`, `quantity`, `brokerage`, `quality_items`, `additional_buyer_ids`, `barter`, `on_fixation`) as `Option<serde_json::Value>`, and the usecase answers 422 `invalid` on the first one present. Any other unknown field is still 400.
- **Optimistic version** on `ServiceContract` (ADR 0019 Note 3): `PATCH` carries `version`, and a stale one is 409 `conflict`.

## D2. Company-kind gate (S15)

- `finance` exports `pub const SERVICE_COMPANY_KINDS: &[CompanyKind] = &[CompanyKind::GrainMerchant];` and a router of its own, `finance::service_contracts_router(...)`, holding every route of D8.
- `app` mounts it as it mounts `finance`'s other routers: `company_kind::serving(finance::service_contracts_router(...), finance::SERVICE_COMPANY_KINDS)`. A `Farm` gets 404 `not_found` on every service route. **No middleware change**: the gate is already per router.
- Usecases never check the kind (`backend/docs/authorization.md`). The withdrawal waiver (D6) runs in `finance`'s inbox handler, which isn't a route. It needs no kind check, because only a grain merchant can have a service contract.
- Refusing to grant `service_*` to a farm's member waits for #59, as the spec says (C9).

## D3. Ports to `weighing`

`find_tickets` stays as it is. Widening it would add the discount and alias joins and six fields to every `finance` and `fiscal` call, and to every fake of `TicketSummary`. `weighing` adds two queries instead, only adding code (spec C11):

| Query (`weighing`, public) | Returns |
|---|---|
| `find_service_tickets(company_id, ids)` | per ticket not removed of the company: `id`, `scale_code`, `direction`, `third_party`, `net_weight_kg` (`i32`), `final_weight_grams` (`Option<i64>`), `owner_id` (the partner linked to the `Producer` participant's alias, `None` if unlinked or `own_stock`), `product_id` (the product linked to its product alias, if any), `stock_status` (`weighing`'s value as text), `moisture_values` (`Vec<Decimal>`: the `measured_value` of each of its discounts whose alias is marked `moisture`, `NULL` ones left out), `second_weighing_at` |
| `search_service_tickets(company_id, owner_id, product_id, from, until)` | the same summaries for the `inbound` tickets not removed and not `third_party` whose `Producer` alias is linked to `owner_id` and whose product alias is linked to `product_id`, with `second_weighing_at` between the start of `from` and the end of `until` in Brasília time; ordered by `second_weighing_at, id`; capped at 1 000 rows (a period with more answers the first 1 000 and `truncated: true`) |

- `finance`'s `TicketDirectory` port gains `service_tickets(company_id, ids)` and `search_service_tickets(...)`, returning `finance`'s own `ServiceTicketInfo` (its own `TicketStockStatus` enum: `Posted` or `Other`). `app`'s `WeighingTicketDirectory` adapts both.
- **Linkable (AC-8)**, decided in `finance` from that summary: `direction = inbound`, not `third_party`, `stock_status = posted`, `owner_id = contract.partner_id`, `product_id = contract.product_id`. Anything else is 422 `ticket_not_linkable`; an id the query doesn't return (another company's, removed) is the same 422 (never 404, so no id probing).
- **Billing basis:** `NetBeforeDiscounts` uses `net_weight_kg × 1000` grams. `FinalAfterDiscounts` uses `final_weight_grams`; a ticket without one isn't billable (flagged `ticket_not_linkable`).
- **Moisture (S11, AC-12):** exactly one value in `moisture_values` is the measured moisture. None is `ticket_without_moisture`. **More than one** is provisional, pending Q-S2: flagged and refused with the same code, as the spec's interim rule says. The mark stays as it is in `weighing`.
- **Changed after billing (S10, AC-17)** is computed on read: a billed ticket that the query no longer returns, or that isn't `posted`, or whose basis weight in grams differs from the item's, is flagged `ticket_changed_after_billing`. No event is consumed for it.

## D4. Number, `signed` and signed copies (S9, S9.1)

**Number.**
- Column `number TEXT NOT NULL` on `finance.service_contracts`. The rules of Contract number in `docs/contracts.md` apply: trimmed, 1–30 characters, no control characters, unique among the company's service contracts not removed compared without case (`lower(number)`), changeable at any time (also when closed), never back to `null`, and not personal data.
- A repeated number is 409 `service_contract_number_in_use`, with the pattern of `contract_number_in_use`.
- No existing contract changes or is renumbered.
- **The sequence is not decided (Q-S1).** Until the user answers:
  - `register` requires a typed `number`, so nothing about the sequence is built (spec AC-7);
  - `GET /service-contracts/next-number` and `register` without `number` are not built.
- **Provisional design for the PO's recommendation (a)**, built only once Q-S1 is answered (a), as one delta before release:
  - The suggestion is the highest sequence in the system's format among the company's service contracts of that year (removed ones included), plus 1.
  - It is taken under `pg_advisory_xact_lock(hashtextextended('finance.contract_number:' || company_id || ':service_contract:' || year, 0))`, checked again inside the transaction, with up to 5 retries, as partner contracts do.
  - The answers carry `label` "Contrato de prestação de serviço".
  - Answer (b) or (c) would instead share `finance.contracts`' key for that kind and year, and that kind's suggestion would read both tables. That changes `finance_contract_next_number`, and needs a delta of this ADR.

**Signed copies (#68).**
- A table of their own, **`finance.service_contract_attachments`**, with the same columns, `CHECK`s, limits and rules as `finance.contract_attachments`, `original_name` included (ADR 0016 D14; the spec says "the rules of contract attachments", so it is kept, unlike ADR 0019 Note 5). Foreign key `service_contract_id`. Keys `finance/<company_id>/<attachment_id>[.preview]`, so the company purge's prefix delete already covers them.
- A widened `finance.contract_attachments` was rejected. Its foreign key to `finance.contracts` would have to become a polymorphic parent, a narrowing of an existing table's constraint, for no gain.
- **ADR 0019 Note 4 applies:** this is the third attachment parent. Slice S1-K first extracts the `AttachmentParent` usecase (sniff, meter, store, dedup, limit under lock, delete after a failed save), moves contract and partner-contract attachments onto it, and gates on their existing tests passing **unchanged**. Only then is the service contract wired as a third parent. No third copy of `send`.
- `signed` = at least one attachment not removed. List filter `signed=true|false`. Permissions: send and remove with `service_contract:update`, view with `service_contract:read`.
- `remove` of the service contract removes its attachments, as contract `remove` does.
- File name `contrato-<número>-<n>.<ext>`. Export at `financeiro/contratos-assinados/servico/<file_name>`, plus `anexos_dos_contratos_de_servico.csv` with the columns of `anexos_dos_contratos.csv`.

## D5. Statements and titles (S4, S5, S10, S12, S13)

**Preview and confirm.**
- `POST /service-statements/preview` takes `service_contract_id` and either `ticket_ids` or a period `{from, until}`. A period resolves to the contract's linked, unbilled tickets with `second_weighing_at` in it (Brasília dates).
- The answer has the items, the flags per ticket (`ticket_without_moisture`, `ticket_not_linkable`, `ticket_changed_after_billing`), the billable `ticket_ids`, and the `total`. Nothing is written.
- `POST /service-statements` (confirm) takes `service_contract_id`, **`ticket_ids` only** (the preview's billable list, never a period, so the confirm bills exactly what was seen), `issued_on`, `category_id` (an `Income` category not removed), and `total`.
- Confirm recomputes from current data. A different total, or a ticket flagged now, is 409 `statement_changed`. Nothing is written.

**Values (AC-11, AC-16)** are exact integers:
- `points_milli = (measured_value − base_moisture) × 1000` (both have 3 decimal places), floored at 0.
- `per_sack`: `grams × price / 60 000`.
- `per_ton`: `grams × price / 1 000 000`.
- `per_sack_per_moisture_point`: `grams × price × points_milli / 60 000 000`.
- Each is computed in `i128` and rounded half up to the cent per ticket and line, then summed. An overflow of `i64` on the total is 422 `invalid` (no realistic contract reaches it).
- Prices are capped as every money input.

**One transaction per confirm.**
1. `SELECT … FOR UPDATE` on the contract's row. The contract must be open and not removed, else 422 `service_contract_closed` / 404.
2. Recompute and compare.
3. Insert the statement and its items.
4. `UPDATE finance.service_ticket_links SET statement_id = $statement WHERE ticket_id = ANY($ids) AND service_contract_id = $contract AND statement_id IS NULL`. A row count different from the number of tickets is 409 `statement_changed`.
5. If `total > 0`, insert the receivable: partner the client; origin `ServiceStatement(id)`; the chosen category; described `Prestação de serviço de {produto} em {dd/mm/aaaa}` (the date is `issued_on`); one installment due by the contract's terms from `issued_on` (`Term` days or date, never before `issued_on`; `OnDelivery` on `issued_on`).
6. The `ActionPerformed`.

**"A ticket is on at most one confirmed statement"** (AC-14, S19) is held by the database, not only by the lock. The link row carries `statement_id` (nullable, foreign key to the statement): set on confirm, cleared on reverse. Its unique `ticket_id` already makes a ticket linked once, so it is billed at most once. The `FOR UPDATE` on the contract serializes confirm, reverse, link and unlink of one contract.

**Reverse (AC-14).**
- `POST /service-statements/{id}/reverse`: in one transaction, `FOR UPDATE` on the contract, then on the statement's title.
- Its title must have no settlement, else 422 `title_has_settlements`.
- The statement becomes `Reversed` (kept, with `reversed_at`). Its title is removed as an origin's title is removed today. Its links' `statement_id` is cleared.
- A statement with total 0 has no title and is reversed the same way.

**Titles of origin `service_statement`** are generated titles (`docs/titles-and-settlements.md`):
- title `remove` refuses them (`title_generated`); only the statement's reverse removes one;
- title `update` changes what it changes on any generated title;
- `origin_status` is the statement's status (`confirmed`, `reversed`);
- they are settled like any receivable, and appear in the titles' lists, the `origin` filter and the category report (AC-21).

No dashboard change (S17).

**Payment in grain later (S5, AC-18).** The statement holds its value, items and status. How it is paid lives only in the title, which points back by `origin`. A second settlement mode (the fee withheld in sacas, an `inventory` transfer with a purpose of its own) would be a new, optional "grain settlement" of a statement, beside or instead of the title, with no change to `service_statements` or its items. Nothing of it is built, and no column is reserved for it.

**Derived (AC-15),** in `get`/`list`:
- billed quantity = the sum over the contract's `Confirmed` statements of each **ticket's** basis weight, counted once per ticket even with two lines;
- billed amount = the sum of those statements' totals;
- received = the settled amount of their titles;
- open = billed − received;
- progress = billed quantity ÷ `estimated_quantity`, when set.

**Categories (S13).**
- "Receita de limpeza" and "Receita de secagem" (income, ordinary, not system) are created by the company's **first service contract register**, in its transaction, each only if no category of that name exists (not removed), recorded as `finance.category.seed`.
- That way a farm, or a grain merchant that never uses the feature, never gets them, and the categories' read stays kind-agnostic. This differs from the PO's text ("on the next read"): see Notes for the PO.
- The screen proposes one by the contract's lines. The user picks any income category.

## D6. Withdrawal fee waiver (S7, AC-19, AC-20)

- New nullable column `finance.withdrawals.waived_by_service_contract_id` (foreign key to `finance.service_contracts`). No existing row is filled.
- In the inbox handler that creates a withdrawal (step 4 of Applying a movement), before reading the Settings fee: find the company's service contracts that are not removed, not closed, have `waives_withdrawal_fee`, whose `partner_id` is the withdrawal's producer and whose `product_id` is the withdrawal's product, and with `delivery_from ≤ withdrawn_on ≤ delivery_until`.
- If any exists, take the oldest (`created_at, id`). The withdrawal is created with `fee_per_sack` 0, value 0, `Priced`, no title, and `waived_by_service_contract_id` set, also when the Settings fee isn't set. Otherwise it is created exactly as today (AC-19).
- **Only creation reads the option.** Turning it on or off, closing the contract, or changing its dates never touches an existing withdrawal (AC-20). A later withdrawal `update` of the fee keeps `waived_by_service_contract_id` as history. A `Reversal` of the movement cancels the withdrawal as today (no title to remove).
- Index for the lookup: `(company_id, partner_id, product_id) WHERE waives_withdrawal_fee AND closed_at IS NULL AND deleted_at IS NULL`.
- `retiradas.csv` gains the column (AC-22).

## D7. Permissions, audit, events, export, purge

**Permissions (S14, AC-24).**
- `finance::PERMISSIONS` adds `service_contract:create/read/update/delete` and `service_statement:create/read/delete` (`delete` = reverse). `contract:*` grants nothing here, and `service_*` grants nothing on contracts.
- Integration keys: no special rule (they follow `auth`'s default, as `contract:*`). QA [Security] to confirm.
- A ticket link's register and remove, close, and the attachments go with `service_contract:update`. Ticket suggestions go with `service_contract:read`. Preview and confirm go with `service_statement:create`.

**Audit (AC-23)**, each in the write's transaction:

| Action | Entity | Notes |
|---|---|---|
| `finance.service_contract.register` / `.update` / `.close` / `.remove` | `service_contract` | full contract with lines; `update` before/after; an update that changes nothing writes nothing |
| `finance.service_ticket_link.register` / `.remove` | `service_ticket_link` | one record per call, the ticket ids in `after` |
| `finance.service_statement.register` / `.reverse` | `service_statement` | the statement with items, the title's id |
| `finance.service_contract_attachment.create` / `.remove` | `service_contract_attachment` | as `finance.contract_attachment.*`; `original_name` personal |
| `finance.category.seed` | `category` | D5, only when it creates one |

- `subject_ids`: the client, on every record.
- `personal_fields`: `/notes` (and `/before/notes`, `/after/notes` on update), and `original_name` on attachments. The number and prices are not personal data.

**Events.** None published. None newly consumed: `CompanyPurged` and `PartnerPurged` are already consumed by `finance`, and its handlers grow (below). `inventory`'s movement event is handled as today, with D6 added.

**Export (AC-22),** in `finance`'s `export_company`, all stored data, no computed figures:
- `contratos_de_servico.csv`;
- `linhas_dos_contratos_de_servico.csv`;
- `tickets_dos_contratos_de_servico.csv` (with `statement_id`);
- `medicoes.csv`;
- `itens_das_medicoes.csv`;
- `anexos_dos_contratos_de_servico.csv` and the files (D4);
- `retiradas.csv` + `waived_by_service_contract_id`.

`crates/data_export/docs/contents-and-format.md` lists them (S1-A).

**Purge.**
- `CompanyPurged`: the folder `finance/<company_id>/` goes first, as today. Then, in order: `withdrawals.waived_by_service_contract_id` set to `NULL` (or the withdrawals deleted first, as the existing purge order does), statement items, links, statements, the titles' rows as today, attachments, lines, contracts.
- `PartnerPurged` keeps every row (ids only); the audit anonymizes.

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
| `GET /service-contracts/next-number` | `finance_service_contract_next_number` | `service_contract:create`; **only after Q-S1** (D4) |
| `GET /service-contracts/{id}/tickets` | `finance_service_ticket_link_list` | `service_contract:read` |
| `POST /service-contracts/{id}/tickets` | `finance_service_ticket_link_register` | `service_contract:update` |
| `DELETE /service-contracts/{id}/tickets/{ticket_id}` | `finance_service_ticket_link_remove` | `service_contract:update` |
| `GET /service-contracts/{id}/ticket-suggestions` | `finance_service_contract_ticket_suggestions` | `service_contract:read` |
| `POST /service-contracts/{id}/attachments`, `GET …/{attachment_id}`, `GET …/{attachment_id}/preview`, `DELETE …/{attachment_id}` | `finance_service_contract_attachment_send` / `_file` / `_preview` / `_remove` | update / read / read / update |
| `POST /service-statements/preview` | `finance_service_statement_preview` | `service_statement:create` |
| `POST /service-statements` | `finance_service_statement_register` | `service_statement:create` |
| `GET /service-statements` | `finance_service_statement_list` | `service_statement:read` |
| `GET /service-statements/{id}` | `finance_service_statement_get` | `service_statement:read` |
| `POST /service-statements/{id}/reverse` | `finance_service_statement_reverse` | `service_statement:delete` |

**Error codes** (texts from `ux-ui-designer`, approved by the user):
- `ticket_not_linkable`, `ticket_already_linked`, `ticket_billed`, `ticket_without_moisture`, `service_contract_billed`, `service_contract_in_use`, `service_contract_closed` (new: a link or a statement on a closed contract), `title_has_settlements`: 422;
- `statement_changed`, `service_contract_number_in_use`, `conflict`: 409;
- `invalid` with `field`: 422.

**Ticket links.**
- `POST …/tickets` takes `{ ticket_ids }` (1–500). All or none: the first refused ticket answers its 422, with `error.ticket_id`.
- A ticket linked to another service contract not removed is `ticket_already_linked`. The unique index catches a race as 409 `conflict`.
- Remove only while `statement_id IS NULL` (`ticket_billed`).

## D9. The assistant (Q-S4, provisional)

Every operation needs a line in `backend/assistant-operations.txt` and its copy in `mcp`. Pending the user (Q-S4). Provisional, as the PO recommends, mirroring the purchase and sale contracts' lines:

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

- The statement preview is a `POST` that writes nothing: `read`, as `finance_harvest_closing_preview`. The link remove is a hard delete: `physical`.
- If the user answers otherwise, only these lines change. Until the answer, S1-A writes them **all `closed`** (fail-safe), and they are opened in the same delta as the answer.

## D10. Migrations outline (for the Database Architect)

New tables only, plus one nullable column and one widened `CHECK`. No existing row, table or `CHECK` is narrowed (`backend/docs/production-data.md`), so no user approval is needed. Every migration starts with `SET LOCAL lock_timeout = '5s'` and has its down.

1. **`add_service_contracts`:**
   - `finance.service_contracts`:
     - `id`, `company_id`, `number TEXT NOT NULL`, `partner_id`, `product_id`, `harvest_id`, `estimated_quantity BIGINT CHECK (> 0)`, `billing_basis`, `payment_modality CHECK IN ('term', 'on_delivery')`, `payment_term_days`, `payment_due_on`, `delivery_from`, `delivery_until`, `waives_withdrawal_fee BOOLEAN NOT NULL DEFAULT false`, `notes`, `closed_at`, `version`, `created_at`, `deleted_at`, `UNIQUE (id, company_id)`;
     - `CHECK`s: the dates; the term (as `finance.contracts`, `on_fixation` excluded);
     - unique `(company_id, lower(number)) WHERE deleted_at IS NULL`;
     - indexes `(company_id, created_at DESC, id DESC) WHERE deleted_at IS NULL`, `(company_id, partner_id)`, and the waiver's partial index (D6).
   - `finance.service_lines`:
     - primary key `(service_contract_id, service_type)`;
     - `service_type CHECK IN ('cleaning', 'drying')`, `pricing CHECK IN ('per_sack', 'per_ton', 'per_sack_per_moisture_point')`, `price BIGINT CHECK (> 0)`, `base_moisture NUMERIC(6,3)`;
     - `CHECK`s: `base_moisture` between 0 and 100 and present iff `per_sack_per_moisture_point`, which is allowed only on `drying`.
   - `finance.service_statements`: `status CHECK IN ('confirmed', 'reversed')`; `reversed_at` iff `reversed`; `total BIGINT CHECK (>= 0)`; `category_id`; `issued_on`; composite foreign key `(service_contract_id, company_id)`; indexes `(company_id, issued_on DESC, id DESC)` and `(service_contract_id)`.
   - `finance.service_statement_items`: `(statement_id, ticket_id, service_type)` primary key; `basis_weight_grams BIGINT CHECK (> 0)`; the copied `pricing`, `price` and `base_moisture`; `measured_moisture NUMERIC(9,3)` and `moisture_points NUMERIC(9,3)` iff per point; `value BIGINT CHECK (>= 0)`; index on `ticket_id`.
   - `finance.service_ticket_links`: `ticket_id` unique; `statement_id` nullable, foreign key to `service_statements`; index `(service_contract_id)`; composite foreign key with `company_id`.
   - `finance.service_contract_attachments`: as `finance.contract_attachments` (D4).
2. **`add_withdrawal_service_waiver`:** `ALTER TABLE finance.withdrawals ADD COLUMN waived_by_service_contract_id UUID`, then its foreign key `NOT VALID` (the column is all `NULL`; a `VALIDATE` in the next migration, or none needed: the DBA's call). Nullable, no default, no backfill.
3. **`add_service_statement_title_origin`:** `titles_origin_check` widened by content, as `20261111190000`:
   - read `pg_get_constraintdef`, accept only the known live shape, add `'service_statement'`, `NOT VALID`; the down takes back only its own value;
   - `titles_partner_check` is reviewed for the new origin (a receivable with a partner, as `withdrawal`).
4. **`validate_service_statement_title_origin`:** `VALIDATE CONSTRAINT` on its own, outside busy hours.

The DBA reviews:
- the `CHECK`s;
- `statement_id` on the link as the "billed once" guarantee (D5);
- the waiver index;
- the suggestion query on `weighing.tickets` (D3: by owner alias, product alias and `second_weighing_at`; whether `weighing` needs an index, which would be `CREATE INDEX CONCURRENTLY` in a migration of its own, `weighing`'s slice);
- the purge order (D7);
- the export's paging.

## D11. Porto Cereais (S6, AC-28)

- **Prepared, never applied without the user's "pode aplicar".** S1-W/S1-F prepare one read-only `SELECT` (in the delivery task, not in a migration or the code):
  - Porto Cereais' linkable inbound soybean tickets of November 2026;
  - its withdrawals of November 2026 that charged the fee, with status, the title and whether it has a settlement.
- Even running that read-only query on production waits for the user's go.
- After the user registers the Porto contract with its price and says "pode aplicar":
  - the tickets are linked through `POST /service-contracts/{id}/tickets`;
  - the unpaid fees go through withdrawal `cancel`, or `update` to 0;
  - all through the usecases, audited.
- Paid ones are listed for the user to decide. No migration or script writes data, and no price appears in code, seed, migration or test fixture (S1; tests use example values).

## D12. Slices and file ownership

Backend, UX, and the frontend's MSW start in parallel as soon as this contract is accepted. One writer per file; `backend-qa` and Code Review on each backend slice; QA [Security] on the whole.

| Slice | Owner | Depends on | Files |
|---|---|---|---|
| S0 | product-owner | this ADR | the doc changes in "Notes for the PO"; the user's answers into the docs |
| DBA | Database Architect | this ADR | review of D10 |
| UX | ux-ui-designer | S0 | `frontend/docs/design/**`: the contracts tab, the form with the lines editor, detail, "Gerar medição", flags, error texts (AC-27) |
| S1-W | backend-dev A (`Owns: weighing`) | this ADR | `backend/crates/weighing/src/**` (D3 queries and their tests), its docs' query rows |
| S1-K | backend-dev B (`Owns: finance`) | this ADR | `backend/crates/finance/src/**`: the `AttachmentParent` extraction only (D4), existing attachment tests unchanged; merged before S1-F |
| S1-F | backend-dev B, after S1-K | S1-K, DBA | `backend/crates/finance/**`: D1, D3 port, D4 (number without suggestion, attachments as third parent), D5, D6, D7, migrations of D10, tests first |
| S1-A | backend-dev C (Integration) | S1-W and S1-F skeletons | `backend/app/**` (`WeighingTicketDirectory` adapter, mount with `SERVICE_COMPANY_KINDS`, permission catalog), `openapi.json`, `assistant-operations.txt` and `mcp`'s copy (all `closed` until Q-S4), `crates/data_export/docs/contents-and-format.md` |
| S1-N | backend-dev B | Q-S1 answered | the number's suggestion (D4), `next-number` route, its assistant line |
| S2-FE | frontend-dev | UX; MSW from the fragment at once; S1-A merged for the real API | `frontend/**` |
| S6 | backend-dev (read-only query), then the user | deployed, the user's "pode aplicar" | none in the repository |

Order: accepted ADR → in parallel: S0, DBA, UX, S1-W, S1-K → S1-F → S1-A → backend-qa + Code Review → S2-FE (built against MSW since UX) → frontend-qa → QA [Security] on the whole → release (S1-N in it, once Q-S1 is answered) → S6 on "pode aplicar".

## Consequences

- (+) Trading figures can't see service contracts. No existing table, `CHECK` or row changes, besides one widened origin `CHECK` and one nullable column.
- (+) "Billed once" is a database fact. Statements are immutable, and payment in grain can be added later beside the title.
- (+) The third attachment parent pays down ADR 0019's duplication instead of adding to it.
- (−) Two more `weighing` queries, a second ticket shape in `finance`'s port.
- (−) Release waits for Q-S1 (the number's sequence), because `register` without a typed number isn't built before it.
- **Reversibility:** new tables and a nullable column; dropping them later is a destructive change that needs the user's approval.

## Questions for the user

- **Q-S1** (spec Q-1) **Numeração do contrato de serviço.** Hoje os contratos de compra e de venda têm cada um a sua sequência por ano, e os contratos de sócio também. O contrato de serviço: (a) tem sequência própria por companhia e ano, com o rótulo "Contrato de prestação de serviço" (um número pode se repetir entre livros, como já acontece entre compra e venda); (b) divide a sequência com os contratos de venda; ou (c) com os de compra? Recomendo (a), como o PO. Até a resposta, o cadastro exige que o número seja digitado, e o sistema não sugere número.
- **Q-S2** (spec Q-2) **Mais de um código "Umidade" na mesma balança.** Hoje a balança pode ter vários códigos de desconto marcados como umidade. Recomendo manter assim: um ticket com dois descontos de umidade com valor fica sinalizado na medição e não é cobrado na linha de secagem até o usuário corrigir as marcações ou o ticket. A outra opção é permitir só um código marcado por balança, o que exigiria conferir os dados de produção e a sua aprovação se alguma balança já tiver vários. Pode ser como recomendo?
- **Q-S3** (spec Q-3) **Capacidade de recebimento.** O grão do cliente do serviço é saldo de terceiro, então a capacidade de recebimento (#31) o conta como grão que pode ser vendido à empresa. Recomendo deixar como está na primeira versão. A alternativa é deixar fora os saldos dos clientes com contrato de serviço aberto daquele produto. Pode ser como está?
- **Q-S4** (spec Q-4) **Assistente (Claude, pelo MCP).** Recomendo as mesmas regras dos contratos de compra e venda: consultas liberadas; cadastrar, alterar, encerrar, remover, vincular tickets, gerar e estornar medição com prévia e confirmação; remover a via assinada como exclusão definitiva; enviar e baixar a via assinada fechados. A lista está na seção D9. Até a resposta, tudo fica fechado ao assistente. Pode ser assim?

## Notes for the PO (not questions for the user)

Doc changes this ADR needs (the PO owns these files):

- **`weighing/docs/integration.md` and `finance/docs/integration.md`:** `find_tickets` is not widened. The two new queries are `find_service_tickets` and `search_service_tickets`, with the fields and the 1 000-row cap of D3, and the port methods `service_tickets` and `search_service_tickets`.
- **`finance/docs/service-contracts.md`:**
  - **Company kinds:** "the gate becomes per router" is already true (`app` mounts several `finance` routers through `company_kind::serving`). Only the new router and `SERVICE_COMPANY_KINDS` are new (D2). The same applies to `company-kinds.md`'s row.
  - **Tables:** add `statement_id` on `service_ticket_links` as the "billed once" guarantee (D5), and `finance.service_contract_attachments` as the attachments' table (D4, with `original_name`).
  - **number:** it is `NOT NULL` and typed until Q-S1 (D4).
  - **Statements:** confirm takes `ticket_ids` only (a period exists only in the preview). Billed quantity counts each ticket once. `service_contract_closed` is a new code that needs a text.
  - **Trading fields:** AC-4 sent on a service contract are 422, other unknown fields 400 (D1).
  - **The waiver:** with several matching contracts, the oldest is named (D6).
- **`finance/docs/categories-and-report.md`:** the two suggestions are created by the company's first service contract register, not "on the next read" (D5).
- **Spec AC-12, Q-2 interim:** the spec uses the same code, `ticket_without_moisture`, for "two marks". Consider a distinct code (`ticket_moisture_ambiguous`) with its own text, so the user knows what to fix. Decide with the UX texts.
- **Spec AC-28 / S6:** the list is a read-only query run only on the user's go. The actions are done through the API after "pode aplicar" (D11).
- **The assistant:** until Q-S4, every service operation is `closed` (D9).
