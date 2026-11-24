# Service contracts (cleaning and drying)

A grain merchant also cleans and dries grain it doesn't own: the grain stays the client's (his balance in `inventory`), and the company charges a fee for the service. Decided by the user 2026-11-23/24 (backlog #84, answers S1–S19, S5, S9.1; `docs/delivery/decisions.md`); spec: `docs/product/features/service-contracts.md` (at the repository root). Not built.

## Rules

- **No ownership change.** A service contract never creates a purchase, a sale, a fixation, a stock movement, a commission, or a `ContractLink`. It is its own aggregate (`ServiceContract`, own tables, as `PartnerContract` is), never a `Contract`: it never appears in contract `get`/`list`, `covered`/`uncovered`, links, margin, fixations, the allocation of purchases and sales, the contracts totals (`docs/contracts.md`), the harvest position and its closing (`docs/harvest-position.md`), the receiving capacity (`docs/receiving-capacity.md`), or the export's `contratos.csv`. The client's grain stays a third party's balance and counts in those reads as any balance does.
- **Only grain merchants** (S15): the service routes answer a `Farm` 404. `finance` exports them in a router of their own, `finance::service_contracts_router`, with `SERVICE_COMPANY_KINDS: &[CompanyKind] = &[GrainMerchant]`; `app` mounts it as it mounts `finance`'s other routers, through its per-router company-kind gate (`company_kind::serving(router, kinds)`, which already exists; no middleware change). Only that router and the constant are new (ADR 0034 D2); the rest of `finance` keeps the rule of `docs/company-kinds.md`. Usecases still never check the kind; the withdrawal waiver runs in the inbox handler and needs none (only a grain merchant has service contracts). A per-kind permission catalog (refusing to grant `service_*` in a farm) doesn't exist yet: it comes with backlog #59.
- **Prices are the user's** (S1): no price, default price, or base moisture exists in code, seeds, or migrations; every price is typed on the contract's service lines. Both per saca and per tonne are supported. Tests use example values.
- **The weight loss stays the client's**: linking or billing a ticket never changes the ticket, the stock, or a balance. The client's balance is what the ticket posted: its final weight, after the scale's discounts (#45).
- **Billed with statements, in money** (S4, S5): the user bills the linked tickets he chooses (or a date range) whenever he wants; each confirmed statement generates one receivable. A statement is never edited: a wrong one is reversed and billed again. v1 settles in money only (no client pays in grain, S5); the statement keeps its value apart from how it is paid, so a second settlement mode (the fee withheld in sacas, an `inventory` transfer with a purpose of its own) can be added later without changing a statement.
- **Derived, never stored**: billed quantity, billed amount, received, open, and progress against the estimated quantity are computed in `get`/`list` from the statements and their titles.
- **Withdrawal fee** (S7): a service contract has the option `waives_withdrawal_fee` ("Isenta taxa de retirada"), off by default. While on, the client's withdrawals of the contract's product dated in the contract's period are created with no fee (see Applying a movement, step 4, in `docs/stock-and-pricing.md`). Turning it on or off changes only withdrawals created from then on; existing ones change only through withdrawal `update` or `cancel`. When several contracts match a withdrawal, it names the oldest (`created_at, id`; ADR 0034 D6).
- **Number, signed mark, signed copy** (S9, S9.1): the same as purchase and sale contracts, no other field: the number follows Contract number in `docs/contracts.md` (sequence: Pending 2 in the module's `CLAUDE.md`), and the signed copies and the `signed` mark follow `docs/contract-attachments.md` (see Number and signed copy below). No existing contract is renumbered.
- **Taxes and NFS-e** (S18): v1 only records the revenue; the service note and its taxes wait for the accountant (no backlog row yet).

## Entities

### ServiceContract

Aggregate: loaded and saved together with its lines, with a `version`.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| number | `String` | required and typed by the user while Pending 2 is open (`TEXT NOT NULL`); see Number and signed copy |
| partner_id | `Uuid` | the client; must exist in the company (`PartnerDirectory`) |
| product_id | `Uuid` | a `Grain` product of the company (`product_not_grain` otherwise) |
| harvest_id | `Uuid` | an `inventory` harvest of the company of the product's crop (`harvest_crop_mismatch`) |
| estimated_quantity | `Option<i64>` | grams; greater than 0 when set; informational, for progress only |
| billing_basis | `BillingBasis` | `NetBeforeDiscounts` (default: the ticket's `net_weight_kg`) or `FinalAfterDiscounts` (the ticket's final weight, net minus the scale's discounts, exact to the gram) (S3) |
| payment_modality | `PaymentModality` | `Term` or `OnDelivery`; `OnFixation` is `DomainError::Invalid` on `payment_modality` (S16) |
| payment_term_days / payment_due_on | `Option<i32>` / `Option<NaiveDate>` | as on `Contract`: for `Term`, exactly one of them, counted from or never before the statement's `issued_on`; absent for `OnDelivery` (due on `issued_on`) |
| delivery_from / delivery_until | `NaiveDate` | the service period; `delivery_until` not before `delivery_from` |
| waives_withdrawal_fee | `bool` | "Isenta taxa de retirada"; default `false` (S7) |
| notes | `Option<String>` | the contract notes' rule; personal data: `/notes` in `personal_fields` |
| lines | `Vec<ServiceLine>` | at least one; at most one per `service_type` |
| closed_at | `Option<DateTime<Utc>>` | set by `close`; a closed contract takes no new links or statements |
| version | `i64` | concurrency control |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

The trading fields of a `Contract` (`pricing`, `price_per_sack`, `premium`, `quantity` as a required amount, `brokerage`, `quality_items`, `additional_buyer_ids`, `barter`, and `on_fixation`) don't exist on it: a register or update that sends any of them is 422 `invalid` with that field, never ignored; any other unknown field is 400 `bad_request` (ADR 0034 D1).

### ServiceLine

Exists only inside a `ServiceContract`.

| Field | Type | Rules |
|---|---|---|
| service_type | `ServiceType` | `Cleaning` or `Drying`; values are only added (a storage fee, #24, may come later) |
| pricing | `ServicePricing` | `PerSack(price)`: cents per saca of 60 kg of the basis weight; `PerTon(price)`: cents per tonne of the basis weight; `PerSackPerMoisturePoint { price, base_moisture }`: only for `Drying`, cents per saca per moisture point above `base_moisture` (a percentage, `rust_decimal`, at most 3 decimal places, between 0 and 100, typed by the user, no default). Every price greater than 0, capped as every money input. `PerSackPerMoisturePoint` on `Cleaning` is `DomainError::Invalid` on `pricing`. No moisture table (S2) |

### ServiceTicketLink

A ticket of the client linked to a service contract (S19: a ticket is linked to at most one service contract not removed).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| service_contract_id | `Uuid` | an open service contract of the company |
| ticket_id | `Uuid` | checked with `TicketDirectory`: an inbound ticket, not `third_party`, not removed, `Posted` in the stock, whose owner (the partner linked to its `Producer` participant) is the contract's client and whose product (the product linked to its product alias) is the contract's product (`DomainError::Rule` with code `ticket_not_linkable`); not linked to another service contract not removed (`ticket_already_linked`; a unique index on `ticket_id`, a second one is `RepositoryError::Conflict`). An id `weighing` doesn't answer (another company's, removed) is the same `ticket_not_linkable`, never 404 |
| statement_id | `Option<Uuid>` | the `Confirmed` statement that billed the ticket: set by statement register, cleared by statement reverse; foreign key to `finance.service_statements`. With the unique `ticket_id`, it is the database's guarantee that a ticket is billed at most once (ADR 0034 D5) |
| created_at | `DateTime<Utc>` | set in `new` |

A link is removed (a hard delete) only while `statement_id` is empty (`ticket_billed`). Link register takes 1 to 500 ticket ids, all or none: the first refused ticket answers its code with `ticket_id`.

### ServiceStatement

A medição: the frozen bill of a set of linked tickets. Never edited.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| service_contract_id | `Uuid` | an open service contract |
| issued_on | `NaiveDate` | not in the future; the receivable's due date counts from it |
| category_id | `Uuid` | an `Income` category chosen by the user (S13; `category_kind_mismatch` otherwise); the screen proposes `Receita de limpeza` or `Receita de secagem` by the contract's lines |
| items | `Vec<ServiceStatementItem>` | at least one; one per ticket and line: `ticket_id`, `service_type`, `basis_weight_grams` (the ticket's net or final weight in grams, by the contract's `billing_basis` at confirmation), `measured_moisture` and `moisture_points` (only for `PerSackPerMoisturePoint`), the line's pricing copied, and `value` |
| total | `i64` | cents; the sum of the items' values |
| status | `ServiceStatementStatus` | `Confirmed` or `Reversed` |
| reversed_at | `Option<DateTime<Utc>>` | set by `reverse` |
| created_at | `DateTime<Utc>` | set in `new` |

- Item values, each computed in `i128` and rounded half up to the cent: `PerSack`, `grams × price / 60_000`; `PerTon`, `grams × price / 1_000_000`; `PerSackPerMoisturePoint`, `grams × price × points / 60_000`, where `points` = measured moisture minus `base_moisture`, proportional, never below 0 (S12; 18,5% over 14% is 4,5 points). Example: a ticket at 18% with base 14% and R$ 1,00 per saca per point bills 4 × R$ 1,00 per saca of its basis weight.
- The measured moisture is the `measured_value` of the ticket's discount whose alias is marked `moisture` in `weighing` (S11; see DiscountAlias in `crates/weighing/docs/linking.md`). A ticket on a `PerSackPerMoisturePoint` line without it can't be billed (`DomainError::Rule` with code `ticket_without_moisture`); the preview flags it, and the user corrects the ticket in `weighing` or leaves it out. A ticket with more than one marked discount carrying a value: Pending 3 in the module's `CLAUDE.md`; until answered, provisionally, it is flagged and refused with its own code `ticket_moisture_ambiguous` (proposed so the user knows to fix the marks or the ticket; the ADR builds it as `ticket_without_moisture`, so the code is confirmed with the UX texts).
- The basis weight: `NetBeforeDiscounts`, `net_weight_kg × 1000` grams; `FinalAfterDiscounts`, `final_weight_grams`. A ticket without a final weight isn't billable on `FinalAfterDiscounts` (flagged `ticket_not_linkable`).
- A ticket is on at most one `Confirmed` statement (`ticket_billed`; its link's `statement_id`); a `Reversed` statement frees its tickets.
- A `Confirmed` statement with `total` above 0 has one receivable from the client, with origin `ServiceStatement(id)`, the statement's category, described `Prestação de serviço de {product} em {dd/mm/aaaa}`, with one installment due by the contract's payment modality counted from `issued_on` (see Titles in `docs/stock-and-pricing.md`); a total of 0 generates no title.
- A linked ticket later reverted in the stock, corrected, or removed in `weighing` never changes a statement (S10): contract `get` flags it (`ticket_changed_after_billing`: not found, not `Posted`, or a basis weight different from the item's), and the user reverses the statement and bills again. An unbilled linked ticket in that state can't be billed (`ticket_not_linkable`).

### Number and signed copy

- **Number:** the rules of Contract number in `docs/contracts.md` (trimmed, 1 to 30 characters, no control characters, unique among the company's service contracts not removed compared without case, changeable at any time, also when closed, never back to `null`; not personal data). A repeated number is 409 `service_contract_number_in_use`, with the pattern of `contract_number_in_use`. Which sequence it counts in is Pending 2; until answered, `register` requires a typed `number` (`TEXT NOT NULL`), and neither the suggestion (`NNN/AAAA`), `register` without `number`, nor `GET /service-contracts/next-number` is built (ADR 0034 D4).
- **Signed copies and `signed`:** stored in a table of their own, `finance.service_contract_attachments`, with the columns, `CHECK`s, limits and rules of `finance.contract_attachments`, `original_name` included (ADR 0016 D14; ADR 0034 D4), keys `finance/<company_id>/<attachment_id>[.preview]`; the rules of `docs/contract-attachments.md` (types, limits, 10 per contract, `file_name` `contrato-<número>-<n>.<ext>`, sending, viewing, removal, the `signed` mark and the list filter `signed`, the home count pattern, audit `finance.service_contract_attachment.create`/`.remove`, personal data), applied to a service contract: sending and removing with owner or `service_contract:update`, viewing with owner or `service_contract:read`; removing the service contract removes its attachments as contract `remove` does; export under `financeiro/contratos-assinados/servico/`; the purge clears `finance/<company_id>/` as today.

### Value objects

- `ServiceType`: `Cleaning` or `Drying`. Stored as `cleaning` / `drying`.
- `ServicePricing`: `PerSack(price)`, `PerTon(price)`, or `PerSackPerMoisturePoint { price, base_moisture }`. Stored as `pricing` (`per_sack` / `per_ton` / `per_sack_per_moisture_point`), `price`, and `base_moisture` (`NUMERIC(6,3)`, only for the last, tied by a `CHECK`).
- `BillingBasis`: `NetBeforeDiscounts` or `FinalAfterDiscounts`. Stored as `net_before_discounts` / `final_after_discounts`.
- `ServiceStatementStatus`: `Confirmed` or `Reversed`. Stored as `confirmed` / `reversed`.

## Usecases

Routes: `/service-contracts`, `/service-contracts/{id}/tickets` (links), `/service-contracts/{id}/ticket-suggestions`, `/service-contracts/{id}/attachments`, `/service-statements`; `GrainMerchant` only.

| Usecase | Who can | Rules |
|---|---|---|
| service contract register | owner or `service_contract:create` | see ServiceContract and ServiceLine; the company's first one also creates `Receita de limpeza` and `Receita de secagem` in its transaction, each only if missing (`docs/categories-and-report.md`) |
| service contract get / list | owner or `service_contract:read` | with the computed figures: billed quantity (the basis weight of the tickets on its `Confirmed` statements, each ticket counted once even when billed on two lines), billed amount, received (settled on their titles), open, progress against `estimated_quantity`, `signed`, and the tickets flagged `ticket_changed_after_billing`; filters: `partner_id`, `product_id`, `harvest_id`, open or closed, `number`, `signed`; ordered by `created_at DESC, id DESC` |
| service contract update | owner or `service_contract:update` | the number at any time; while it has no `Confirmed` statement, every other field; after, only `notes`, `delivery_until` (not before `delivery_from`), `estimated_quantity`, and `waives_withdrawal_fee` (`DomainError::Rule` with code `service_contract_billed` otherwise) |
| service contract close | owner or `service_contract:update` | `CloseServiceContractUseCase`: sets `closed_at`; allowed with linked unbilled tickets (the screen warns) |
| service contract remove | owner or `service_contract:delete` | only with no linked ticket and no statement (`service_contract_in_use`) |
| ticket link register | owner or `service_contract:update` | links one or more tickets at once (see ServiceTicketLink); all or none; on a closed contract, 422 `service_contract_closed` |
| ticket link remove | owner or `service_contract:update` | see ServiceTicketLink (`ticket_billed`) |
| ticket suggestions | owner or `service_contract:read` | the client's tickets linkable to the contract, not linked to any service contract, with `second_weighing_at` in the contract's period (Brasília dates); changes nothing; nothing is linked until the user confirms |
| statement preview | owner or `service_statement:create` | `PreviewServiceStatementUseCase`, `POST /service-statements/preview`: for the given contract and tickets (or a period: its linked unbilled tickets), the items, flags per ticket (`ticket_without_moisture`, `ticket_not_linkable`, `ticket_changed_after_billing`), the billable `ticket_ids`, and total, exactly as confirm would compute them; changes nothing |
| statement register (confirm) | owner or `service_statement:create` | carries the contract, `ticket_ids` only (the preview's billable list; never a period, so confirm bills exactly what was seen), `issued_on`, `category_id`, and the preview's `total`; on a closed contract, 422 `service_contract_closed`; recomputes, and a different total or a ticket flagged now is `UseCaseError::Conflict` with code `statement_changed`, nothing written; sets the links' `statement_id`; saves the statement, its receivable, and an `ActionPerformed` (`finance.service_statement.register`, the client in `subject_ids`) in one transaction |
| statement get / list | owner or `service_statement:read` | filters: `service_contract_id`, `partner_id`, status, a period by `issued_on` |
| statement reverse | owner or `service_statement:delete` | `ReverseServiceStatementUseCase`, `POST /service-statements/{id}/reverse`: only a `Confirmed` statement whose receivable has no settlement (`title_has_settlements`); becomes `Reversed` (kept), its title is removed, its links' `statement_id` is cleared, so its tickets are free to bill again |

`contract:*` gives no access to service contracts, and `service_*` none to purchase or sale contracts (S14). The codes `ticket_not_linkable`, `ticket_already_linked`, `ticket_billed`, `ticket_without_moisture`, `ticket_moisture_ambiguous` (provisional, Pending 3), `service_contract_billed`, `service_contract_in_use`, `service_contract_closed`, and `title_has_settlements` (422), and `statement_changed` and `service_contract_number_in_use` (409) get their texts from `ux-ui-designer`, approved by the user before they are written here. Provisional proposals, not approved: `service_contract_closed` "Este contrato de serviço está encerrado e não aceita novos tickets nem medições."; `ticket_moisture_ambiguous` "Este ticket tem mais de um desconto marcado como umidade. Corrija as marcações da balança ou o ticket para cobrar a secagem."

## Audit

`finance.service_contract.*`, `finance.service_ticket_link.register`/`.remove`, `finance.service_statement.register`/`.reverse`, `finance.service_contract_attachment.*`: the client in `subject_ids`, `/notes` (`/before/notes`, `/after/notes` on update) and an attachment's `original_name` in `personal_fields`; the number and prices are not personal data. A link register or remove is one record per call, the ticket ids in `after`. The company's first register also records `finance.category.seed` when it creates a suggested category (`docs/categories-and-report.md`).

## Export and purge

`export_company` adds `contratos_de_servico.csv`, `linhas_dos_contratos_de_servico.csv`, `tickets_dos_contratos_de_servico.csv`, `medicoes.csv`, `itens_das_medicoes.csv`, and the signed copies (see Number and signed copy); `retiradas.csv` carries `waived_by_service_contract_id`. `CompanyPurged` deletes the rows; `PartnerPurged` keeps them (ids only, as history).

## Tables

| Table | Description |
|---|---|
| `finance.service_contracts` | service contracts; `version`; `number` unique `(company_id, lower(number))` among those not removed; `CHECK`s tying `payment_term_days` and `payment_due_on` to `payment_modality` (no `on_fixation`); indexes on `(company_id, created_at DESC, id DESC)` and `(company_id, partner_id)` |
| `finance.service_lines` | the lines; primary key `(service_contract_id, service_type)`; `CHECK` tying `base_moisture` to `per_sack_per_moisture_point` and that model to `drying` |
| `finance.service_ticket_links` | links; unique `ticket_id`; `statement_id` nullable, foreign key to `finance.service_statements` (set on confirm, cleared on reverse: a ticket is billed at most once by construction); index on `service_contract_id` |
| `finance.service_statements` | statements; indexes on `(company_id, issued_on DESC, id DESC)` and `service_contract_id` |
| `finance.service_statement_items` | the items; index on `ticket_id`. Confirm, reverse, link, and unlink take `FOR UPDATE` on the contract's row first, which serializes them per contract |
| `finance.service_contract_attachments` | the signed copies; the columns, `CHECK`s, and limits of `finance.contract_attachments`, `original_name` included; foreign key `service_contract_id` |

All new tables, plus the new nullable column `finance.withdrawals.waived_by_service_contract_id`; `titles.origin` only gains `service_statement`. No existing table, row, or `CHECK` is narrowed.
