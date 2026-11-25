# Taxes withheld on purchases (Funrural and others)

A grain merchant's feature on the screens: see `docs/company-kinds.md`.

The company withholds some taxes from what it pays a producer for his grain (the Funrural, when the producer contributes on the sale: "retenção na nota") and pays them to the government itself, once a month (the DARF). When the producer contributes on his payroll ("na folha"), the company withholds nothing, of any part: he pays it himself. Spec: `docs/product/features/purchase-tax-withholding.md` and, for the competence month, `docs/product/features/withholding-competence-by-nf.md` (at the repository root).

## Entities

### WithholdingTax

A tax the company withholds, in its registry.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required (e.g., `Funrural`); unique within the company among taxes not removed |
| rate | `i32` | hundredths of a percent (1,63% is `163`); from 1 to 10_000; the API takes and answers a decimal string with up to 2 places (`"1.63"`) |
| withheld_by_default | `bool` | whether a producer without a setting of his own has it withheld |
| active | `bool` | an inactive tax is never added to a purchase, on `register` or `update`; purchases that already have it keep it, also through an update (see Changing them) |
| payee_id | `Uuid` | who the company pays it to: a partner of the company (`PartnerDirectory`), e.g., the Receita Federal registered as a partner |
| due_day | `i16` | from 1 to 31: the day of the next month the month's payable is due (e.g., 20) |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

### ProducerWithholding

A producer's own setting for a tax, set by hand, overriding the tax's `withheld_by_default` (e.g., the Funrural not withheld for a producer who contributes on his payroll). There is no year: it holds until changed.

| Field | Type | Rules |
|---|---|---|
| company_id | `Uuid` | |
| producer_id | `Uuid` | a partner of the company (`PartnerDirectory`); no type is required |
| tax_id | `Uuid` | a tax of the company, not removed |
| withheld | `bool` | |

Without a setting, the tax's `withheld_by_default` holds. Nothing else decides it: not the producer's document (CPF or CNPJ), and not a contract.

### PurchaseWithholding

A tax withheld on one purchase. Exists only inside a `Purchase` (see Purchase in `docs/purchases-sales-withdrawals.md`).

| Field | Type | Rules |
|---|---|---|
| tax_id | `Uuid` | the tax |
| name | `String` | the tax's name, copied when chosen |
| rate | `i32` | the tax's rate, copied when chosen: a later change of the tax's rate never changes it |
| amount | `Option<i64>` | cents; `None` while the purchase is unpriced |
| status | `WithholdingStatus` | `Withheld` (it counts in its month's payable once priced), `Canceled` (it left its month's payable), or `Reverted` (its purchase was canceled after its month was paid with it: the amount stays in that payable; see Undoing) |

### MonthlyWithholding

What the company owes the government for one tax in one month: the payable that the month's purchases grow.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| tax_id | `Uuid` | |
| month | `NaiveDate` | the first day of its purchases' competence month (see Competence); unique with `company_id` and `tax_id` |
| payee_id | `Uuid` | the tax's payee, copied when the month is created |
| due_on | `NaiveDate` | the tax's `due_day` of the next month, copied when the month is created; a day that month doesn't have is its last day (31 in April is 30/04). It isn't moved to a business day: the clerk moves the payable's date by hand while it has no settlement |

### Value objects

- `WithholdingStatus`: `Withheld`, `Canceled`, or `Reverted`. Stored as `withheld` / `canceled` / `reverted`.

## Withholding on a purchase

