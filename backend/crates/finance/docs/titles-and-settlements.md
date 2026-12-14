# Titles, installments, and settlements

## Entities

### Title

Aggregate: loaded and saved together with its installments, with a `version` (see Concurrency in `backend/docs/database.md`).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| kind | `TitleKind` | `Payable` or `Receivable` |
| partner_id | `Option<Uuid>` | who pays or gets paid; must exist in the company (`PartnerDirectory`). Optional only on a manual payable (kind `Payable` and origin `Manual`): the member may leave "Pagar a" empty for an energy bill, a tax, or a fee, and the screens show "Sem favorecido" (the API answers `null`). A receivable and every generated payable (any other origin) keep their partner: `new` answers `DomainError::Invalid` on `partner_id` without it, and a generated title never changes its partner. The database enforces it with `titles_partner_check` (`partner_id IS NOT NULL OR (kind = 'payable' AND origin = 'manual')`), widened by ADR 0025 for the inter-company origins, which never have a partner (`docs/intercompany-payments.md`) |
| description | `String` | required |
| category_id | `Uuid` | an `Expense` category for a payable, an `Income` one for a receivable (`DomainError::Rule` with code `category_kind_mismatch`); a generated title gets its system category (see Category in `docs/categories-and-report.md`) |
| origin | `TitleOrigin` | `Manual`, or the operation that generated it: `Purchase(id)`, `Sale(id)`, `Fixation(id)`, `Withdrawal(id)`, `Freight(id)`, `InputPurchase(id)`, `Brokerage(id)`, `MonthlyWithholding(id)`, or `EmployeePayment(id)` |
| installments | `Vec<Installment>` | at least one |
| purchase_request_id | `Option<Uuid>` | only on a manual payable: the `procurement` purchase request it is the expense of; set only by `register` (see `docs/purchase-request-expenses.md`) |
| fiscal_invoice_id | `Option<Uuid>` | only on a manual title: the `fiscal` note whose duplicatas made it; set only by `CreateTitleFromFiscalNoteUseCase`, kept by `update` (see `docs/titles-from-fiscal-notes.md`) |
| planting_id | `Option<Uuid>` | only on a manual payable: the `farming` plantio (a talhão in a safra) it is an expense of; set, changed, or cleared by `register` and `update` (see `docs/planting-expenses.md`) |
| version | `i64` | concurrency control |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

`amount()` is the sum of the installments. A title whose origin isn't `Manual` is a generated title; an operation generates at most one title, and the operation doesn't keep the title's id: it is found by its origin.

### Installment

Exists only inside a `Title`.

| Field | Type | Rules |
|---|---|---|
| number | `i16` | 1, 2, 3... in due date order |
| due_on | `NaiveDate` | |
| amount | `i64` | cents; greater than 0 |
| settled | `i64` | the sum of its settlements not removed; never above `amount` |

Its status is computed: `Open` (nothing settled), `Partial`, or `Settled`; it is overdue when not settled and `due_on` is before today.

### Settlement

