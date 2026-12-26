# A bill someone else paid

Slice C4 of ADR 0053 (D9, M2, M4): someone who isn't the company paid one installment of its payable with their own card. Code: `usecases/card_label/`, `usecases/paid_by_other/`, `PersonCardLabel`, `Offset::pay_by_other`, `Title::reimburse`.

## The two cases

`reimburse` has no default: whoever records says if the company will pay the person back.

- **`false`, a label** ("Cartão de outra pessoa"): only for money the company will **not** pay back, and the screen says so. Everything open on the installment is settled on `paid_on` by an offset of purpose `paid_by_other`, with `label_id`. No account moves; the expense counts once, on that day, as paid by others.
- **`true`, a reimbursement**: nothing is settled. The installment stays open and is owed to `partner_id`. The title keeps its own partner (the supplier, for the supplier reports). The expense counts when the company pays the person, by the normal settlement.

Rules of both: a payable of the company, not removed, never an inter-company one, with something open on that installment; `paid_on` not after today; the month of `paid_on` not closed, also to undo. One record per installment at a time. Label, partner and title are of the active company.

A reimbursement is refused on a payroll payment and on a tax guide (origins `employee_payment` and `monthly_withholding`). While a title has a live reimbursement:

- its amounts can't change (`title_has_settlements`) and it can't be removed or erased (`title_marked_for_reimbursement`); its dates can;
- what was settled on that installment before the mark is neither reversed nor given another amount (`installment_marked_for_reimbursement`), whatever it was: a payment, a barter, a "Não cobrar" or an inter-company payment. Otherwise the person would be owed more than they paid. What was settled after the mark is the company paying the person, and is reversed as usual;
- a reversed exit whose sale's barter paid that installment keeps the barter, and the sale stays `reverted`, as when it was paid in money: the event can't be refused;
- a "Não cobrar" is refused, and a barter skips it;
- undoing is refused after the company paid something of it (`reimbursement_has_payment`); the payment is reversed first;
- after the company paid the person in full the reimbursement stays live, so the title's value still can't grow until that payment is reversed.

A `paid_by_other` settlement is undone only by `DELETE /titles/{id}/paid-by-other/{number}`, never by `/settlements`.

## Who is owed

The creditor of an installment is its live reimbursement's partner, or the title's partner. It decides the payee filter's totals in `GET /titles` and `/payables` (a title is found by both; found by its own partner, its row shows the whole open amount and says to whom it is owed, and the totals count only what is owed to the partner of the filter), the sócio's position and the dashboard's open amounts by partner.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| label `list` | owner or `account:read` | ordered by `name, id`, without the removed ones |
| label `register` | owner or `account:create` | `Idempotency-Key`; no card number in the name |
| label `update` | owner or `account:update` | optional `version`; also a removed label, so that a person's name can be taken out of what it paid |
| label `remove` | owner or `account:delete` | soft; what it paid keeps its name |
| `paid_by_other/register` | owner or `settlement:create` | `Idempotency-Key`; optional title `version`; a label needs a user, never an integration key |
| `paid_by_other/undo` | owner or `settlement:delete` | the label's one needs a user |

A payroll title (origin `employee_payment` or a payroll category) answers 404 to who has no `payroll:read`, before anything else about it.

Audit: `finance.card_label.register` / `.update` / `.remove` (`/name` personal); `finance.title.paid_by_other` and `finance.title.paid_by_other_undo` on the title, with ids, the amount and the label's name (`/label_name` personal), never the title's description; `payroll:read` to read a payroll title's.

## Errors

| Code | Status | When |
|---|---|---|
| `card_label_name_in_use` | 409 | another label not removed has the name |
| `paid_by_other_title` | 422 | a receivable or an inter-company title |
| `installment_settled` | 422 | nothing open on the installment |
| `title_has_settlements` | 422 | the installment is already owed to a person |
| `title_marked_for_reimbursement` | 422 | removing or erasing a title with nothing paid and an installment owed to a person |
| `installment_marked_for_reimbursement` | 422 | reversing, or giving another amount to, what was settled before the mark |
| `reimbursement_origin_excluded` | 422 | a payroll payment or a tax guide, with `reimburse: true` |
| `reimbursement_has_payment` | 422 | undoing after the company paid the person |
| `settlement_paid_by_other` | 422 | editing or reversing the settlement by `/settlements` |

The texts of the two `_marked_for_reimbursement` name the person only for who has `partner:read` and may read that title; the inter-company reversal never does.

## Tables

| Table | Description |
|---|---|
| `finance.card_labels` | labels; unique `(company_id, name)` among those not removed |
| `finance.offset_card_labels` | the label of an offset, 1:1, never changed |
| `finance.title_reimbursements` | who is owed an installment; one live per installment; only `undone_at` changes |

Export: `cartoes_de_outras_pessoas.csv`, `pagos_com_cartao_de_outra_pessoa.csv`, `contas_a_reembolsar.csv`. The company's purge deletes the three; a title's purge deletes its reimbursements.