- **Which taxes:** the purchase `register` request may name them (`withholding_tax_ids`, possibly empty); without it, the purchase takes the producer's: every active tax his `ProducerWithholding` says is withheld or, without a setting, whose `withheld_by_default` is true. A named tax inactive or removed is `DomainError::Rule` with code `withholding_tax_inactive`; one named twice is `invalid` on `withholding_tax_ids`. The names and rates are copied when they are chosen.
- **The base:** the purchase's gross value, the sum of its items' values (sacas × price per saca, the adicional included).
- **Each amount:** `gross × rate / 10_000`, computed in `i128` and rounded half up to the cent, for each tax on its own, never on another tax's amount. They are computed when the purchase is priced (at once, or later through `purchase update`), with the copied rates.
- **The net value:** the gross minus the amounts. The rates of one purchase together must stay below 100% (`invalid` on `withholding_tax_ids`, "Os impostos retidos somam 100% ou mais do valor da compra."). Rounding per tax can still make the amounts reach the gross on a tiny purchase, so the amounts, as rounded, must stay below the gross (`invalid` on `withholding_tax_ids`, "Os impostos retidos não podem somar o valor total da compra."), checked when the purchase is registered, when it is priced later, and when its taxes change. A purchase whose gross rounds to 0 withholds 0 and has no payable, as a purchase of value 0 without taxes.
- **The producer's payable** is the net value (see Titles in `docs/stock-and-pricing.md`); installments given with the purchase must add up to the net (`installments_total_mismatch`).
- **The purchase's value** stays the gross: the grain costs the company the gross, and the contract's margin is gross. The withheld amounts are the producer's contribution, which the company collects and pays.
- **The month's payable:** once the purchase is priced, each amount is added to its tax's `MonthlyWithholding` of the purchase's competence month, in the same transaction (see Competence and The payable to the government). Changing them and Undoing act on that month.

### Changing them

`purchase update` may set `withholding_tax_ids` while the purchase is `Pending`, or once `Priced` while its payable has no settlement (`title_has_settlements`). The list is the purchase's whole new set: a tax already on the purchase may stay in it even if it was deactivated since, keeping its copied name and rate; a tax newly added must be active (`withholding_tax_inactive`) and copies its current name and rate. The amounts are computed again; the producer's payable takes the new net (one installment keeps its due date; several need new `installments` in the same request, adding up to the new net: `installments_total_mismatch`); and each month's payable grows or shrinks by the difference. A change that would lower a month's payable below what was already paid on it is refused (`withholding_month_settled`): that month's tax was paid with this withholding, so the clerk settles it with the accountant first.

