# Service contracts (cleaning and drying)

A grain merchant also cleans and dries grain it doesn't own: the grain stays the client's (his balance in `inventory`), and the company charges a fee for the service. Decided by the user 2026-11-23/24 (backlog #84, answers S1–S19, S5, S9.1) and 2026-11-25 (#84 Q-1 to Q-8; `docs/delivery/decisions.md`); spec: `docs/product/features/service-contracts.md` (at the repository root); design: ADR 0034 (approved 2026-11-25; D13.7 reopen and D13.8 the waiver's end date are in). The withdrawal fee waiver was re-decided 2026-12-01 (W1 and Q-W1 to Q-W11, replacing S7, #84 Q-6 and Q-9; see Withdrawal fee waiver and WaiverShortfallCharge), and Q-W12 to Q-W15 on 2026-12-01 17:40 (the term in Settings, a reverted ticket, a dismissed charge, the automatic cancel and partial reduction).

## Rules

- **No ownership change.** A service contract never creates a purchase, a sale, a fixation, a stock movement, a commission, or a `ContractLink`. It is its own aggregate (`ServiceContract`, own tables, as `PartnerContract` is), never a `Contract`: it never appears in contract `get`/`list`, `covered`/`uncovered`, links, margin, fixations, the allocation of purchases and sales, the contracts totals (`docs/contracts.md`), the harvest position and its closing (`docs/harvest-position.md`), the receiving capacity (`docs/receiving-capacity.md`), or the export's `contratos.csv`. The client's grain stays a third party's balance and counts in those reads as any balance does, except in the receiving capacity (next rule).
- **Left out of the receiving capacity** (#84 Q-3, decided 2026-11-25): a client's balances of a product are not counted as third parties' grain in the receiving capacity while the client has an open service contract (not closed, not removed) of that product, of every harvest and sem safra (see Grão de terceiros in `docs/receiving-capacity.md`). The service grain is not grain the company can buy, so counting it would inflate the capacity. Closing, removing, or reopening the contract changes the figure from the next read; nothing is stored.
- **Only grain merchants** (S15): the service routes answer a `Farm` 404. `finance` exports them in a router of their own, `finance::service_contracts_router`, with `SERVICE_COMPANY_KINDS: &[CompanyKind] = &[GrainMerchant]`; `app` mounts it as it mounts `finance`'s other routers, through its per-router company-kind gate (`company_kind::serving(router, kinds)`, which already exists; no middleware change). Only that router and the constant are new (ADR 0034 D2); the rest of `finance` keeps the rule of `docs/company-kinds.md`. Usecases still never check the kind; the withdrawal waiver runs in the inbox handler and needs none (only a grain merchant has service contracts). A per-kind permission catalog (refusing to grant `service_*` in a farm) doesn't exist yet: it comes with backlog #59.
- **Prices are the user's** (S1): no price, default price, or base moisture exists in code, seeds, or migrations; every price is typed on the contract's service lines. Both per saca and per tonne are supported. Tests use example values.
- **The weight loss stays the client's**: linking or billing a ticket never changes the ticket, the stock, or a balance. The client's balance is what the ticket posted: its final weight, after the scale's discounts (#45).
- **Billed with statements, in money** (S4, S5): the user bills the linked tickets he chooses (or a date range) whenever he wants; each confirmed statement generates one receivable. A statement is never edited: a wrong one is reversed and billed again. v1 settles in money only (no client pays in grain, S5); how a statement is paid lives only in its title, so a second settlement mode (the fee withheld in sacas, an `inventory` transfer with a purpose of its own) can be added later without changing a statement. Nothing of it is built or reserved.
- **Automatic billing per ticket, the "service without contract" (user, 2026-12-14, #127 Q-17, Q-19, Q-21 (a); not built; spec `docs/product/features/inventory-reality.md` AC-26 to AC-31):** a client's price table (Porto Cereais: soy cleaning R$ 3,00 per saca) is a service contract with an open-ended period and the mode "Cobrança automática por ticket": each of the client's tickets generates its own receivable "Limpeza de {produto} · ticket {código} em {dd/mm/aaaa}", on the weight `net_before_discounts` (sacas × price, half up to the cent), due per the contract's terms; no statement is chosen by hand. A charged ticket reverted removes its unsettled receivable; one with a settlement stays and the ticket is flagged "Ticket alterado depois da cobrança"; the repost charges again. The withdrawal fee keeps W1 (below). **Charged at the grain's entry by default** (#127 Q-18 (a), user 2026-12-15, for Porto; generalised by #127 Q-33 (estoque) (a), user 2026-12-15 night): every contract in this mode charges its client's **inbound tickets**, and an outbound ticket creates no service charge, because cleaning the incoming grain has technical shrink and residue, so the exit is always smaller than the entry and the charge must count everything that came in (Porto: 27.490 sc in, R$ 82.470,00, not R$ 74.082,00 on the 24.694 sc shipped). **Exception, per contract:** a contract that explicitly says it charges at the exit charges its client's outbound tickets instead, and its inbound tickets create no service charge; without that explicit choice, entry applies (#127 AC-27a). Every other rule here holds.
- **Derived, never stored**: billed quantity, billed amount, received, open, and progress against the estimated quantity are computed in `get`/`list` from the statements and their titles.
- **Withdrawal fee** (W1 and Q-W1 to Q-W4, decided by the user 2026-12-01; replaces S7, #84 Q-6 and Q-9): automatic, no switch or field, limited to the final weight of the linked tickets and to the period's end plus 30 days; one withdrawal pays only its excess, covered by several contracts in FIFO order (WithdrawalWaiverAllocation); a negative balance creates pending shortfall charges; see Withdrawal fee waiver below.
- **Number, signed mark, signed copy** (S9, S9.1): the same as purchase and sale contracts, no other field: the number follows Contract number in `docs/contracts.md`, with a sequence of its own per company and year (#84 Q-1 (a), decided 2026-11-25), and the signed copies and the `signed` mark follow `docs/contract-attachments.md` (see Number and signed copy below). No existing contract is renumbered.
- **Ticket data without `ticket:read`** (ADR 0034 security I4): `service_contract:read` and `service_statement:*` show a ticket's weights, moisture, and weighing time without `ticket:read`, always of the same company and only for tickets that can be or are linked. Accepted as part of those permissions, because the screens need it.
- **Concurrency**: optimistic. Every write that touches the contract or what hangs on it (update, close, reopen, remove, link, unlink, statement confirm and reverse) bumps the contract's `version` with a compare-and-swap at commit; nothing takes `FOR UPDATE` (ADR 0034 D1, D5).
- **Close and reopen** (#84 Q-5 (b), decided 2026-11-25): closing means "nothing new" (no link, no statement); "Reabrir contrato" opens it again, recorded with who reopened (the audit's actor), so its unbilled or reversed tickets can be billed again.
- **The assistant** (#84 Q-4, decided 2026-11-25): the rules of purchase and sale contracts: reads open; register, update, close, reopen, remove, link tickets, statement confirm and reverse as writes with preview and confirmation; the signed copy's removal and the ticket unlink as hard deletes (`write physical`); sending and downloading the signed copy closed (the classes in ADR 0034 D9 and D13.7). The assistant still needs the member's `service_*` permission.
- **Always served** (#84): the user removed the feature flag `FEATURE_SERVICE_CONTRACTS` on 2026-12-01. `finance::service_contracts_router` is always mounted, behind `finance::SERVICE_COMPANY_KINDS` (a farm gets 404 `not_found`); `GET /permissions` always lists the `service_contract:*` and `service_statement:*` permissions; the assistant reaches the service-contract operations (the API's assistant gate and the MCP catalog) under their classes in `assistant-operations.txt`.
- **Taxes and NFS-e** (S18): v1 only records the revenue; the service note (NFS-e) for the cleaning and drying fee and its taxes are backlog #86 (idea, high priority, #84 Q-8), with the accountant.

## Entities

### ServiceContract

Aggregate: loaded and saved together with its lines, with a `version`.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| number | `String` | typed, or the suggestion when `register` has none (`TEXT NOT NULL`); see Number and signed copy |
| partner_id | `Uuid` | the client; must exist in the company (`PartnerDirectory`); can't change while the contract has any link (`service_contract_in_use`) |
| product_id | `Uuid` | a `Grain` product of the company (`product_not_grain` otherwise); can't change while the contract has any link (`service_contract_in_use`) |
| harvest_id | `Uuid` | an `inventory` harvest of the company of the product's crop (`harvest_crop_mismatch`) |
| estimated_quantity | `Option<i64>` | grams; greater than 0 when set; informational, for progress only |
| billing_basis | `BillingBasis` | `NetBeforeDiscounts` (default: the ticket's `net_weight_kg`) or `FinalAfterDiscounts` (the ticket's final weight, net minus the scale's discounts, exact to the gram) (S3) |
| payment_modality | `PaymentModality` | `Term` or `OnDelivery`; `on_fixation` is 422 `invalid` on `payment_modality` (S16) |
| payment_term_days / payment_due_on | `Option<i32>` / `Option<NaiveDate>` | as on `Contract`: for `Term`, exactly one of them (days ≥ 0), counted from or never before the statement's `issued_on`; absent for `OnDelivery` (due on `issued_on`) |
| delivery_from / delivery_until | `NaiveDate` | the service period; `delivery_until` not before `delivery_from` |
| notes | `Option<String>` | the contract notes' rule; personal data |
| lines | `Vec<ServiceLine>` | at least one; at most one per `service_type`; on update, `lines`, when sent, is the full new set (same rules as register), allowed only while the contract has no `Confirmed` statement (`service_contract_billed`) |
| closed_at | `Option<DateTime<Utc>>` | set by `close`, cleared by `reopen`; a closed contract takes no new links or statements, and its update changes only `number` (other fields echoed unchanged are accepted; a changed value of any other field is 422 `service_contract_closed` with that field; ADR 0034 D13.9); a statement of a closed contract can still be reversed; billing again needs `reopen` first |
| version | `i64` | optimistic concurrency; `PATCH` carries it, a stale one is 409 `conflict` |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

The trading fields of a `Contract` (`pricing`, `price_per_sack`, `premium`, `quantity`, `brokerage`, `quality_items`, `additional_buyer_ids`, `barter`, and `on_fixation`) don't exist on it: a register or update that sends any of them, an explicit `null` included, is 422 `invalid` with that field, never ignored. Any other unknown field, read-only ones included (`id`, `company_id`, `closed_at`, `deleted_at`, `status`, `figures`, `created_at`, and `version` on register), is 400 `bad_request` (ADR 0034 D1).

### ServiceLine

Exists only inside a `ServiceContract`.

| Field | Type | Rules |
|---|---|---|
| service_type | `ServiceType` | `Cleaning` or `Drying`; values are only added (a storage fee, #24, may come later) |
| pricing | `ServicePricing` | `PerSack(price)`: cents per saca of 60 kg of the basis weight; `PerTon(price)`: cents per tonne of the basis weight; `PerSackPerMoisturePoint { price, base_moisture }`: only for `Drying`, cents per saca per moisture point above `base_moisture` (a percentage, `rust_decimal`, at most 3 decimal places, between 0 and 100, typed by the user, no default). Every price greater than 0, capped as every money input. `PerSackPerMoisturePoint` on `Cleaning` is 422 `invalid` on `pricing`. No moisture table (S2) |

### ServiceTicketLink

A ticket of the client linked to a service contract (S19: a ticket is linked to at most one service contract not removed).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| service_contract_id | `Uuid` | an open service contract of the company |
| ticket_id | `Uuid` | linkable, checked in this order (ADR 0034 D3): (1) `TicketDirectory::service_tickets` answers it (another company's, removed, or nonexistent: `ticket_not_linkable`); (2) inbound, not `third_party`, `Posted` in the stock, its owner (the partner linked to its `Producer` participant) is the contract's client, and its product (the product linked to its product alias) is the contract's product, else `ticket_not_linkable`; (3) not linked to another service contract not removed (`ticket_already_linked`; a unique index on `ticket_id`, a race is 409 `conflict`). A foreign ticket, linked or not, and a nonexistent id answer identical bodies, with no weight or moisture |
| statement_id | `Option<Uuid>` | the `Confirmed` statement that billed the ticket: set by statement confirm, cleared by statement reverse. With the unique `ticket_id`, it is the database's guarantee that a ticket is billed at most once |
| created_at | `DateTime<Utc>` | set in `new` |

- Link register takes 1 to 500 ticket ids, all or none: the first refused ticket answers its code with `ticket_id`.
- Unlink deletes the link only where `statement_id` is empty: none deleted is `ticket_billed`, or 404 when there is no link.

### ServiceStatement

A medição: the frozen bill of a set of linked tickets. Never edited.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| service_contract_id | `Uuid` | an open service contract at confirmation |
| issued_on | `NaiveDate` | not in the future; the receivable's due date counts from it |
| category_id | `Uuid` | an `Income` category of the company, not removed, chosen by the user (S13; `category_kind_mismatch` otherwise; another company's id answers as a nonexistent one); the screen proposes `Receita de limpeza` or `Receita de secagem` by the contract's lines |
| items | `Vec<ServiceStatementItem>` | at least one; one per ticket and line: `ticket_id`, the ticket's `scale_code` and `second_weighing_at` (copied at confirmation, never read live, so a statement keeps naming a ticket `weighing` later removed; ADR 0034 D13.1), `service_type`, `basis_weight_grams` (by the contract's `billing_basis` at confirmation), `measured_moisture` and `moisture_points` (only for `PerSackPerMoisturePoint`), the line's pricing copied, and `value` |
| total | `i64` | cents; the sum of the items' values; an `i64` overflow is 422 `invalid` |
| status | `ServiceStatementStatus` | `Confirmed` or `Reversed` |
| reversed_at | `Option<DateTime<Utc>>` | set by `reverse` |
| created_at | `DateTime<Utc>` | set in `new` |

- **Its receivable, on read** (ADR 0034 D13.4): `get` and `list` reuse the withdrawal answer's title summary (`TitleSummaryData`): `title_id`, `title_description`, `title_amount`, `title_status`, `title_overdue`, `title_next_due_on`, `title_installments_count`, and `title_has_settlements`, all `null` with no title; plus `received_amount` (cents settled on the title, 0 with none). Read in `finance` from the title found by its `origin`, one batched query per list page. `service_statement:read` shows them without `title:read`.
- **Basis weight:** `NetBeforeDiscounts`, `net_weight_kg × 1000` grams; `FinalAfterDiscounts`, `final_weight_grams`. A basis weight missing or ≤ 0 is `ticket_not_linkable` (never billed).
- **Values**, each computed in `i128` and rounded half up to the cent per ticket and line, then summed: `PerSack`, `grams × price / 60_000`; `PerTon`, `grams × price / 1_000_000`; `PerSackPerMoisturePoint`, `grams × price × points_milli / 60_000_000`, where `points_milli` = (measured moisture − `base_moisture`) × 1000, proportional, never below 0 (S12; 18,5% over 14% is 4,5 points). Example: a ticket at 18% with base 14% and R$ 1,00 per saca per point bills 4 × R$ 1,00 per saca of its basis weight.
- **Moisture:** the `measured_value` of the ticket's discount whose alias is marked `moisture` in `weighing` (S11; DiscountAlias in `crates/weighing/docs/linking.md`). On a `PerSackPerMoisturePoint` line: none is `ticket_without_moisture`; more than one marked discount carrying a value (#84 Q-2: a scale keeps several codes marked "Umidade"), a value above 100 (#84 Q-7, decided 2026-11-25), or a value below 0 (#84 Q-7.1, decided 2026-11-26: a negative reading is a scale error, treated like one above 100; rejected: accepting it, with points floored to 0 and R$ 0) is `ticket_moisture_ambiguous`. A value from 0 to 100, both included, is accepted (0 and 100 exactly too). Either way the ticket isn't billed on the drying line, nor on the contract's other lines, since a ticket is on one statement only; it is flagged for the user to fix the marks or the ticket at the scale (`weighing`), or to leave it out.
- A ticket is on at most one `Confirmed` statement (`ticket_billed`; its link's `statement_id`); a `Reversed` statement frees its tickets.
- A `Confirmed` statement with `total` above 0 has one receivable from the client, with origin `ServiceStatement(id)`, the statement's category, described `Prestação de serviço de {product} em {dd/mm/aaaa}` (`issued_on`), with one installment due by the contract's payment modality counted from `issued_on` (see Titles in `docs/stock-and-pricing.md`); a total of 0 generates no title. These titles are generated titles (`docs/titles-and-settlements.md`): title `remove` refuses them (`title_generated`), only the statement's reverse removes one; `origin_status` is the statement's status.
- **Changed after billing** (S10): a billed ticket later reverted in the stock, corrected, or removed in `weighing` never changes a statement. Computed on read for billed tickets only (not found, not `Posted`, or a basis weight different from the item's): contract `get` (`flagged_tickets`) and the links list (`changed_after_billing` per link) show it, and the user reverses the statement and bills again. It is never a preview or confirm flag; an unbilled ticket in that state is `ticket_not_linkable`.

### Withdrawal fee waiver

Decided by the user 2026-12-01 (W1; Q-W1 to Q-W4 at 10:38; Q-W5 to Q-W11 at 11:43; `docs/delivery/decisions.md`), replacing S7, #84 Q-6 and Q-9 (the per-contract switch "Isenta taxa de retirada" and its date "Isenta até", which no longer exist). The Settings fee is charged on every exit from a producer's balance (`docs/stock-and-pricing.md`, Applying a movement, step 4), so without a waiver a service client would pay twice. Design: ADR 0034 D15; the allocation follows the shared allocation pattern (ADR 0037, D0), one pattern for sales and withdrawals.

- **Automatic, limited to what was measured.** A withdrawal whose producer is the client of service contracts not removed (open or closed) of the withdrawal's product, dated inside their windows, is waived up to their remaining; what exceeds it pays the Settings fee like any producer's (the client may also store grain of its own). Client + product only: the harvest is not compared (Q-W8). Except a sócio's (#123 Q-2, decided 2026-12-02): while Settings `shareholder_withdrawals_fee_free` is on, a withdrawal whose producer is a sócio when it is created doesn't go through this waiver, takes no `WithdrawalWaiverAllocation`, and consumes no contract's remaining (see Sócios fee-free in `docs/purchases-sales-withdrawals.md`).
- **Same weight on both sides** (Q-W4): the net, dry and clean weight, after the moisture and impurity discounts, in sacas of 60 kg (grams internally): on the measured side each linked ticket's final weight (`final_weight_grams`, what it posted to the client's balance, #45); on the withdrawal side its `quantity` (its final weight). The contract's `billing_basis` is for statements only.
- **Measured** (Q-W1): the sum of the final weights of the inbound tickets linked to the contract and `Posted`, billed or not; it never waits for a statement, so a statement's confirm or reverse doesn't change it and never creates, changes, or removes a withdrawal fee or a shortfall charge. **Waived**: the sum of the contract's active waiver allocations whose withdrawal is `Pending` or `Priced` (a `Canceled` or `Reverted` withdrawal gives its sacas back, Q-W5; ADR 0037 D0 invariant 3). **Remaining** = measured − waived, may be below 0. All computed on read, never stored; the contract's `get` answers `waiver_balance`: `measured_quantity`, `waived_quantity`, `remaining_quantity` (grams, signed), and `until` (the window's last day); the detail shows them in sacas, a negative remaining with a warning and the contract's pending shortfall charges.
- **Window** (Q-W6): from `delivery_from` to `delivery_until` + 30 days, both included (period until 30/11: waived until 30/12, 31/12 pays). Closing or reopening the contract doesn't change it.
- **One withdrawal, fee only on the excess** (Q-W2; rejected: splitting it): see Withdrawal in `docs/purchases-sales-withdrawals.md`. Fully waived: `fee_per_sack` 0, `Priced`, no title, also without the Settings fee. Partly waived: `fee_per_sack` the Settings fee, valued on `charged_quantity` only, with its receivable; without the Settings fee, `Pending` as today.
- **FIFO with spill-over** (Q-W7; rejected: the excess pays while a newer contract has balance): the eligible contracts are taken oldest first by `(created_at, id)`, skipping those with no remaining; each takes min(its remaining, what is left of the withdrawal), one `WithdrawalWaiverAllocation` each, in that order (`position` 1, 2, ...). Example: A (older) remaining 40 sc, B remaining 100 sc, a withdrawal of 70 sc: A 40 sc, B 30 sc, fee 0.
- **Never recalculated** (Q-W3; rejected: charging past withdrawals again): only a withdrawal's creation reads the waiver and writes its allocations, which never change afterwards (no replace or correction for this use). Changing the contract's dates, closing, reopening, or removing it, linking, unlinking, or correcting a ticket never touch an existing withdrawal, which changes only through withdrawal `update` (the fee of the charged quantity) or `cancel`. A measured quantity that drops below the waived one produces shortfall charges (see WaiverShortfallCharge).
- **Concurrency**: ADR 0037 D0's: the withdrawal is created by the `System` (the inbox); at commit the covering contracts are locked `FOR UPDATE` in `id` order and their remaining checked again; a failure returns a retryable error and the inbox redelivers. Ticket link register and remove update the contract row and wait for that lock. The waiver doesn't bump the contract's `version` (ADR 0034 D15).
- **Other producers' storage withdrawals are unchanged.**

### WithdrawalWaiverAllocation

A share of a withdrawal waived by one service contract: the second use of the shared allocation pattern (ADR 0037, D0; `finance.sale_allocations` is the first), a child of the `Withdrawal` aggregate. Columns, indexes, invariants, the shared value object and the deferred sum trigger are ADR 0037 D0's; only the two foreign keys are named here.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | v7 |
| company_id | `Uuid` | the withdrawal's |
| withdrawal_id | `Uuid` | the source |
| service_contract_id | `Uuid` | the target: a service contract of the company, not removed, of the withdrawal's producer and product, whose window covers `withdrawn_on`, with a remaining ≥ the share at commit |
| quantity | `i64` | grams, > 0; Σ of a withdrawal's active shares ≤ its `quantity` |
| position | `i16` | the FIFO order of the covering contracts, from 1 |
| created_at / created_by | | `created_by` empty (the `System`) |
| ended_at, ended_by, end_reason, correction_note | | ADR 0037 D0's; never set for this use (shares are written once) |

Mirrors on the withdrawal (ADR 0037 D0 invariant 5), written only by the aggregate from the shares, never read for a rule: `waived_quantity` (Σ) and `waived_by_service_contract_id` (position 1).

### WaiverShortfallCharge

Cobrança pendente por isenção excedida: a fee owed on sacas that left with the waiver beyond what is now measured (Q-W3), approved or dismissed by finance by hand; nothing is charged until then.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| service_contract_id | `Uuid` | the contract whose remaining went below 0 |
| partner_id / product_id | `Uuid` | the contract's client and product, copied at creation |
| quantity | `i64` | grams, > 0 (see Leveling) |
| origin | `ShortfallOrigin` | `TicketUnlinked` ("Ticket desvinculado") or `TicketCorrected` ("Peso do ticket corrigido") |
| ticket_id | `Uuid` | the ticket whose unlink or correction created it |
| fee_per_sack | `Option<i64>` | cents; the Settings `drying_cleaning_fee_per_sack` copied at creation, `None` when unset; approval may change it (Q-W10) |
| status | `ShortfallChargeStatus` | `Pending`, `Approved`, `Dismissed`, or `Canceled`; all but `Pending` are final |
| due_on | `Option<NaiveDate>` | set on approval (Q-W10, Q-W12): proposed as the approval date plus the Settings `shortfall_charge_term_business_days` ("Prazo da cobrança de isenção", see `docs/board-price-and-settings.md`) applied with `add_business_days` (the receiving capacity's business-day rule); the approval date when unset; editable, not before the approval date |
| decided_by / decided_at | `Option<Uuid>` / `Option<DateTime<Utc>>` | who approved, dismissed, or canceled it (empty for the `System`), and when; set with the status |
| reason | `Option<String>` | required on dismiss (1 to 500 characters, trimmed, the notes' rule; personal data); on an automatic cancel, the system's cause (see Leveling) |
| reductions | history | each automatic reduction of a `Pending` charge (Q-W15): quantity before and after, when, the actor (who linked, or the `System`), and the cause (see Leveling); the storage is ADR 0034 D15's |
| created_by | `Option<Uuid>` | who unlinked; empty for the `System` (a correction at the scale) |
| version | `i64` | optimistic concurrency |
| created_at | `DateTime<Utc>` | |

- **Leveling** (Q-W3, Q-W9, Q-W11, Q-W14, Q-W15): per contract, uncovered = max(0, waived − measured) and covered = Σ `quantity` of its charges `Pending`, `Approved`, or `Dismissed` (Q-W14: dismissed sacas are never charged again). After every change of its measured or waived quantity, in the same transaction, the system levels them: uncovered above covered creates one `Pending` charge for the difference; uncovered below covered, whatever the cause and whatever ticket created the charges (Q-W15), takes the contract's `Pending` charges newest first until covered = uncovered: a charge no longer needed at all is `Canceled`; when the drop left is smaller than the charge, the charge is **reduced** to the part still uncovered and stays `Pending` (same id, origin and ticket; the reduction recorded with its cause), never canceled and recreated. Causes, stored as a code and shown with its text (approved by the user 2026-12-02, #84 Q29): `ticket_linked` "Novo ticket vinculado ao contrato" (any ticket linked to the contract, one unlinked before included), `ticket_corrected_up` "Peso do ticket corrigido para cima" (a correction up or a repost), `withdrawal_canceled` "Retirada isenta cancelada" and `withdrawal_reversed` "Retirada isenta estornada" (a waived withdrawal canceled or reverted gives its sacas back, Q-W5). `Approved` and `Dismissed` charges never change. So repeated corrections never charge the same sacas twice.
- **What changes the measured quantity**: ticket link remove (`TicketUnlinked`, the screen warns before with the ticket's final weight and `waiver_balance`; the unlink's own rules are unchanged, only unbilled tickets) and ticket link register (relink, may cancel); a linked ticket's final weight corrected downward or upward at the scale (`TicketCorrected`, by the `System` from `inventory`'s `MovementRegistered`, see `docs/stock-and-pricing.md`, step 6). A linked ticket reverted or removed at the scale (Q-W13) is a correction of its weight down to 0 (`TicketCorrected`, the `System`); its later repost is an upward correction. A waived withdrawal canceled or reverted lowers the waived quantity (Q-W5) and levels in the same transaction.
- **Approved** (owner or `withdrawal:update`, with `version`, optional `fee_per_sack` (required when the charge has none), optional `due_on`): one receivable from the client, origin `WaiverShortfallCharge(id)`, system category `DryingCleaningFee`, described `Taxa de secagem e limpeza de {product}: isenção excedida em {dd/mm/aaaa}` (the approval's date in Brasília), one installment due on `due_on`, value `quantity × fee_per_sack / 60_000` in `i128`, half up; a value of 0 creates no title. A generated title: title `remove` refuses it (`title_generated`); `origin_status` is the charge's status.
- **Dismissed** (owner or `withdrawal:update`, with `version` and a written `reason`): nothing is charged.
- No withdrawal changes in any case.

### Number and signed copy

- **Number:** the rules of Contract number in `docs/contracts.md` (trimmed, 1 to 30 characters, no control characters, unique among the company's service contracts not removed compared without case, changeable at any time, also when closed, never back to `null`; not personal data). A repeated number is 409 `service_contract_number_in_use`, with the pattern of `contract_number_in_use`.
- **Sequence** (#84 Q-1 (a), decided 2026-11-25; ADR 0034 D4): a sequence of its own per company and year, as partner contracts have: a company's sale `001/2026` and service contract `001/2026` are two documents, and the screens show the label "Contrato de prestação de serviço", carried as `label` in every service contract answer (register, get, list, update, close, reopen) and in the next-number answer (ADR 0034 D4, D13.10). The suggestion is the highest sequence in the system's format (`NNN/AAAA`) among the company's service contracts of that year, removed ones included, plus 1, `001/{year}` when there is none; the year, the format, typed numbers that count, and removed numbers never suggested again follow Contract number in `docs/contracts.md`. `register` without `number` takes the suggestion under a transaction-level advisory lock on `finance.contract_number:<company_id>:service_contract:<year>`, checks it again inside the transaction, and retries up to 5 times before the generic 409 `conflict`. `GET /service-contracts/next-number` answers the suggestion (`{ "data": { "number": "005/2026", "label": "Contrato de prestação de serviço" } }`), read-only; the number saved may be a later one.
- **Signed copies and `signed`:** stored in a table of their own, `finance.service_contract_attachments`, with the columns, `CHECK`s, limits and rules of `finance.contract_attachments`, `original_name` included (ADR 0016 D14; ADR 0034 D4), keys `finance/<company_id>/<attachment_id>[.preview]`; the rules of `docs/contract-attachments.md` (types, limits, 10 per contract, `file_name` `contrato-<número>-<n>.<ext>`, sending, viewing, removal, the `signed` mark and the list filter `signed`, the home count pattern, audit `finance.service_contract_attachment.create`/`.remove`, personal data), applied to a service contract: sending and removing with owner or `service_contract:update`, viewing with owner or `service_contract:read`; removing the service contract removes its attachments as contract `remove` does; export under `financeiro/contratos-assinados/servico/`.

### Value objects

- `ServiceType`: `Cleaning` or `Drying`. Stored as `cleaning` / `drying`.
- `ServicePricing`: `PerSack(price)`, `PerTon(price)`, or `PerSackPerMoisturePoint { price, base_moisture }`. Stored as `pricing` (`per_sack` / `per_ton` / `per_sack_per_moisture_point`), `price`, and `base_moisture` (`NUMERIC(6,3)`, only for the last, tied by a `CHECK`).
- `BillingBasis`: `NetBeforeDiscounts` or `FinalAfterDiscounts`. Stored as `net_before_discounts` / `final_after_discounts`.
- `ServiceStatementStatus`: `Confirmed` or `Reversed`. Stored as `confirmed` / `reversed`.
- `ShortfallChargeStatus`: `Pending`, `Approved`, `Dismissed`, or `Canceled`. Stored as `pending` / `approved` / `dismissed` / `canceled`.
- `ShortfallOrigin`: `TicketUnlinked` or `TicketCorrected`. Stored as `ticket_unlinked` / `ticket_corrected`.

## Usecases

Routes: `/service-contracts`, `/service-contracts/next-number`, `/waiver-shortfall-charges` (with `/{id}/approve` and `/dismiss`), `/service-contracts/{id}/close` and `/reopen`, `/service-contracts/{id}/tickets` (links), `/service-contracts/{id}/ticket-suggestions`, `/service-contracts/{id}/attachments`, `/service-statements`; `GrainMerchant` only.

| Usecase | Who can | Rules |
|---|---|---|
| service contract register | owner or `service_contract:create` | see ServiceContract and ServiceLine; without `number`, the suggestion (see Number and signed copy); when the company has no service contract row at all (removed ones included), it also creates `Receita de limpeza` and `Receita de secagem` in its transaction (`docs/categories-and-report.md`) |
| service contract get / list | owner or `service_contract:read` | with the computed figures: billed quantity (each billed ticket's basis weight, counted once even when billed on two lines), billed amount (the `Confirmed` statements' totals), received (settled on their titles), open, progress against `estimated_quantity`, `signed`; each with `partner_name`, `product_name`, and `harvest_name` beside the ids, and its `lines` (one batched call per page to `PartnerDirectory.names`, `ProductCatalog.find`, and `HarvestCatalog.find`; ADR 0034 D13.5); `get` also carries `flagged_tickets` (changed after billing, each with the item's copied `scale_code` and the link's `statement_id`), over at most the first 1 000 billed links by `(created_at, id)`, with `flagged_truncated` when it stopped early; filters: `partner_id`, `product_id`, `harvest_id`, open or closed, `number`, `signed`; ordered by `created_at DESC, id DESC` |
| service contract next number | owner or `service_contract:create` | `GET /service-contracts/next-number`: the suggestion (see Number and signed copy); read-only |
| service contract update | owner or `service_contract:update` | carries `version`; the number at any time; on a closed contract, only it changes (other fields echoed unchanged are accepted; a changed value of any other field is 422 `service_contract_closed` with that field); `partner_id` and `product_id` only while it has no link (`service_contract_in_use`); while it has no `Confirmed` statement, every other field, `lines` as the full set; after, only `notes`, `delivery_until` (not before `delivery_from`), and `estimated_quantity` (`service_contract_billed` otherwise); an update that changes nothing writes nothing |
| service contract close | owner or `service_contract:update` | `CloseServiceContractUseCase`: sets `closed_at`; allowed with linked unbilled tickets (the screen warns) |
| service contract reopen | owner or `service_contract:update` | `ReopenServiceContractUseCase`, `POST /service-contracts/{id}/reopen` with `{ version }` (#84 Q-5 (b); ADR 0034 D13.7): clears `closed_at` and bumps `version`; a contract not closed is 422 `service_contract_open`; audited with who reopened as the actor |
| service contract remove | owner or `service_contract:delete` | only with no linked ticket and no statement (`service_contract_in_use`) |
| ticket link list | owner or `service_contract:read` | paginated (`per_page` ≤ 100); filter `billed=true|false` (`statement_id` set or empty; ADR 0034 D13.3); each link with `changed_after_billing` |
| ticket link register | owner or `service_contract:update` | 1 to 500 ticket ids at once (see ServiceTicketLink); all or none; on a closed contract, 422 `service_contract_closed` |
| ticket link remove | owner or `service_contract:update` | see ServiceTicketLink (`ticket_billed`); in the same commit, the leveling of the shortfall charges (see WaiverShortfallCharge); answers 200 `{ data: { shortfall_charge } }`, the charge created as the charge `get` answers it, `null` when none; the screen warns before confirming with the ticket's final weight and the contract's `waiver_balance` |
| shortfall charge list / get | owner or `withdrawal:read` (Q-W10) | `GET /waiver-shortfall-charges` and `/{id}`: filters `status`, `service_contract_id`, `partner_id`; ordered by `created_at DESC, id DESC`; with the contract's number, `partner_name`, `product_name`, the value, the origin, who created and decided, the reason, and the receivable's title summary when approved (`title:read` not needed, as a withdrawal) |
| shortfall charge approve | owner or `withdrawal:update` (Q-W10) | `POST /waiver-shortfall-charges/{id}/approve` with `version`, optional `fee_per_sack` (required when the charge has none, `invalid` otherwise; > 0, capped as money) and optional `due_on` (not before today in Brasília, `invalid` otherwise): `Approved` with `decided_by`/`decided_at`/`due_on`, and its receivable, in one commit |
| shortfall charge dismiss | owner or `withdrawal:update` (Q-W10) | `POST /waiver-shortfall-charges/{id}/dismiss` with `version` and `reason` (required; `invalid` on `reason` when missing or blank): `Dismissed` with `decided_by`/`decided_at`/`reason` |
| ticket suggestions | owner or `service_contract:read` | the client's linkable tickets (posted, filtered in `weighing`), not linked to any service contract, with `second_weighing_at` in the contract's period (Brasília dates); cursor paging (`after`, `limit` ≤ 100, `next_cursor`, `null` at the end; a page may be short, the cursor always moves on); changes nothing; nothing is linked until the user confirms |
| statement preview | owner or `service_statement:create` | `PreviewServiceStatementUseCase`, `POST /service-statements/preview`: for the given contract and `ticket_ids` (1 to 500), or a period (its linked unbilled tickets weighed in it, Brasília dates, at most 500 by `(second_weighing_at, id)`, `truncated` when there are more): `contract_version`, the items, the flags per ticket (`ticket_not_linkable`, `ticket_not_linked`, `ticket_billed`, `ticket_without_moisture`, `ticket_moisture_ambiguous`; each with the ticket's `scale_code` and `second_weighing_at` only when the ticket is linked to this contract; every other id gets `null` for both: another company's, a removed one (the company's own included), a nonexistent one, and a company ticket not linked to this contract (`ticket_not_linked`), so the preview shows no ticket data beyond the links and those bodies stay identical; ADR 0034 D13.1), the billable `ticket_ids`, and the total, exactly as confirm would compute them; changes nothing |
| statement register (confirm) | owner or `service_statement:create` | carries the contract, `contract_version` (from the preview), `ticket_ids` only (1 to 500, the preview's billable list; never a period, so confirm bills exactly what was seen), `issued_on`, `category_id`, and the preview's `total`; recomputes; see Errors of preview, confirm, and link; in one commit: the contract's version CAS (open, not removed), the links' `statement_id` set (a row count different from the tickets is `statement_changed`), the statement and its items, its receivable, and an `ActionPerformed` |
| statement get / list | owner or `service_statement:read` | filters: `service_contract_id`, `partner_id`, status, a period by `issued_on` |
| statement reverse | owner or `service_statement:delete` | `ReverseServiceStatementUseCase`, `POST /service-statements/{id}/reverse`: a `Reversed` statement is 422 `statement_reversed`; a receivable with a settlement is 422 `title_has_settlements`; allowed on a closed contract; in one commit: the contract's version CAS, the title removed with its own version CAS (a settlement in between is 409 `conflict`), the statement `Reversed` (kept) with `reversed_at`, its links' `statement_id` cleared, so its tickets are free to bill again |

`contract:*` gives no access to service contracts, and `service_*` none to purchase or sale contracts (S14).

### Errors of preview, confirm, and link

- **409 `statement_changed`** only when the recomputed total differs from the preview's, or `contract_version` is stale (the contract, its links, or its statements changed since the preview). Nothing is written.
- **Otherwise 422 with `error.ticket_id`** and the first refused ticket's code: `ticket_not_linkable`, `ticket_not_linked` (same company, but not linked to this contract), `ticket_already_linked`, `ticket_billed`, `ticket_without_moisture`, `ticket_moisture_ambiguous`, checked in the order of ServiceTicketLink. Link and confirm 422s carry only `ticket_id` (the screen names the ticket from the preview it already has); only the preview's flags carry `scale_code` and `second_weighing_at`.
- **422 `service_contract_closed`** when the contract is closed.

### Codes and texts

422: `ticket_not_linkable`, `ticket_not_linked`, `ticket_already_linked`, `ticket_billed`, `ticket_without_moisture`, `ticket_moisture_ambiguous` (two marked moisture discounts with a value, or a moisture above 100 or below 0; #84 Q-2, Q-7, Q-7.1), `service_contract_billed`, `service_contract_in_use`, `service_contract_closed`, `service_contract_open` (reopen of a contract not closed), `statement_reversed`, `title_has_settlements`, `shortfall_charge_decided` (approve or dismiss of a charge not `Pending`), and `invalid` with `field`. 409: `statement_changed`, `service_contract_number_in_use`, `conflict`. Texts come from `ux-ui-designer`, approved by the user before they are written here. Provisional proposals, not approved:

| Code | Proposed text (pt-BR) |
|---|---|
| `service_contract_closed` | "Este contrato de serviço está encerrado e não aceita novos tickets nem medições. Reabra o contrato para cobrar de novo." |
| `service_contract_open` | "Este contrato de serviço já está aberto." |
| `ticket_moisture_ambiguous` | "Não foi possível ler a umidade deste ticket: há mais de um desconto marcado como umidade ou o valor está fora de 0 a 100%. Corrija na balança para cobrar a secagem." (approved by the user, 2026-11-27) |
| `ticket_not_linked` | "Este ticket não está vinculado a este contrato de serviço." |
| `statement_reversed` | "Esta medição já foi estornada." |
| `shortfall_charge_decided` | "Esta cobrança já foi aprovada ou dispensada." |
| warning before an unlink that turns the remaining negative | "O saldo de isenção ficará negativo em {x} sc. Será criada uma cobrança pendente da taxa de retirada sobre essa diferença, para o financeiro aprovar ou dispensar." |
| negative remaining on the contract | "Saldo de isenção negativo: {x} sc retiradas sem taxa além do medido." |
| `service_contract_in_use` | "Este contrato de serviço tem tickets vinculados. Desvincule os tickets antes de trocar o cliente ou o produto, ou de remover o contrato." |

## Audit

Each in the write's transaction; the client in `subject_ids`; `/notes` in `personal_fields` on every record, `update` included (the convention of contract `update`), and an attachment's `/original_name`; the number and prices are not personal data.

| Action | Entity (id) | Notes |
|---|---|---|
| `finance.service_contract.register` / `.update` / `.close` / `.reopen` / `.remove` | `service_contract` | the full contract with its lines; `update`, `close`, and `reopen` before and after (records written before W1 keep the waiver fields they had); the actor is who closed or reopened; a no-op writes nothing |
| `finance.service_ticket_link.register` / `.remove` | `service_contract` (the contract's id) | one record per call, the ticket ids in `after` |
| `finance.service_statement.register` / `.reverse` | `service_statement` | the statement with its items (their copied `scale_code` and `second_weighing_at` included, not personal data) and the title's id |
| `finance.service_contract_attachment.create` / `.remove` | `service_contract_attachment` | as `finance.contract_attachment.*` |
| `finance.waiver_shortfall_charge.register` / `.approve` / `.dismiss` / `.cancel` / `.reduce` | `waiver_shortfall_charge` | the charge, before and after (`/reason` in `personal_fields`); `register`, `.cancel` and `.reduce` (Q-W15, with its cause) in the transaction that changed the measured or waived quantity, the actor who linked or unlinked, or the `System` for a correction at the scale; `approve` with the title's id; the actor is who decided |
| `finance.category.register_defaults` | `category` | the existing action; only for the suggested categories actually inserted (`docs/categories-and-report.md`) |

A withdrawal's `finance.withdrawal.register` record carries its waiver allocations (contract, quantity, position), `waived_by_service_contract_id`, `waived_quantity`, and `charged_quantity`.

## Export and purge

- `export_company` adds `contratos_de_servico.csv` (its two old waiver columns stay until release B drops them, ADR 0034 D15.9), `linhas_dos_contratos_de_servico.csv`, `tickets_dos_contratos_de_servico.csv` (with `statement_id`, and "Peso medido (kg)" last), `medicoes.csv`, `itens_das_medicoes.csv` (with each item's copied `scale_code` and `second_weighing_at`), `anexos_dos_contratos_de_servico.csv`, `alocacoes_de_isencao_das_retiradas.csv` (the waiver allocations, ADR 0037 D0's columns), `cobrancas_de_isencao_excedida.csv` (every field of the charges, the status as `Pendente`, `Aprovada`, `Dispensada`, or `Cancelada`, the causes as their texts; `Motivo` is free text, personal data), `reducoes_das_cobrancas_de_isencao.csv` (every field of the reductions, one row each, the cause as its text) and the signed copies (see Number and signed copy); `retiradas.csv` gains `waived_by_service_contract_id`, then "Quantidade isenta (kg)" and "Quantidade cobrada (kg)", as its last columns; `configuracoes.csv` gains "Prazo da cobrança de isenção (dias úteis)". Stored data only, each table read in pages by keyset on its primary key.
- `CompanyPurged` deletes `finance/<company_id>/` first, as today; then, after the withdrawals and before the categories, `waiver_shortfall_charges`, `withdrawal_waiver_allocations`, `service_statement_items`, `service_ticket_links`, `service_statements`, `service_contract_attachments`, `service_lines`, `service_contracts`, in that order. No withdrawal is updated (they are already deleted). The purge's counts include the eight tables.
- `PartnerPurged` is not consumed (`docs/integration.md`): the rows keep the partner id as history; the audit anonymizes.

## Tables

| Table | Description |
|---|---|
| `finance.service_contracts` | service contracts; `version`; `UNIQUE (id, company_id)`; `number` unique `(company_id, lower(number))` among those not removed, 1 to 30 characters; `CHECK`s on `billing_basis`, `payment_modality` (no `on_fixation`), the term (exactly one of days ≥ 0 or date for `term`, neither for `on_delivery`), the dates, and `estimated_quantity > 0`; indexes on `(company_id, created_at DESC, id DESC)` and `(company_id, partner_id)`. W1 (2026-12-01) drops `waives_withdrawal_fee`, `waives_withdrawal_fee_until`, their `CHECK`s, and the waiver's partial index (approved by the user; production had 1 contract, waiver off); the waiver's lookup index is the Architect's (ADR 0034 addendum) |
| `finance.service_lines` | the lines; `company_id`; primary key `(service_contract_id, service_type)`; foreign key `(service_contract_id, company_id)`; `CHECK`s on the type, the pricing, `price > 0`, and `base_moisture` (0 to 100, set only for `per_sack_per_moisture_point`, which only `drying` takes) |
| `finance.service_ticket_links` | links; `company_id`; unique `ticket_id`; foreign key `(service_contract_id, company_id)`; `statement_id` nullable, foreign key `(statement_id, service_contract_id)` to the statements, so a link's statement belongs to its contract; indexes on `service_contract_id`, `statement_id`, and `service_contract_id` where `statement_id` is empty |
| `finance.service_statements` | statements; `UNIQUE (id, company_id)` and `UNIQUE (id, service_contract_id)`; foreign keys `(service_contract_id, company_id)` and `category_id`; `CHECK`s on the status, `reversed_at` set iff reversed, `total >= 0`; indexes on `(company_id, issued_on DESC, id DESC)` and `service_contract_id` |
| `finance.service_statement_items` | the items; `company_id`; primary key `(statement_id, ticket_id, service_type)`; foreign key `(statement_id, company_id)`; `scale_code` and `second_weighing_at` `NOT NULL`, copied from the ticket at confirmation; the line's `CHECK`s on the copied pricing; the moisture fields set iff per point, `moisture_points >= 0`; `basis_weight_grams > 0`, `value >= 0`; index on `ticket_id` |
| `finance.waiver_shortfall_charges` | the shortfall charges; `version`; `UNIQUE (id, company_id)`; foreign key `(service_contract_id, company_id)`; `CHECK`s on the status and the origin, `quantity > 0`, `fee_per_sack > 0` when set, `decided_at` set iff not pending, `fee_per_sack` and `due_on` set when approved, `reason` set when dismissed or canceled; indexes on `(company_id, created_at DESC, id DESC)` and `(service_contract_id) WHERE status = 'pending'` |
| `finance.withdrawal_waiver_allocations` | the waiver allocations: ADR 0037 D0's columns, indexes and deferred sum trigger (`finance.check_allocations_within_source()`, created once by whichever use is built first), with `withdrawal_id` and `service_contract_id` (composite foreign keys with `company_id`) |
| `finance.service_contract_attachments` | the signed copies; `company_id`; foreign key `(service_contract_id, company_id)`; every `CHECK` of `finance.contract_attachments` (kind and content type, `sha256` format, `size_bytes > 0`, the removal pair, `original_name` 1 to 255 and cleared on removal); index on `service_contract_id`; unique `(service_contract_id, sha256)` among those not removed |

All new tables, plus the new nullable column `finance.withdrawals.waived_by_service_contract_id` (foreign key `(waived_by_service_contract_id, company_id)`) and, with W1, `finance.withdrawals.waived_quantity` (`BIGINT NOT NULL DEFAULT 0`, `CHECK` between 0 and `quantity`; a mirror of the allocations' sum; existing rows read 0 with no backfill; `charged_quantity` is derived, never stored) and `finance.withdrawal_waiver_allocations`; `titles.origin` only gains `service_statement` and `waiver_shortfall_charge`. No existing table, row, or `CHECK` is narrowed, except W1's approved drop of the two waiver columns of `finance.service_contracts`.