A payment of an installment (baixa).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| title_id | `Uuid` | |
| installment_number | `i16` | |
| account_id | `Uuid` | an account of the company, not removed |
| amount | `i64` | cents; greater than 0; at most what the installment still owes |
| interest | `i64` | cents (juros e multa); greater than or equal to 0 |
| discount | `i64` | cents; greater than or equal to 0 |
| settled_on | `NaiveDate` | |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` (estorno da baixa), which also removes its transaction |

Each settlement creates one transaction, with origin `Settlement`: `In` for a receivable, `Out` for a payable, of `amount + interest - discount`, which must be greater than 0.

An **offset** (compensação) of a barter settles a receivable and a payable of the same partner together, for the same amount, with no account and no account movement; reversing one reverses the other (see Barter in `docs/contracts.md`).

**Technical design of the offset** (accepted in `docs/adr/0003-barter-offset.md` at the repository root, built):

- A settlement has a `kind` (`SettlementKind`): `Payment { account_id }`, every settlement above, or `Offset { offset_id }`: no account, `interest` and `discount` 0, no transaction, no `account.check_date`. `Title::settle` and `unsettle` are the same for both, so `has_settlements()` and every guard on it see offsets.
- `Offset` (aggregate): `id`, `company_id`, `contract_id`, `sale_id`, `amount`, `settled_on` (the sale's date), its settlements (one on the sale's receivable, one or more on the payables' installments, each side summing `amount`), `created_at`, `deleted_at`. `Offset::plan` (pure) takes `min(receivable open, barter left, payables open)`, the payables' installments oldest `due_on` first.
- Settlement `remove` of either side of an offset reverses the whole offset in one commit (`finance.offset.remove`), with `settlement:delete`.
- ADR 0025 adds the kind `Intercompany { payment_id }`: B's settlement paid with an account another company offered, with no account and no transaction in B (interest and discount allowed). It is removed or corrected only through its payment (`settlement_intercompany`); see `docs/intercompany-payments.md`, which also has the inter-company titles (origins `intercompany_receivable`/`intercompany_payable`, no partner, category fixed: `title_category_fixed`).
- Routes: each settlement carries `kind` (`payment` / `offset`), `account_id` (`null` for an offset), and `offset` (`id`, `contract_id`, `sale_id`; `null` for a payment); the screen labels an offset "Compensado na troca". `GET /settlements?account_id=` never returns offsets.

### Encontro de contas (#126)

Decided by the user on 2026-12-10, not built (spec `docs/product/features/offset-settlement.md` at the repository root; design: an ADR generalizing ADR 0003, still to write, after the Architect's evaluation of one model for compensating without a bank account, with the sócio's current account and #71's customer credit; code only after it is approved and after #123 ships). An offset outside the barter, recorded by a member: one payable installment and one receivable installment settled against each other. Q-16 to Q-18 answered by the user on 2026-12-14; nothing open.

- **What it is:** one offset record and two settlements of kind `Offset`, one on each installment, same amount and same `settled_on`, no account, no transaction, `interest` and `discount` 0 (no interest, fine, or discount). One installment per side; several installments need several encontros. Every existing guard on `has_settlements()` sees it.
- **Who can:** owner or `settlement:create` to record it; owner or `settlement:delete` to reverse it. No permission of its own.
- **The titles:** one `Payable` and one `Receivable` ("Escolha uma conta a pagar e uma conta a receber."), of the same company, not removed, with the **same partner** ("As duas contas precisam ser do mesmo parceiro."; a title without a partner, a payee-less payable or an inter-company title, is refused the same way). Any origin except `EmployeePayment` and `MonthlyWithholding` ("Esta conta não pode entrar em um encontro de contas."); any categories, plantios, or purchase requests, each title keeping its own. **A sócio's titles** (Q-17, 2026-12-14): a title whose partner is in `Settings.shareholder_ids` when the encontro is recorded is refused on either side, "Encontro de contas de sócio é feito na conta corrente do sócio.", from the release on, also while the sócio's current account (`docs/product/features/partner-current-account.md`, #128) isn't built; the candidates leave his titles out; an encontro recorded before the partner became a sócio stays and can still be reversed.
- **Amount:** greater than 0, at most the open amount of each installment (`settlement_exceeds_installment`), within the money cap; what is left stays open. A purchase's payable is the producer's net (see `docs/withholdings.md`), so a purchase with Funrural is offset by its net and its month's withheld-tax payable stays owed.
- **Date:** the agreement's, typed by the user, required ("Informe a data do acordo."); never filled from an NF, a purchase, or a due date; today (Brasília) or earlier ("A data do acordo não pode ser depois de hoje.", proposed); not inside a month the company closed, as `docs/product/features/period-close.md` (at the repository root, specified in parallel) defines it, which this rule depends on; an account's own close never applies, since an encontro has no account (Q-18, 2026-12-14).
- **Reason:** required ("Informe o motivo do encontro de contas."), under the module's text rules (trimmed, at most 200 characters, no control character); shown on both titles' settlements; personal in the audit.
- **Reversal:** the estorno of either settlement, with a **required reason** (it has no bank statement as evidence; "Informe o motivo do estorno.", proposed; same text rules), reverses both settlements and the offset in one commit, marking them removed (never deleted); the reason is kept with the offset and audited. A barter offset's estorno keeps its rule (no reason). Correction in place is refused (`settlement_is_offset`). The reversal of an encontro dated in a month the company closed is refused with the same closed-period error as its create, following period-close's rule for the estorno of a settlement (Q-18).
- **Origin operations:** reverting, canceling, or removing, through a `finance` usecase, the operation that generated a title with a live encontro is refused: "Estorne o encontro de contas primeiro." No automatic reversal; an encontro is never left without its origin. **Undo started outside `finance`** (Q-16 (a), 2026-12-14): `weighing`'s ticket `revert` and `inventory`'s manual reversal ask `finance`, through a port over a new query (whether the operation's title has a live encontro; names: the Architect), and refuse with the same text before the stock moves; the scale's automatic reversal counts such a ticket as linked (review). When a stock `Reversal` still reaches `finance` already applied (a race), the fallback holds: the operation becomes `Reverted`, its title and the encontro stay unchanged, and the operation is listed for review, "Operação desfeita no estoque com encontro de contas ativo: confira o encontro." (proposed).
- **Money and figures:** no account balance or statement changes; the receiving capacity's "Caixa" is unchanged, and its open-title figures follow the titles. The category report's `done` and the expense report's `paid` count it on `settled_on`, and each shows it apart: "Pago por encontro de contas" / "Recebido por encontro de contas" (proposed), next to the barter's "Pago em troca" (today's `offset_paid`); a barter offset never counts in the encontro's figure, an encontro never in a contract's barter figures.
- **Agreement:** optional; one document of type `contrato`, linked to both settlements, uploaded right after saving; `contrato` is accepted on an offset's settlement (a widened CHECK; see `docs/documents.md`), retained 5 years like the other types; comprovante and recibo stay refused on offsets, and an offset never counts for the receipt indicators.
- **Screens:** label "Encontro de contas" and "Compensado com a conta a receber "{descrição}", parcela {n}" (or "a conta a pagar"), linking to the other title, then "Motivo: {motivo}"; the barter keeps "Compensado na troca". Dialog: button "Encontro de contas", title "Encontro de contas com {parceiro}", fields "Valor", "Data do acordo", "Motivo", "Acordo (opcional)", confirmation "As duas contas serão baixadas em {valor}, sem movimentar conta bancária ou caixa."; reversal "Estornar o encontro de contas? As baixas das duas contas serão estornadas."
- **Export:** `baixas.csv` type "Encontro de contas" with the offset's id and no account; `compensacoes.csv` adds the reason, both titles, and the reversal's reason.
- **Audit:** create and reversal recorded with the offset, both settlements and titles, amount, date, the reasons (personal), the partner as subject.
- **Assistant:** preview and confirmation as every write (a `write_s` with its enricher; `closed` until the enricher exists).
- **Company kinds:** farm and grain merchant.
- **Storage:** only widens; existing rows and the barter's offsets don't change.

### Value objects

- `TitleKind`: `Payable` or `Receivable`. Stored as `payable` / `receivable`.
- `TitleOrigin`: `Manual`, `Purchase(id)`, `Sale(id)`, `Fixation(id)`, `Withdrawal(id)`, `Freight(id)`, `InputPurchase(id)`, `Brokerage(id)` (a broker's commissions on a contract, see `docs/brokerage.md`), `MonthlyWithholding(id)` (a tax withheld in a month, owed to the government, see `docs/withholdings.md`), `EmployeePayment(id)` (a payment to an employee, see `docs/employee-payments.md`), `ServiceStatement(id)` (a service contract's medição, see `docs/service-contracts.md`), or `WaiverShortfallCharge(id)` (an approved waiver shortfall charge, see `docs/service-contracts.md`; W1, not built). Stored as `origin` (`manual` / `purchase` / `sale` / `fixation` / `withdrawal` / `freight` / `input_purchase` / `brokerage` / `monthly_withholding` / `employee_payment` / `service_statement` / `waiver_shortfall_charge`) and `origin_id` (`NULL` for `manual`); `employee_payment`, `service_statement`, and `waiver_shortfall_charge` are only added to the `CHECK`.

## Usecases

### Title

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `title:create` | a manual title, with its category and installments |
| get / list | owner or `title:read` | `list` is ordered by the next open due date; filters: `kind`, `partner_id` (a payee-less title never matches it), `category_id`, status (open, overdue, settled), a due period, the origin, and `planting_id` |
| update | owner or `title:update` | the description, the category, a manual payable's plantio, a manual payable's payee (`partner_id`: set or changed at any time, changed or cleared (`null`) only while it has no settlement; setting it from none is always allowed (`invalid` on `partner_id` otherwise); any other title answers `invalid` on `partner_id`), and the installments while none has a settlement; a generated title keeps its total (`DomainError::Rule` with code `title_total_fixed`); a brokerage's payable never has its installments edited: its date comes from the contract ("A data desta conta vem do contrato. Mude a data de pagamento do corretor no contrato.", see The payable in `docs/brokerage.md`) |
| remove | owner or `title:delete` | only a manual title without settlements (`title_generated`, `title_has_settlements`) |
| purge | owner only | same rule as `remove` |

### Settlement

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `settlement:create` | see Settlement; saves the title and the transaction in one transaction, with the title's version |
| get / list | owner or `settlement:read` | filters: `title_id`, `account_id`, a period |
| remove | owner or `settlement:delete` | estorno da baixa: also removes its transaction |
| update | owner or `settlement:update` | correction in place (ADR 0022, S2), `PATCH /settlements/{id}`: partial body of `account_id`, `amount`, `interest`, `discount`, `settled_on`, and the title's optional `version`; `title_id` and `installment_number` are unknown fields (400). Checks in order: permission; a reversed or another company's settlement is 404; an offset is `settlement_is_offset`; a stale title `version` is 409; amounts as `register` (cap, `amount` > 0, `interest`/`discount` ≥ 0, net > 0); the resulting account must be the company's and live (404) unless it is the saved, removed one (below); `settled_on` not before its opening (`invalid` on `settled_on`), checked only when `settled_on` or the resulting account changes (DBA C5 (a): a legacy settlement dated before its account's opening still takes `amount`, `interest`, `discount`); `Title::resettle` refuses an amount above what the installment owes without this settlement (`settlement_exceeds_installment`). Its transaction follows in the same commit (`Transaction::follow_settlement`: account, net, date; the description stays the title's). The title is always saved, so its version serializes every write on its settlements. A generated title's installments and total never change. A body that changes nothing writes nothing. **Removed account (Q-1 (a)):** when the saved account was removed, only changes that keep its balance pass (the date; interest/discount with the same net); changing the amount, the net, or the account answers 422 `invalid` on `account_id`, "A conta {nome} foi removida. Para mudar o valor ou a conta, restaure a conta antes." Responses name the account even when it was removed (`account_name`, own company only) |

## Routes

- A title carries `amount`, `settled_amount`, `open_amount`, `status`, `overdue`, `has_settlements`, `next_due_on`, `version`, each installment's `open`, `status`, and `overdue`, and, for a generated title, the operation's status (`origin_status`). `GET`, `POST`, and `PATCH /titles` answer the title with its settlements not removed. `GET /titles` is ordered by the next open due date (settled titles last), then `created_at DESC, id DESC`; `status=open` keeps the titles with anything left to settle (partial and overdue included), `overdue` those with an open installment past its due date (Brasília's today), and `settled` the rest; `from` and `to` keep the titles with an installment due in the period; `origin` and `origin_id` filter by the operation. Its `meta` adds `totals`: `open_amount` and `overdue_amount` of the whole filtered set. `PATCH /titles/{id}` and `POST /settlements` take an optional `version`, the title's version the client read; a different one answers 409 `conflict`.
- `GET /titles/{id}` also carries `partner_payment_account`, always present: for a payable, the partner's primary payment account (`PartnerDirectory.primary_payment_accounts`) as `{ method, pix: { key_type, key } | null, bank_account: { bank_code, branch, number, kind } | null, holder: { name, document } | null, notes | null }`, the parts the method doesn't have `null`, as `party` stores them (the holder's document and a `document` PIX key without punctuation, a `phone` key in E.164). It is `null` when the partner has no primary account, for a caller without `partner_payment_account:read` (the owner has it), because those are the partner's bank data, and on a receivable, always: the company doesn't pay that partner. The screen tells the two apart by the member's own permissions: with `:read`, a `null` means the partner has no account ("{parceiro} ainda não tem conta para pagamento.", with the link to register one for a member with `partner_payment_account:create`); without it, nothing is shown. The list doesn't carry it.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `title_generated` | 422 | Esta conta foi gerada por uma operação e não pode ser removida por aqui. Desfaça a operação. | title `remove` or `purge` of a generated title |
| `title_has_settlements` | 422 | A conta já tem baixas. Estorne as baixas antes. | changing the installments, removing, or revaluing a title with settlements (title, withdrawal, freight, fixation, and sale usecases) |
| `title_total_fixed` | 422 | O total de uma conta gerada por uma operação não pode mudar. | title `update` changing a generated title's total |
| `settlement_exceeds_installment` | 422 | O valor passa do que falta pagar desta parcela. | settlement `register` above what the installment still owes; settlement `update` above what it owes without the settlement corrected |
| `settlement_is_offset` | 422 | Esta baixa é uma compensação da troca e não pode ser editada. Estorne a compensação para refazê-la. (with #126, for both kinds: "Esta baixa é uma compensação e não pode ser editada. Estorne a compensação para refazê-la.", user 2026-12-10) | settlement `update` of an offset |

## Pending (do not implement until defined)

None. (The encontro de contas' Q-16 to Q-18 were answered on 2026-12-14; rules in Encontro de contas above.)

## Tables

| Table | Description |
|---|---|
| `finance.titles` | titles; with `version`; `origin` and `origin_id`, unique `(origin, origin_id)` where `origin_id` is set and the title isn't removed (an operation's removed title doesn't block a new one) |
| `finance.installments` | installments; primary key `(title_id, number)`; `company_id`, the title's, filled on every insert (see `docs/expense-report.md`) |
| `finance.settlements` | settlements; for the barter (ADR 0003, additive): `kind` (`payment` default / `offset`), `offset_id` (references `finance.offsets`), `account_id` nullable, and a `CHECK` tying `account_id` to `payment` and `offset_id`, zero interest and discount to `offset` |
| `finance.offsets` | a barter's offsets (ADR 0003); index `(contract_id) WHERE deleted_at IS NULL` and on `sale_id` |