- A tax left out of the new set leaves the purchase (it isn't kept as `Canceled`), so it no longer counts anywhere; `Canceled` is only for the withholdings of a canceled purchase (see Undoing).
- On a `Canceled` or `Reverted` purchase, `withholding_tax_ids` answers `purchase_not_pending`.
- `installments` without `withholding_tax_ids` is `invalid` on `installments` ("As parcelas só podem ser informadas junto com os impostos retidos."); a producer's payable of several installments with `withholding_tax_ids` but without `installments` answers `installments_total_mismatch`.

### Undoing

When a purchase is undone (see Applying a movement in `docs/stock-and-pricing.md`), its withholdings follow its producer's payable:

- **Canceled** (its payable removed): each withholding becomes `Canceled` and its amount leaves its month's payable, which shrinks, or is removed when it reaches 0 without a settlement. If the month's payable would fall below what was already paid on it (the DARF was paid with this amount), it stays as it is, and the withholding becomes `Reverted`: paid to the government for a purchase that didn't happen. The system never takes it off another month by itself; the list of withheld amounts shows it, so the accountant compensates it.
- **Reverted** (its payable already had settlements and stays): its withholdings stay `Withheld`, in their months' payables, as the producer's payable stays, for the user to settle both by hand.

## Competence

The month a purchase's withholdings count in: the month the producer's NF was issued, as the accountant declares it (user, 2026-11-18; spec slice 4; ADR 0028). Stored on the purchase with its source, so a month never changes because a read changed; field and enum names follow ADR 0028.

| Field | Rules |
|---|---|
| competence | the first day of the month; set at `register`, kept while the purchase is unpriced, used when it is priced |
| competence_source | `fiscal_invoice`, `access_key`, or `purchased_on` (see Resolving it) |
| competence_pending | the resolved month while a move to it is held by a guard (see Moves); `None` otherwise |
| competence_warnings | e.g. notes in different months (see Resolving it) |

### Resolving it

In this order; the first source that gives a month wins:

| # | Source | `competence_source` | Month |
|---|---|---|---|
| a | the received invoices in `fiscal` linked to the purchase (operation `Purchase(id)`, active in `fiscal_notes`) | `fiscal_invoice` | of their `issued_on` |
| b | the nota fiscal documents with a visible link to the purchase's producer payable (see `docs/documents.md`): the satellite's `access_key`, or a 44-digit sequence in the current version's original file name | `access_key` | the key's AAMM (positions 3 to 6) |
| c | the purchase | `purchased_on` | of `purchased_on` |

- Only the issue date counts: never the date a note was typed, uploaded, or imported.
- A key counts only when valid (check digit and model 55, `shared_kernel::nfe::AccessKey`); an invalid one is ignored and listed in the recompute's dry run (`ignored_keys`). The original name is personal free text: read only to find the key, never logged or answered.
- Several notes of the winning source in different months: the earliest month wins, and the purchase carries the warning `notes_in_different_months` ("Esta compra tem notas fiscais de meses diferentes ({mm/aaaa} e {mm/aaaa}). A competência usa a mais antiga."; code and text proposed).
- A document's typed issue date is not a source (Pending: ADR 0028 Amendment 1 put it between (a) and (b), not confirmed by the user).

### When it is resolved

- At a purchase `register`, and whenever a source of it changes: an invoice linked, unlinked, changed, removed, or purged in `fiscal` (`FiscalNoteChanged`), a nota fiscal document linked, unlinked, edited, or replaced on the producer's payable. A replay of fiscal snapshots at startup never resolves it again (team default, Pending), so a release moves nothing.
- At the release that adds it, every existing purchase gets the month its withholdings are in (`purchased_on`) with source `purchased_on`; nothing moves; only the owner's recompute moves history.

### Moves

A purchase whose resolved month differs from its `competence` moves its `Withheld` amounts from the old month's payable to the new one's (created as in The payable to the government when missing; the old one removed at 0 without a settlement), in the transaction that resolved it. A `Reverted` withholding never moves. The guards apply only to moves; a new purchase or a pricing still grows a paid month (see The payable to the government):

- **Leaving:** a move that would leave a month's payable below what was already paid on it is held. The check sums everything leaving that month in the same transaction or run, never one purchase alone.
- **Entering:** a move into a month whose payable has a settlement is held (team default: any settlement; Pending).
- **Held:** the change of the source is never refused (the link stays); the purchase keeps its `competence`, and `competence_pending` holds the resolved month until the owner's recompute moves it.

### Recompute

`POST /purchase-withholdings/recompute-competence`, owner only (a member who isn't the owner, whatever his permissions, and an integration key: 403); not offered to the assistant, not even the dry run.

- **Dry run** (writes nothing): per purchase whose resolved month differs from `competence`: the current and the resolved month, the source, the warnings, `ignored_keys`, each tax's amount, and the outcome (`move`, `held_leaving_settled`, `held_entering_settled`, `emptying_settled_month`); per tax and month: the payable's total before and after, what was paid, and what would be paid above the total.
- **Apply**: resolves again and applies every move not held in one transaction, all or nothing; held ones stay pending.
- **Forced apply**: with a `note` (required, `invalid` on `note`; trimmed, up to 200 characters), also moves the held ones. A leaving month may then fall below what was paid on it: its payable shrinks below what was settled on it (`force_shrink`, mechanism in ADR 0028), and the payable shows the difference as paid above its total ("pago a mais"), left as is: nothing refunds it or takes it off another month. Only these payables can be paid above their total. The note goes in the run's audit record.
- **A paid month emptied:** a move that would leave a month whose payable has a settlement with no `Withheld` amount is refused, even forced: 422 `withholding_month_emptied`, nothing written; the dry run shows it as `emptying_settled_month` (team default, Pending: the alternative is a payable of 0 marked as paid above, which needs a change to the installments' `amount > 0` CHECK).
- In production it runs only after the user's explicit "pode aplicar" on the dry run's result.

## The payable to the government

- One payable per `MonthlyWithholding`, to its `payee_id`, in the system category `Impostos retidos` (`WithheldTax`, see `docs/categories-and-report.md`), so the report by category shows the taxes due and paid; with the month as its origin (`TitleOrigin::MonthlyWithholding(id)`), described `{tax name} retido em {mm/aaaa}` (e.g., `Funrural retido em 03/2026`).
- Its total is the sum of the month's `Withheld` and `Reverted` amounts of that tax. It is created with one installment, due on `due_on`; the user may split it, like any title, keeping its total. The first priced purchase of the month creates the `MonthlyWithholding` and its payable; each later one grows it, in its own transaction, even after the payable was paid (what is left is still owed, and overdue once the date passed). It shrinks only as in Changing them and Undoing.
- A growth or a shrink changes its last installment, as a fixation's receivable does. A shrink the last installment can't take (it would go to 0 or less while other installments remain, or below what was settled on it) counts as one that would fall below what was paid: a purchase update is refused (`withholding_month_settled`), and an undone purchase's withholding becomes `Reverted`; the user then fixes the payable's installments by hand.
- A change of the tax's payee or due day applies to the months created from then on; an existing month keeps its own.

### The owners are told

A tax `update` that changes the payee or the due day publishes `WithholdingTaxPaymentChanged`, in the same transaction, so `notification` tells the company's owners by e-mail and by WhatsApp: changing who receives the tax is a fraud risk, as with a partner's payment account. The event carries who changed it (`changed_by`, `None` for an integration key), the tax's name, the old and the new payee with their names (`PartnerDirectory.names`, read before the transaction; `None` for a partner it no longer finds), and the old and the new due day; never a document. An update that changes only the name, the rate, `withheld_by_default`, or `active` publishes nothing.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| withholding tax register | owner or `withholding_tax:create` | see WithholdingTax |
| withholding tax get / list | owner or `withholding_tax:read` | `list` ordered by `name, id`; filter: `active` |
| withholding tax update | owner or `withholding_tax:update` | the name, the rate, `withheld_by_default`, `active`, the payee, and `due_day`; the new name and rate reach only purchases registered, and taxes newly added to a purchase by an update, from then on (a tax already on a purchase keeps its copied name and rate, see Changing them); the new payee and day, only months created from then on; a new payee or day publishes `WithholdingTaxPaymentChanged` (see The owners are told) |
| withholding tax remove | owner or `withholding_tax:delete` | only a tax no purchase withheld (`withholding_tax_in_use`): one that was withheld is deactivated instead; also removes the producers' settings for it |
| producer withholdings get | owner or `withholding_tax:read` | each tax not removed, with the producer's setting (or none) and whether it is withheld for him |
| producer withholdings update | owner or `withholding_tax:update` | sets or clears (`null`) the producer's setting for each tax given |
| purchase withholdings list | owner or `purchase:read` | the withholdings `Withheld` or `Reverted` of priced purchases, in a period by `purchased_on`; filters: `tax_id`, `producer_id`, `status` (only `withheld` or `reverted`; anything else is `invalid` on `status`, "Situação inválida.") |
| withholding competence recompute | owner only | dry run, apply, or forced apply with a note (see Recompute); the assistant has no operation for it |

Choosing a purchase's taxes is part of `purchase register` (`purchase:create`) and `purchase update` (`purchase:update`). Months and their payables are never written through the API: purchases make them; their payables are paid and their due dates moved like any title.

- A purchase `update` whose `withholding_tax_ids` is the purchase's current set and that has no `installments` changes nothing: it writes nothing and answers 200, even when the producer's payable has a settlement.
- **A tax removed while a purchase withholds it:** a purchase `register` or `update` locks the taxes it withholds and refuses one removed meanwhile with 409 `conflict`, writing nothing; a tax `remove` locks the tax and answers 409 `conflict`, or 422 `withholding_tax_in_use`, when a purchase withheld it meanwhile. So a removed tax is never on a purchase.

## Routes

- `/withholding-taxes` (the standard routes). `GET` and `PATCH /producer-withholdings/{producer_id}`: the `PATCH` takes `taxes: [{ tax_id, withheld }]`, where `withheld` is `true`, `false`, or `null` (back to the tax's default); both answer `{ producer_id, producer_name, taxes: [{ tax_id, name, rate, active, withheld_by_default, setting, withheld }] }`, one per tax not removed, where `setting` is the producer's own (`true`, `false`, or `null` for none) and `withheld` whether a new purchase of his takes the tax (`false` for an inactive one). `GET /purchase-withholdings?from=&to=` (both required) answers one row per withholding, with `purchase_id`, `purchased_on`, `producer_id`, `producer_name`, `product_id`, `product_name`, `gross_value` (the purchase's), `tax_id`, `tax_name` (the name copied on the purchase), `rate` (copied, a decimal string), `amount`, `status`, and its month's payable as `title_id` and `title_status` (`null` while the month has none), ordered newest first: `purchased_on DESC`, then the purchase's `created_at DESC, id DESC`, then `tax_name`; its `meta` adds `totals`, one per tax: `tax_id`, `name` (the tax's current name in the registry, while each row keeps the name copied on its purchase), `amount` (the `Withheld` and `Reverted` ones), and `reverted`.
- `POST /purchases` takes `withholding_tax_ids` (optional); `PATCH /purchases/{id}` takes `withholding_tax_ids` and, with it, `installments`. A purchase carries `withholdings` (`tax_id`, `name`, `rate`, `amount`, `status`), `gross_value`, `withheld_value` (the sum of its withholdings' amounts, whatever their status, so a canceled purchase still shows what it had withheld), and `net_value` (the last three `null` while unpriced), and `competence`, `competence_source`, `competence_pending`, `competence_warnings` (see Competence); each row of `GET /purchase-withholdings` adds `competence` and `competence_source` (its period stays by `purchased_on`: Pending).
- `POST /purchase-withholdings/recompute-competence`: the dry run, the apply, and the forced apply with `note` (body and answer in ADR 0028).
- A tax carries `payee_name` (`PartnerDirectory.names`).

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `withholding_tax_name_in_use` | 409 | Já existe um imposto com este nome nesta companhia. | tax `register` or `update` with the name of another tax not removed |
| `withholding_tax_inactive` | 422 | O imposto {nome} está inativo e não é retido em novas compras. | a purchase `register` naming an inactive or removed tax, or a purchase `update` adding one the purchase didn't have |
| `withholding_tax_in_use` | 422 | Este imposto já foi retido em compras. Desative-o em vez de removê-lo. | tax `remove` of a tax some purchase withheld |
| `withholding_month_settled` | 422 | O {imposto} de {mm/aaaa} já foi pago ao governo com esta retenção. Acerte com o contador antes de mudar os impostos desta compra. | purchase `update` lowering a month's payable below what was already paid on it |
| `withholding_month_emptied` | 422 | O {imposto} de {mm/aaaa} já foi pago e ficaria sem nenhuma retenção. Acerte com o contador antes de mover. (proposed) | competence recompute apply, even forced, that would leave a month whose payable has a settlement with no withholding (team default, Pending) |

A forced recompute without a note is `invalid` on `note` ("Informe o motivo para mover meses já pagos.", proposed).

A rate out of range or with more than 2 decimal places is `invalid` on `rate` ("Informe um percentual maior que 0 e até 100, com até 2 casas decimais."); a `due_day` outside 1 to 31 is `invalid` on `due_day` ("Informe um dia de vencimento de 1 a 31.").

## Tables

| Table | Description |
|---|---|
| `finance.withholding_taxes` | the registry; unique `(company_id, name)` among those not removed |
| `finance.producer_withholdings` | the producers' settings; primary key `(company_id, producer_id, tax_id)` |
| `finance.purchase_withholdings` | each purchase's withholdings; primary key `(purchase_id, tax_id)`; `amount` is the only nullable column |
| `finance.monthly_withholdings` | the months; unique `(company_id, tax_id, month)` |

The competence columns are additive (ADR 0028); the column `NOT NULL` comes only in the release after the one that adds and fills it (two-release rollout, `backend/docs/production-data.md`).
