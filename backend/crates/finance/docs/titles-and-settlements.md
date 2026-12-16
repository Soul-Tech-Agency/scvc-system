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
| purge | owner only | same rule as `remove`; a live "Pago em nome do sócio" mark refuses it with 422 `title_has_shareholder_mark`, and unmarked marks go with the title (`docs/shareholder-position.md`) |

### Settlement

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `settlement:create` | see Settlement; saves the title and the transaction in one transaction, with the title's version |
| get / list | owner or `settlement:read` | filters: `title_id`, `account_id`, a period |
| remove | owner or `settlement:delete` | estorno da baixa: also removes its transaction |
| update | owner or `settlement:update` | correction in place (ADR 0022, S2), `PATCH /settlements/{id}`: partial body of `account_id`, `amount`, `interest`, `discount`, `settled_on`, and the title's optional `version`; `title_id` and `installment_number` are unknown fields (400). Checks in order: permission; a reversed or another company's settlement is 404; an offset is `settlement_is_offset`; a stale title `version` is 409; amounts as `register` (cap, `amount` > 0, `interest`/`discount` ≥ 0, net > 0); the resulting account must be the company's and live (404) unless it is the saved, removed one (below); `settled_on` not before its opening (`invalid` on `settled_on`), checked only when `settled_on` or the resulting account changes (DBA C5 (a): a legacy settlement dated before its account's opening still takes `amount`, `interest`, `discount`); `Title::resettle` refuses an amount above what the installment owes without this settlement (`settlement_exceeds_installment`). Its transaction follows in the same commit (`Transaction::follow_settlement`: account, net, date; the description stays the title's). The title is always saved, so its version serializes every write on its settlements. A generated title's installments and total never change. A body that changes nothing writes nothing. **Removed account (Q-1 (a)):** when the saved account was removed, only changes that keep its balance pass (the date; interest/discount with the same net); changing the amount, the net, or the account answers 422 `invalid` on `account_id`, "A conta {nome} foi removida. Para mudar o valor ou a conta, restaure a conta antes." Responses name the account even when it was removed (`account_name`, own company only) |

## Waiving a charge or debt (#140)

"Não cobrar": the user's decisions; **decided, not built**. Design: `docs/adr/0042-shared-no-bank-settlement-and-waiver.md` D1–D5 and its amendment #140; spec `docs/product/features/waive-charges.md`; no open question. Names: the offset purposes `not_charged` (a receivable not charged), `creditor_forgave` (a payable the creditor forgave, "Perdoado pelo credor") and `intercompany_not_charged` (between two companies); the route `POST /titles/{id}/not-charged`; the reversal `POST /offsets/{id}/reverse`.

| Rule | Source |
|---|---|
| Every charge or debt recorded may be waived: a receivable of any origin (manual, a quirera charge, the withdrawal's drying and cleaning fee, a service statement, a shortfall charge, a sale, a fixation), a balance between two companies of the same owner (the inter-company titles, `docs/intercompany-payments.md`), and a partner's grain debt (`inventory`, #127) | user, 2026-12-14 |
| Only an owner waives; no permission grants it | user, 2026-12-14 (#127 Q-4) |
| The owner's choice, **item by item**: nothing is waived automatically, in a batch, or by kind, origin or amount | user, 2026-12-14 night |
| The reason is mandatory and written by the user, 10 to 200 characters; the reversal's reason too. It is shown on the title, on the statement where the item appears and in the audit, to whoever may see the title: it is **not** a personal field | user, 2026-12-14 night and night, 4 (Z-3, Z-4) |
| The dialog prefills the amount with what is open, with a "Tudo" button; the date starts empty, with a "Hoje" button, today or earlier, never from a due date | user, 2026-12-14 night, 4 (item 6) |
| A fully waived title has its own status "Não cobrado", with its filter "Só com Não cobrado"; a title paid in part and waived for the rest is "Quitado" with the seal "Não cobrado: R$ x". "Em aberto" and "Vencido" exclude waived amounts. Until the API answers Não cobrado apart from paid and received per installment (backlog follow-up of #140), a "Pago"/"Recebido" figure that includes it carries the temporary notice NC-17 | user, 2026-12-14 night, 4 (Z-3) and 2026-12-15 night (NC-17, NC-21) |
| Names in every text: "Não cobrado" is the record and the status, "Não cobrar" the action (button, dialog, permission), always capitalized; a prior action is asked with "antes" ("Estorne o Não cobrado antes."); a Não cobrado is never edited ("Este Não cobrado não pode ser editado. Estorne-o e registre de novo.") | user, 2026-12-15 night (screen texts) |
| The debtor's side: the owner of the debtor company closes the mirror payable as "Perdoado pelo credor" (`creditor_forgave`), item by item, with a reason, with no account moving | user, 2026-12-14 night, 4 (Z-1) |
| Between two companies (the inter-company titles), only someone who owns both companies waives and reverses, both sides in one operation | user, 2026-12-14 night, 4 (Z-2) |
| A receivable whose operation carries a broker's commission: the dialog asks "Estornar a comissão também?" each time, with "Não" preselected. "Sim" reverses an unpaid commission (`docs/brokerage.md`). For a paid one, the broker debit for the paid part appears in the waiver's own preview, with no box to uncheck, and is recorded with the waiver on the owner's "Confirmar": confirming that preview is the user's confirmation of the debit (the 2026-12-12 rule), with no separate step | user, 2026-12-14 night, 4 (Z-5), 2026-12-15 (D-2, reading confirmed) and 2026-12-12 |
| Reversing a waiver reopens only the receivable: it never restores a commission reversed with it, nor cancels its broker debit ("A comissão estornada junto com o Não cobrado continua estornada.") | user, 2026-12-15 (W-12, NC-24) |
| The AI assistant reads waivers (reason included) and may build the preview of one; it never applies or reverses a waiver, a conversion or a commission choice. Only the owner applies, on screen, item by item. The assistant's preview is redone from the current data when the owner opens the screen; only that fresh preview is confirmed | user, 2026-12-14 night, 4 (Z-4, W-7 (a)) and 2026-12-15 (D-1) |
| No limit by amount: a large waiver is never refused and the system never decides; a preview with the amount (open now, waived, left open) comes before the confirmation. The amount is still at most what is open | user, 2026-12-14 night |
| A waiver moves no account and never edits or deletes the charge: it is a no-bank settlement (ADR 0042 D1), shown as "Não cobrado: {valor} · {motivo} · {quem}, {data}". It is undone only by its reversal, with a reason, and the reversal stays visible as a second line under it: "Estornado por {quem} em {data}: {motivo do estorno}". A receivable whose origin has a live Não cobrado can't be cancelled or reverted: "Estorne o Não cobrado antes." | user, 2026-12-12 (append-only), 2026-12-14 night and 2026-12-15 night (NC-16, NC-19) |
| Between the companies, "Não cobrar" is only for the Fazenda ↔ Cerealista items, chosen item by item. The direction of an item is never inferred only from the company where it is recorded: a Fazenda payable "pago pela Cerealista" is the Fazenda's debt to the Cerealista. It becomes a #78 inter-company payment (`docs/intercompany-payments.md`) after a read-only preview and "pode aplicar", and only then is it waived or charged. The conversion uses the existing tools, item by item, guided: the paying company's own outflow reversed first (if recorded), then the #78 payment on the real date. No conversion action is built | user, 2026-12-14 night and 2026-12-15 (W-10) |
| Quirera is charged in grain, never in money, and waived per negative balance of the residue product, with a reason (`inventory`, #127). It first enters the company's own stock (#127 S5); until then its waiver is refused for lack of own stock. "Zerar como perda" (the partner's balance cleared without taking it from own stock) only on the user's explicit request (reading confirmed 2026-12-15). Whether a residue is charged at all is decided case by case: nothing charges it automatically | user, 2026-12-14 night and 2026-12-15 (W-4 (a)) |
| A sócio's loan, his corn purchase of 2026-09-23, his grain debt and his quirera are entries in his sócio current account (#128), never waived or offset here | user, 2026-12-14 night, 2 |
| Partial allowed: part waived, the rest stays open (or is paid) | user, 2026-12-11 (#131 I-4) |
| A waived balance between companies leaves the expense in the company that used it | user, 2026-12-11 (#131 I-1) |
| Sócios never pay a storage, cleaning or drying fee, whatever #123's switch says; quirera may be charged to them | user, 2026-12-14 night, 2 |
| Existing data: a release changes nothing; the Cerealista ↔ Fazenda balances are waived only after the user's "pode aplicar" on a read-only report | user, 2026-12-14 |
| A payable in the withheld-taxes category (system key `withheld_tax`, whatever its name) never gets a "Não cobrar": 422 `not_charged_origin_excluded`, as the origins below | user, 2026-12-16 |
| Moving into the withheld-taxes category a payable with a live "Perdoado pelo credor" (title `update` changing `category_id`, from the screen, the assistant or any client) is **not refused**: the forgiveness stays live and unchanged, and can still be reversed; the screen warns before saving, with no extra confirmation ("Salvar" confirms): "Esta conta tem R$ X perdoados pelo credor, e impostos retidos não podem ser perdoados. A mudança é permitida, mas o valor perdoado vai aparecer marcado no relatório de gastos." (X formatted). The update's answer carries a warning (shape: the Architect's); for now the assistant warns only after the change, repeating it. The expense report marks the amount (`docs/expense-report.md`, Forgiven amounts in withheld taxes and payroll). A move out, or a payable whose forgiveness is all reversed, carries no warning. Spec AC-38 to AC-44 | user, 2026-12-16 (D-34, D-35, D-36) |
| Payroll categories follow the same rule: a payable with a live "Perdoado pelo credor" moved into a payroll category (`is_payroll`), or a category holding such payables turned payroll by the owner's toggle, is allowed, never refused, warned before saving with no extra confirmation (texts proposed, spec AC-45, AC-46), with the warning in the answer; the report marks the forgiven "Pessoal" row. Spec AC-45 to AC-47 | user, 2026-12-16 (D-37) |

Not user decisions (ADR 0042 defaults): in one company, the reversal is the owner's too; titles of origin `employee_payment` and `monthly_withholding`, and payroll titles (`finance.payroll_titles`), are never waived.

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
| `settlement_is_offset` | 422 | Esta baixa é uma compensação da troca e não pode ser editada. Estorne a compensação para refazê-la. | settlement `update` of a barter offset |

## Tables

| Table | Description |
|---|---|
| `finance.titles` | titles; with `version`; `origin` and `origin_id`, unique `(origin, origin_id)` where `origin_id` is set and the title isn't removed (an operation's removed title doesn't block a new one) |
| `finance.installments` | installments; primary key `(title_id, number)`; `company_id`, the title's, filled on every insert (see `docs/expense-report.md`) |
| `finance.settlements` | settlements; for the barter (ADR 0003, additive): `kind` (`payment` default / `offset`), `offset_id` (references `finance.offsets`), `account_id` nullable, and a `CHECK` tying `account_id` to `payment` and `offset_id`, zero interest and discount to `offset` |
| `finance.offsets` | a barter's offsets (ADR 0003); index `(contract_id) WHERE deleted_at IS NULL` and on `sale_id` |
