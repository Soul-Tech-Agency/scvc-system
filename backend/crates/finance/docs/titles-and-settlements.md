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
- `Offset` (aggregate): `id`, `company_id`, `purpose` (`OffsetPurpose`: `barter`, `encontro`, `not_charged`, `creditor_forgave`, `intercompany_not_charged` (decoded now, refused by the CHECK until N2a); ADR 0042 D1 with the #140 amendment A1, A12.1; an unknown stored text is an error, never decoded silently), `contract_id` and `sale_id` (set only on a `barter`, `None` on every other purpose), `amount`, `settled_on` (the sale's date), its settlements (one on the sale's receivable, one or more on the payables' installments, each side summing `amount`), `created_at`, `deleted_at`. `Offset::plan` (pure) takes `min(receivable open, barter left, payables open)`, the payables' installments oldest `due_on` first, and makes a `barter`. Every barter reader (`offsets_of_contract`, `offsets_of_sale`) filters `purpose = 'barter'`; the settlement's `offset` label and a title's documents' barter link exist only for a `barter` offset. Besides the barter, only the "Não cobrar" use cases write offsets (`not_charged`, `creditor_forgave`; see Waiving a charge or debt below).
- Settlement `remove` of either side of a barter offset reverses the whole offset in one commit (`finance.offset.remove`), with `settlement:delete`; on a settlement of any other purpose it answers 422 `offset_reason_required` (a "Não cobrar" is reversed only by its owner, with a reason).
- ADR 0025 adds the kind `Intercompany { payment_id }`: B's settlement paid with an account another company offered, with no account and no transaction in B (interest and discount allowed). It is removed or corrected only through its payment (`settlement_intercompany`); see `docs/intercompany-payments.md`, which also has the inter-company titles (origins `intercompany_receivable`/`intercompany_payable`, no partner, category fixed: `title_category_fixed`).
- Routes: each settlement carries `kind` (`payment` / `offset`), `account_id` (`null` for an offset), and `offset` (`id`, `contract_id`, `sale_id`; `null` for a payment); the screen labels an offset "Compensado na troca". `GET /settlements?account_id=` never returns offsets.

### Waiving a charge or debt (#140)

"Não cobrar" (ADR 0042 amendment #140, A2, A11, A12; slice N1b1): the owner's choice, one title at a time, with a reason. It closes part or all of what is open on a receivable (purpose `not_charged`, "Não cobrado") or a payable (purpose `creditor_forgave`, "Perdoado pelo credor") with one `Offset` and its `offset` settlements over the open installments, oldest `due_on` first (`Offset::not_charge`), with no account, no transaction, no category or origin change. Nothing is ever deleted: the undo is a reversal with a reason.

- **Who:** an owner of the active company, as a user (an integration key, any other member: 403 `forbidden` (proposed text: "Só o dono da companhia pode Não cobrar."), checked before the body is validated). No permission grants it. The register and the reverse also refuse any request on an assistant connection (403); the preview answers it with `preview_token: null`.
- **Checks, in order, before any write:** the reason (`NotChargedReason`, with the shared rules of `offset_reason.rs` that the database CHECK mirrors: trimmed of white space, Unicode spaces included, 10 to 200 characters, refused with any control, invisible, line or paragraph separator, or bidi character anywhere; `invalid` on `reason`); `settled_on` today (Brasília) or earlier (`invalid`); `amount` > 0 and capped; the title, live, of the company (404); an inter-company title (`offset_title_intercompany`); an `employee_payment`, `monthly_withholding`, payroll-category or withheld-taxes-category title (system key `withheld_tax`, a manual title typed into it included; user 2026-12-16) (`not_charged_origin_excluded`); a title with a live commission (pending or earned: a sale receivable's or purchase payable's delivery commission, or any commission of a fixation receivable's contract; `not_charged_commission_pending`, until slice N1d); `settled_on` before the title's issue date, the date (Brasília) it was created (`invalid` on `settled_on`); the title's `version` (409 `conflict`); `amount` at most what is open (`settlement_exceeds_installment`). No amount is refused for its size.
- **Preview token:** `v1.{expires_at}.{base64url HMAC-SHA256}` over the company, the actor, the channel (`session`), the title's id, version and open amount, the amount, the date, the trimmed reason, `reverse_commission` and `commission_present` (both `false` until N1d), and the expiry (15 minutes). The key is a finance sub-key `app` derives from its signing secret (HKDF, label `not-charged-preview`). The register recomputes it from the title it reads and compares in constant time (the expiry must read back exactly as signed); any difference, another actor, a forged or expired token answers 409 `preview_stale`. The title's version check in the commit closes the window between that read and the write.
- **Reverse** (`POST /offsets/{id}/reverse { reason, version }`, `version` the title's): owner only, a reason under the same rule; only a live `not_charged`/`creditor_forgave` offset of the company (`intercompany_not_charged`: 422 `offset_is_intercompany`; anything else, or one already reversed: 404; settlements on more than one title: 409 `conflict`). One commit, in the lock order title → offset → settlements: the offset gets `deleted_at`, `reversed_by` and `reversal_reason`, its settlements `deleted_at`, and the installments open again; every row is kept.
- **Audit:** `finance.title.not_charged` and `finance.title.not_charged_reverse` (entity `title`): the title (id, kind, origin, description, amount), the offset (id, purpose, amount, date, author), the reason (and the reversal's reason, who and when), the open amount before and after, the settlements; `personal_fields` `/reason`, `/reversal_reason`, `/title/description`; `read_permission` `title:read`; subject the title's partner. The reason never goes to logs.
- **Origin guards** (A2.5 D2.7, A11.2, NC-8; slice N1b2): every `finance` path that refuses because a title has settlements keeps its code (`title_has_settlements`) and answers "Estorne o Não cobrado antes." (NC-19) when any of its titles has a live `not_charged`/`creditor_forgave` (`SettlementRepository::has_live_not_charged`: a live settlement of a live offset of those purposes): title `remove`, `purge` and installments `update`, withdrawal `cancel` and fee `update`, freight `remove` and `update` (value, date or carrier), fixation `remove`, service statement `reverse`, sale `cancel` and repricing `update` (only the fixation receivable that blocks), purchase `update`, and the broker's payable (`docs/brokerage.md`): contract `remove`, a pending sale moved off a brokered contract, and a `Fixed` commission's new date; `commission_below_paid` answers the same text when the new amount is below what was paid only because of the forgiven part. A reversed one no longer counts. An undo that starts outside `finance` (a ticket reversal event) keeps the title and its offset and marks the operation `Reverted`.
- **Export** (AC-33): `baixas.csv`'s "Tipo" of an offset settlement follows its offset's purpose, by an exhaustive match where an unknown stored purpose fails the export: "Compensação na troca" (`barter`), "Encontro de contas" (`encontro`), "Não cobrado", "Perdoado pelo credor", "Não cobrado entre companhias", "Encontro entre companhias" (`intercompany_offset`, ADR 0042 D2.10), "Recebido por lançamento" / "Pago por lançamento" by the title's kind (`transaction_link`, ADR 0043); `reversal` and `ledger` have no rows and no approved label yet (ADR 0042 amendment A14.8): each takes its label from its own slice (R2, ADR 0047 S1-B), and the code's placeholders "Estorno" and "Conta corrente de sócios" change there. `compensacoes.csv` appends "Finalidade" (the same labels; `transaction_link` reads "Lançamento"), "Motivo", "Criada por" and "Estornada por" (user ids), "Motivo do estorno", empty when unset (a barter has only "Finalidade").
- **Reads** (A2.6, A11.10; slice N1c): `installments.settled` keeps every live settlement, so `open_amount` and the "Em aberto" and "Vencido" totals already leave a Não cobrado out. A title answers `not_charged_amount` (its live `not_charged`, `creditor_forgave` and `intercompany_not_charged`), `settled_amount` (every other live settlement: money, inter-company, barter), and per installment `settled_money` and `not_charged`. A title closed only by "Não cobrar" has `status` `not_charged` (W-8 (a)), never `settled`; one closed by money and "Não cobrar" is `settled`. Each settlement answers `offset_id`, `offset_purpose` and `not_charged`. The title also answers `not_charged`: every "Não cobrar", live and reversed, oldest first, with `offset_id`, `purpose`, `intercompany_settlement_id` (`null` until N2), `amount` (what it closed on this title), `settled_on`, `reason`, `created_by_name`, `created_at` and `reversed` (`by_name`, `at`, `reason`, or `null`). The reason goes to whoever reads the title (A12.3). `GET /titles/{id}` adds `can_not_charge`: an owner, as a user, on an open title that isn't inter-company, of an allowed origin and category, with no live commission. The list filters `status=not_charged` and `not_charged=true` (a live one, whatever the status).
- **Reports:** the category report's `done` never counts a Não cobrado; its `not_charged` column has the live `not_charged`, `creditor_forgave` and `intercompany_not_charged` settled in the period (`docs/categories-and-report.md`). The expense report's `paid` and `offset_paid` never count a `not_charged`, `creditor_forgave` or `intercompany_not_charged`; its `forgiven` block ("Perdoado pelo credor", ADR 0042 amendment A14, slice N1c-F) shows the `creditor_forgave` apart (`docs/expense-report.md`).
- **Not yet (later slices):** the sócio's position block (N6), the commission choice (N1d).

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
| purge | owner only | same rule as `remove`; a live "Pago em nome do sócio" mark refuses it with 422 `title_has_shareholder_mark`, and unmarked marks go with the title (`docs/shareholder-position.md`); a title with any settlement, live or reversed, of an offset of a purpose other than `barter` (a Não cobrado or an encontro, even reversed) refuses it with 422 `title_has_offset_history`, checked before the commit and again under the title lock (ADR 0048 D3.4), so that history is never lost; its normal `remove` still works. Every purge of a single title follows it (a fixation's `remove` purging its receivable too); the company purge doesn't |

### Settlement

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `settlement:create` | see Settlement; saves the title and the transaction in one transaction, with the title's version |
| get / list | owner or `settlement:read` | filters: `title_id`, `account_id`, a period |
| remove | owner or `settlement:delete` | estorno da baixa: also removes its transaction |
| update | owner or `settlement:update` | correction in place (ADR 0022, S2), `PATCH /settlements/{id}`: partial body of `account_id`, `amount`, `interest`, `discount`, `settled_on`, and the title's optional `version`; `title_id` and `installment_number` are unknown fields (400). Checks in order: permission; a reversed or another company's settlement is 404; an offset is `settlement_is_offset`; a stale title `version` is 409; amounts as `register` (cap, `amount` > 0, `interest`/`discount` ≥ 0, net > 0); the resulting account must be the company's and live (404) unless it is the saved, removed one (below); `settled_on` not before its opening (`invalid` on `settled_on`), checked only when `settled_on` or the resulting account changes (DBA C5 (a): a legacy settlement dated before its account's opening still takes `amount`, `interest`, `discount`); `Title::resettle` refuses an amount above what the installment owes without this settlement (`settlement_exceeds_installment`). Its transaction follows in the same commit (`Transaction::follow_settlement`: account, net, date; the description stays the title's). The title is always saved, so its version serializes every write on its settlements. A generated title's installments and total never change. A body that changes nothing writes nothing. **Removed account (Q-1 (a)):** when the saved account was removed, only changes that keep its balance pass (the date; interest/discount with the same net); changing the amount, the net, or the account answers 422 `invalid` on `account_id`, "A conta {nome} foi removida. Para mudar o valor ou a conta, restaure a conta antes." Responses name the account even when it was removed (`account_name`, own company only) |

## Routes

- A title carries `amount`, `settled_amount`, `open_amount`, `status`, `overdue`, `has_settlements`, `next_due_on`, `version`, each installment's `open`, `status`, and `overdue`, and, for a generated title, the operation's status (`origin_status`). `GET`, `POST`, and `PATCH /titles` answer the title with its settlements not removed. `GET /titles` is ordered by the next open due date (settled titles last), then `created_at DESC, id DESC`; `status=open` keeps the titles with anything left to settle (partial and overdue included), `overdue` those with an open installment past its due date (Brasília's today), `not_charged` those closed only by "Não cobrar", and `settled` the rest; `from` and `to` keep the titles with an installment due in the period; `origin` and `origin_id` filter by the operation. Its `meta` adds `totals`: `open_amount` and `overdue_amount` of the whole filtered set. `PATCH /titles/{id}` and `POST /settlements` take an optional `version`, the title's version the client read; a different one answers 409 `conflict`.
- "Não cobrar" (owner only): `POST /titles/{id}/not-charged/preview` and `POST /titles/{id}/not-charged` (`{ amount, settled_on, reason, version }`, the register also `preview_token`; unknown fields 400), answering the preview (the title with `partner_name`, `issued_on`, `amount`, `open_amount`; `purpose`, `amount`, `open_after`, the installments it closes, `settled_on`, the stored `reason`, `commission` (`present: false` until N1d), `preview_token`) and 201 with the title as `GET /titles/{id}`; `POST /offsets/{id}/reverse` (`{ reason, version }`), 200 with the title. Mounted by `not_charged_router`.
- `GET /titles/{id}` also carries `partner_payment_account`, always present: for a payable, the partner's primary payment account (`PartnerDirectory.primary_payment_accounts`) as `{ method, pix: { key_type, key } | null, bank_account: { bank_code, branch, number, kind } | null, holder: { name, document } | null, notes | null }`, the parts the method doesn't have `null`, as `party` stores them (the holder's document and a `document` PIX key without punctuation, a `phone` key in E.164). It is `null` when the partner has no primary account, for a caller without `partner_payment_account:read` (the owner has it), because those are the partner's bank data, and on a receivable, always: the company doesn't pay that partner. The screen tells the two apart by the member's own permissions: with `:read`, a `null` means the partner has no account ("{parceiro} ainda não tem conta para pagamento.", with the link to register one for a member with `partner_payment_account:create`); without it, nothing is shown. The list doesn't carry it.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `title_generated` | 422 | Esta conta foi gerada por uma operação e não pode ser removida por aqui. Desfaça a operação. | title `remove` or `purge` of a generated title |
| `title_has_settlements` | 422 | A conta já tem baixas. Estorne as baixas antes. | changing the installments, removing, or revaluing a title with settlements (title, withdrawal, freight, fixation, and sale usecases) |
| `title_has_settlements` | 422 | Estorne o Não cobrado antes. | the same paths when the blocking title, receivable or payable, has a live `not_charged` or `creditor_forgave` (NC-19): cancel, revert, remove, or change the amount, carrier or partner |
| `title_total_fixed` | 422 | O total de uma conta gerada por uma operação não pode mudar. | title `update` changing a generated title's total |
| `settlement_exceeds_installment` | 422 | O valor passa do que falta pagar desta parcela. | settlement `register` above what the installment still owes; settlement `update` above what it owes without the settlement corrected |
| `offset_title_intercompany` | 422 | Contas de acerto entre companhias só deixam de ser cobradas pelas duas companhias juntas. | "Não cobrar" on an inter-company title |
| `not_charged_origin_excluded` | 422 | Esta conta não pode deixar de ser cobrada (folha de pagamento ou guia de impostos). | "Não cobrar" on an employee's pay, a month's withheld tax, a payroll title, or any title in the withheld-taxes category |
| `not_charged_commission_pending` | 422 | Esta conta tem comissão de corretor. O Não cobrar dela estará disponível junto com o estorno de comissões. | "Não cobrar" on a title with a live commission (until N1d) |
| `preview_stale` | 409 | A conta mudou depois da prévia. Confira de novo antes de confirmar. | "Não cobrar" register whose token doesn't match the current title and body, another actor, or expired |
| `title_has_offset_history` | 422 | Esta conta tem compensações no histórico e não pode ser excluída definitivamente. | the purge of a single title with a settlement, live or reversed, of a non-barter offset |
| `offset_reason_required` | 422 | Esta baixa é um Não cobrado: estorne pela conta, com o motivo do estorno. (proposed) | settlement `remove` of a non-barter offset |
| `offset_is_intercompany` | 422 | Este Não cobrado vale para as duas companhias. Estorne pelo acerto entre companhias. (proposed) | `POST /offsets/{id}/reverse` of an `intercompany_not_charged` offset |
| `settlement_is_offset` | 422 | Esta baixa é uma compensação da troca e não pode ser editada. Estorne a compensação para refazê-la. | settlement `update` of a barter offset |
| `settlement_is_offset` | 422 | Este Não cobrado não pode ser editado. Estorne-o e registre de novo. | settlement `update` of a `not_charged` or `creditor_forgave` offset |

## Tables

| Table | Description |
|---|---|
| `finance.titles` | titles; with `version`; `origin` and `origin_id`, unique `(origin, origin_id)` where `origin_id` is set and the title isn't removed (an operation's removed title doesn't block a new one) |
| `finance.installments` | installments; primary key `(title_id, number)`; `company_id`, the title's, filled on every insert (see `docs/expense-report.md`) |
| `finance.settlements` | settlements; for the barter (ADR 0003, additive): `kind` (`payment` default / `offset`), `offset_id` (references `finance.offsets`), `account_id` nullable, and a `CHECK` tying `account_id` to `payment` and `offset_id`, zero interest and discount to `offset` |
| `finance.offsets` | the no-bank settlements (ADR 0003, ADR 0042 D9 M1 with the #140 amendment A6, A11.1, A12.1; migrations `20261215100000`–`20261215100200`): `purpose` (`NOT NULL DEFAULT 'barter'`; every row before them reads `barter`), `reason`, `created_by`, `reversed_by`, `reversal_reason`, `contract_id` and `sale_id` nullable; CHECKs `offsets_purpose_check` (the four purposes), `offsets_purpose_shape` (a barter has its contract and sale; any other purpose none, no allocation, a reason and its author), `offsets_reversal_shape` (a removed non-barter row has `reversed_by` and `reversal_reason`), `offsets_reason_check` and `offsets_reversal_reason_check` (1 to 200 characters), `offsets_not_charged_reason_check` (`not_charged`, `creditor_forgave`, `intercompany_not_charged`: on `reason` and `reversal_reason`, at least 10 characters after trimming tab, line feed, vertical tab, form feed, carriage return, space, U+0085, U+00A0, U+1680, U+2000–U+200A, U+2028, U+2029, U+202F, U+205F and U+3000, and none of U+0000–U+001F, U+007F–U+009F, U+034F, U+061C, U+115F, U+1160, U+180E, U+200B–U+200F, U+2028, U+2029, U+202A–U+202E, U+2060–U+2064, U+2066–U+2069, U+3164, U+FEFF, U+FFA0 anywhere (controls, bidi, line separators, invisible characters); explicit code points, independent of the collation; `OffsetReasonRules` in `enterprise/value_objects/offset_reason.rs` (`NOT_CHARGED_REASON`, `REVERSAL_REASON`) applies the same sets, stores the trimmed text, and caps it at 200). `finance.assert_offsets_checks_known()` is the shared content guard every migration touching these CHECKs calls in its up and down, before and after its change: it parses `offsets_purpose_check`'s catalog text as a set (a subset of `barter`, `encontro`, `not_charged`, `creditor_forgave`, `intercompany_not_charged`, `intercompany_offset`, `reversal`, `transaction_link`, `ledger` (ADR 0047 S4-M) holding `barter` and `encontro`), matches the shape CHECKs against their known texts (Q-A's, Q-A's with ADR 0042 D9.R's `reversal` branch, the amendment's `offsets_intercompany_shape`, ADR 0048 E2's `offsets_encontro_reason_check`: on an `encontro`, the same character sets, `reason` at least 1 and `reversal_reason` at least 10 after trimming), and the reason bounds at 200; it also refuses a CHECK on `finance.offsets` whose name it doesn't know and, once `purpose` exists, a missing M1 CHECK; it runs with `search_path = pg_catalog, pg_temp` and no `EXECUTE` for `PUBLIC`; a later slice that adds a text extends it. Index `(contract_id) WHERE deleted_at IS NULL` and on `sale_id` |
