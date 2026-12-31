# Brokerage: the broker of a contract and his commissions

A purchase or sale contract may have a broker (corretor), who earns a commission on the contract. The company pays every commission, on both kinds of contract. The broker is paid on a date agreed with him, or, when none is agreed yet (e.g., "at the end of the harvest"), on a date set later. Spec: `docs/product/features/contract-broker.md` (at the repository root).

## Entities

### Brokerage

A contract's broker and the terms agreed with him. A contract has at most one current brokerage (`ended_at` empty); the ended ones stay as history, with their commissions and payables (see Changing a brokerage).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| contract_id | `Uuid` | a purchase or sale contract of the company |
| broker_id | `Uuid` | a partner of the company (`PartnerDirectory`); no type is required (the `Broker` type helps find brokers) |
| rate | `CommissionRate` | `PerSack(cents)`: per saca delivered, greater than 0 (today's way, e.g., R$ 0,10); `Percentage(i32)`: hundredths of a percent of each delivery's value, from 1 to 10_000 (a decimal string with up to 2 places in the API); `Fixed(cents)`: one amount for the whole contract, greater than 0 |
| due_on | `Option<NaiveDate>` | the payment date agreed with the broker; `None` while none is agreed |
| ended_at | `Option<DateTime<Utc>>` | set when a change after a payment ends it |
| leftover | `Option<BrokerLeftover>` | what was decided about what he still had to receive, when he left without keeping all of it: `Dropped` (given up) or `Passed` (to the next broker); `None` while he is current, and when he kept it all |
| created_at | `DateTime<Utc>` | set in `new` |

### Commission

What the broker earns: one per delivery (a purchase or sale allocated to the contract) under `PerSack` or `Percentage`, or one per brokerage under `Fixed`.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| brokerage_id | `Uuid` | |
| origin | `CommissionOrigin` | `Purchase(id)`, `Sale(id)`, `SaleAllocation(id)` (one share of a sale, #121), or `Fixed` (the brokerage's fixed amount, or what the broker before passed on to it) |
| earned_on | `NaiveDate` | the purchase's `purchased_on` or the sale's `sold_on`; for `Fixed`, the date the brokerage started |
| rate | `CommissionRate` | the rate it was valued with |
| value | `Option<i64>` | cents; `None` while a `Percentage` commission waits for its delivery's price |
| status | `CommissionStatus` | `Pending` (waiting for the price), `Earned`, `Canceled`, `Reverted`, or `Reversed` |
| created_at | `DateTime<Utc>` | set in `new` |

### Value objects

- `CommissionRate`: `PerSack`, `Percentage`, or `Fixed`, with its value. Stored as two columns: `rate_kind` (`per_sack` / `percentage` / `fixed`) and `rate_value`.
- `CommissionOrigin`: `Purchase(id)`, `Sale(id)`, `SaleAllocation(id)`, or `Fixed`. Stored as `origin` (`purchase` / `sale` / `sale_allocation` / `fixed`) and `origin_id` (`NULL` for `fixed`). A commission answers `origin_sale_id`, the sale of a `sale_allocation` one, `null` otherwise. The commission of a sale given whole to a contract may be under either origin, for good (ADR 0037 R2 moves no row): `Delivery.alternate` names the other one, and pricing, a new rate, a new brokerage, and undoing the sale look at both.
- `CommissionStatus`: stored as `pending` / `earned` / `canceled` / `reverted` / `reversed`. `Reversed` ("Estornada", ADR 0037 R2 §12.2) is a commission taken back by its `finance.commission_reversals` row: it keeps its value, counts in no payable or total, never changes again, and is not its delivery's commission any more, so the delivery can earn again.

## Commissions

- **When a delivery earns one:** in the transaction that allocates a purchase or sale to a contract with a brokerage for its day (purchase `register` or `update`, sale `update`). `PerSack`: valued at once, the value of the delivery's quantity at the rate (Money, prices, and quantities in the module's `CLAUDE.md`), e.g., 30.000 kg (500 sacas) at R$ 0,10 is R$ 50,00. `Percentage`: created `Pending`, valued when the delivery is `Priced` (a purchase with a contract at once; a sale of a contract a fixar once its fixations price all of it), as the rate on the delivery's gross value, rounded half up.
- **A sale split across contracts** (#121, decided 2026-12-01, not built; see Allocations of a sale in `docs/purchases-sales-withdrawals.md`): each allocation is a delivery and earns its own commission; ending or changing it undoes its commission by the rules here, refused (`title_has_settlements`) when the brokerage's payable has a settlement.
- **The broker of the day** (user, 2026-12-30; `brokerage::earner`): a delivery, also one registered or moved later, is of the brokerage in force on its date, even when it has ended; the day a brokerage ends is already the next one's. When a per saca or percentage broker left without keeping all he was owed, what was decided then holds for his late deliveries too: given up (`Dropped`), nobody earns them; passed on (`Passed`), the next broker does, at the rate and basis of the one who left, beside a `Fixed` amount of his too, so the contract never owes more than it did (which rate is still to be confirmed by the user); a later rate of his doesn't change them. A `Fixed` amount already pays the deliveries of its days. A change of rate or date of the same broker after a payment follows the same rule: a delivery of before it has the old terms.
- **`Fixed`:** one commission of the amount, earned when the brokerage starts (with the contract, or when the broker is set).
- **No new broker once the contract started:** a contract with no current broker and a live purchase or sale, a fixation, barter inputs, a live advance, or a charged shortfall takes none (`invalid`, `broker_id`, "O contrato já começou: para incluir um corretor, use outro contrato."), also when an earlier broker was removed. Replacing the current broker stays possible; brokerages that exist are not changed.
- **A pending sale moved off a brokered contract** (`sale update` giving it another contract, or a typed price instead of the contract): its commission there is `Reversed` (reason `allocation_ended`; `Canceled` while it has no value) and leaves that brokerage's payable; when what is left would be below what was settled on that payable, the update is refused (`title_has_settlements`).
- **Undoing a sale** (a ticket reversal or sale `cancel`; ADR 0037 R2 §12, slice 1-0c2): when the sale is `Canceled`, its commission is `Reversed`, with one `finance.commission_reversals` row of its value (reason `ticket_reversed` or `sale_canceled`, dated as the receivable's reversal, see `docs/titles-and-settlements.md`); one without a value is `Canceled`. The payable shrinks to what is still earned, never below what was settled on it (the whole of it, when it was reimbursed). What was paid with money above what is still earned becomes one `finance.broker_debit_proposals` row; a part the broker forgave ("Perdoado pelo credor") never does. The part of the payable kept only because it was paid stays apart from the commissions: a later delivery adds its full value to the payable. The commission list leaves that part, paid or forgiven, out of its `settled` total, so it never counts as the payment of a later commission. A reversal that finds something settled also writes the payable, even with the same amount, so a payment undone or another reversal at the same time answers `conflict` and is retried. A proposal waits for the user's decision, which isn't built (`broker_debit_decisions`). When the sale is `Reverted`, its commission stays as it is, like its title. **A part of a split sale** (user, 2026-12-30): when the last payment of its bill is reversed, its commission is `Reversed` in the same commit (reason `sale_canceled`, dated that day): what wasn't paid to the broker leaves his payable, and what was becomes a `finance.broker_debit_proposals` row, never a charge. `period_closed` refuses it when his payable is due in a closed month. **A whole load on one contract** follows the same rule (user, 2026-12-30), older ones billed under `sale` included, and so does a load priced by a fixation once it leaves the fixation's bill (`docs/purchases-sales-withdrawals.md`).
- **"Não cobrar" on a sale's bill** (`docs/titles-and-settlements.md`): the owner chooses whether the commission stays, as it is, or is `Reversed` whole, with the reason `not_charged`. Taken back that way it never comes back: the delivery earns no other, even when the contract's commission changes between a fixed amount and one by delivery, and also when the commission of an old whole load is still under the sale and not under its part. A commission under the sale reversed for any other reason doesn't count here: the part still earns its own. The "Não cobrar" of a bill between two companies never asks: the commission stays as it is.
- **The broker's debit after the reversal** (R2, decided by the user 2026-12-28, **not built**; today a proposal never changes): when the commission payment that gave rise to a proposal is itself undone, the proposal is canceled by itself only while nothing was collected or offset; undone in part, the proposal is reduced by that part. When the broker already returned money, or had it deducted, it is not canceled: the case is shown to the user.
- **A payment undone after its load** (`reversal::retire_undone`, in every way a payment leaves the payable: the reversal of a payment, of "Perdoado pelo credor", of an encontro, of a payment with another company's money or with another person's card): the payable loses what it kept only because of that payment, in the same commit. Nobody is owed for a load that was undone, and one that comes back is owed once. The whole payment counts as of the loads undone before, except what it marked on commissions that stand, and except a payment made after the last of those loads was undone (`CommissionRepository::last_undone_at`), which only opens the payable again. An undone purchase keeps no such moment: every payment counts, and its `Reverted` commission stays only as far as what is still settled needs it. `period_closed` refuses it while an installment it would lower is due in a closed month, paid in part or not, and when the undone purchase whose commission it would lower is of one. "Corrigir" (`to_correct: true`) is refused (`correction_of_undone_operation`) when the payable, once lowered, wouldn't take the same payment again. The debits proposed stay as they are (next rule). A payable an earlier release left open with nothing behind it settles with the next change of its contract's commissions.
- **Undoing a purchase** (see Applying a movement in `docs/stock-and-pricing.md`): when the purchase is `Canceled`, its commission is `Canceled` and leaves the payable; if the payable would fall below what was already settled on it, the commission stays, as `Reverted`, for the user to settle by hand. When the purchase is `Reverted` (its own title already had settlements and stays), its commission stays as it is, like that title.

## The payable

- One payable per brokerage, to its broker, in the system category `Comissão de corretagem` (`BrokerCommission`), with the brokerage as its origin (`TitleOrigin::Brokerage(id)`), described `Comissão de corretagem: contrato de {compra|venda} de {produto} ({safra})`.
- It is the sum of the brokerage's `Earned` and `Reverted` commissions, plus the part of the reversed ones still settled on it, in one installment due on `due_on`. It is generated, in the same transaction, once the brokerage has a `due_on` and that sum is above 0; it grows and shrinks with its commissions in the transaction that changes them; it is removed when the sum goes back to 0 without a settlement.
- **A closed month never grows** (user, 2026-12-30): when a new sale, purchase or fixation raises a payable whose last installment is due in a closed month, that installment stays, paid or not, and the difference goes to another one of the same payable, due on the last day of the current month (`Book::raise_apart`); what later deliveries add in that month joins it. A payable generated when `due_on` is already in a closed month is due that day too. What is taken off leaves the newest installment first, so an older one of a closed month is the last to change, and a person can't lower it (`docs/period-close.md`). A new installment never takes the number of one a reversed payment names. The month read as open is checked again when the change is saved (`period_closed`); an event is then tried again, and the difference goes apart. A new `due_on`, while nothing is paid, brings it back to one installment.
- Without `due_on`, there is no payable: the commissions wait, shown as "a pagar, sem data" on the contract and in the commissions' list, until the date is set.
- Its installment can't be edited through title `update`: its date and amount come from the contract ("A data desta conta vem do contrato. Mude a data de pagamento do corretor no contrato."); see Title usecases in `docs/titles-and-settlements.md`.

## The basis of a percentage

COR K10 (user, 2026-12-29: both may be chosen, per contract). `brokerage.on_net` (false by default, and for every brokerage made before this rule: the gross). On a purchase contract a `Percentage` may be taken on the net value, the delivery's gross less its withheld taxes; a sale withholds none, so `on_net` there is `invalid`. Other rate kinds drop it. Changing it is a change of terms (Changing a brokerage). A change of a priced purchase's taxes values its net commission again, paid in part or not; what was paid never changes, so a change that would leave the commission below it is refused (`commission_below_paid`) and nothing is written. The margin after the commission still takes a percentage on the contract's gross price.

## Choosing the commission paid

COR K6 (user, 2026-12-29). `POST /settlements` on a broker's payable takes `commissions: [{ commission_id, amount }]`, optional: the commissions this payment settles. Each is a counted commission of that brokerage with something open, marked once, for at most what is open; `amount` is their sum (`invalid` on `commissions`). The installment's limit still holds: the total paid never passes the balance. Kept in `finance.settlement_commissions`.

A commission was paid, first, what live payments marked on it; then, oldest first (`earned_on`, `created_at`, `id`), what the payable settled without a mark, including every payment made before this rule and every offset. Reversing a payment frees exactly what it marked. A mark on a commission canceled later counts as not marked. What the payable keeps only for a `Reversed` commission (Undoing a sale) pays no other one, in the list, here and in the "Não cobrar" preview: `settled_of_live`, in the commission entity, is the only place that says how much is left to pay the others. A payment is never corrected, marked or not (`settlement_edit_ended`): reverse it, which frees its marks, and register it again, marking the commissions anew. Paying with another company's account takes no mark.

## Changing a brokerage

The broker, the rate, and the date can change at any time, through contract `update`, also on a closed contract: closing only stops new deliveries, and the broker's payment date is often set after it (e.g., at the end of the harvest). A payment already made never changes:

- **Replacing or correcting** (COR K2): `brokerage.applies_to` says which, when nothing is paid and there is a live commission: `new_loads` ends the brokerage as after a settlement (earlier commissions stay with the old broker and rate; a `Fixed` amount of the old one stays owed beside the new one), `unpaid` moves everything, as below. It covers a change of broker and a change of rate (not the amount of a `Fixed` one). The assistant and integration keys must say it (`brokerage_applies_to`); the screen always asks; a person's request without it corrects. After a settlement only `new_loads` exists. Ending a brokerage that has earned commissions and no `due_on` needs `previous_due_on` (`brokerage_previous_due_on` without it): those commissions become the old broker's bill in the same change, the pending ones when priced. A replaced `Fixed` amount covers every load dated before the day its brokerage ended: a later switch of the new one to a rate per delivery earns nothing on them.
- **No settlement yet** on the brokerage's payable (or no payable): the change applies to the whole brokerage. A new broker takes every commission and the payable; a new rate values every commission not `Canceled` again (switching to or from `Fixed` replaces them); a new date moves the payable's due date, or generates the payable. Removing the broker (`brokerage: null`) removes the brokerage, its commissions, and its payable; with a reversed commission, the brokerage is ended instead and keeps that commission (ADR 0037 R2 §14.3).
- **After a settlement:** the commissions already earned, their broker, and their date never change. A new broker, rate, or date ends the brokerage (`ended_at`), which keeps its commissions and its payable, and starts a new one with the new terms, for the deliveries dated from that day on. A `Percentage` commission still `Pending` when its brokerage ends stays on it and is valued later at the old rate, into the old payable, unless what he still had to receive was given up or passed on (What is left when a paid broker leaves). Removing the broker ends it the same way, and later deliveries earn nothing.
- **A `Fixed` amount** belongs to the whole contract, not to deliveries: after a settlement, changing the amount (same broker) changes that commission's value and the payable, never below what was already paid (`commission_below_paid`); a new broker starts a new brokerage with the amount given for him, which the request must bring (without it, `invalid` on `rate`, "Informe a comissão do corretor."); the date doesn't change (`title_has_settlements`). A live "Perdoado pelo credor" on the broker's payable answers these refusals, and those of contract `remove` and of a pending sale moved off the contract, with "Estorne o Não cobrado antes." (see Waiving a charge or debt in `docs/titles-and-settlements.md`).
- Closing a contract keeps its brokerages. Removing a contract (only without allocations or fixations) removes its brokerages, commissions, and payables, and is refused while one of those payables has a payment (`title_has_settlements`, "A conta a pagar do corretor já tem pagamento. Estorne a baixa dela antes de remover o contrato."). Bringing the contract back (`restore` in `docs/contracts.md`) doesn't bring them.

**A commission that would be deleted** (R5, decided by the user 2026-12-28, in two releases). Removing the broker, or switching to or from `Fixed`, with nothing paid, deletes the commissions, which a commission linked to its allocation can't allow. *First release (built):* refused `contract_in_use` (`contract_has_commission_history` on removing the contract, so the screen doesn't list steps that solve nothing), with a text that says what is possible: another broker, another value of the same kind, or closing the contract, none of which deletes a commission. *Second release (not built):* the unpaid commission becomes `Reversed` ("Estornada") and the change goes through. Changing the broker is allowed in both; a commission already paid never changes.

## The margin after the commission

A contract's margin stays gross (see ContractLink in `docs/contracts.md`); the commission is shown beside it. For each link, each side's commission share, from its contract's current brokerage, is: `PerSack`, the value of the link's quantity at the rate; `Percentage`, the rate on the value of the link's quantity at that contract's price for the margin; `Fixed`, the amount × the link's quantity ÷ the contract's quantity; each rounded half up to the cent.

| Figure | pt-BR | How |
|---|---|---|
| `commission_per_sack` | Comissão por saca | the contract's own commission per saca: the `PerSack` rate; the `Percentage` rate on its price for the margin; or the `Fixed` amount over its quantity in sacas; rounded half up; `null` without a broker, and for a `Fixed` amount in a contract by value (#149), which is still owed whole |
| `margin_after_commission_total` | Margem total após comissão | `margin_total` minus both sides' commission shares over the links |
| `margin_after_commission_per_sack` | Margem por saca após comissão | `margin_after_commission_total` over the linked sacas, rounded half up |

They are partial when the margin is partial or a `Percentage` side isn't priced for all of the linked quantity, and `null` when the margin is. E.g., 500 sacas linked, sale at R$ 65,00, purchase at R$ 60,00, a sale broker at R$ 0,10 per saca: margin R$ 5,00 per saca and R$ 2.500,00; after the commission, R$ 4,90 and R$ 2.450,00.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| brokerage set, changed, or removed | owner or `contract:create` (with the contract) or `contract:update` | through contract `register` and `update` (see Contract usecases in `docs/contracts.md`); see Changing a brokerage |
| commission get / list | owner or `commission:read` | filters: `broker_id`, `contract_id`, `brokerage_id`, status, a period by `earned_on`; never created, changed, or removed through the API: commissions follow the deliveries |

## Routes

- `POST /contracts` and `PATCH /contracts/{id}` take `brokerage: { broker_id, rate: { kind, value }, due_on }` (`kind` is `per_sack`, `percentage`, or `fixed`; `value` cents, or a decimal string for `percentage`); in `PATCH`, `brokerage: null` removes the broker, and `due_on: null` clears the date. A contract carries its current `brokerage` (with `broker_name`, `commissions_total`, and its payable as `title_id`, `title_status`, `title_amount`, `title_has_settlements`; these cover only the current brokerage, and the ended ones' commissions stay in `GET /commissions`), `commission_per_sack`, `margin_after_commission_per_sack`, and `margin_after_commission_total`. The broker, his rate, and his date are the contract's terms, read with `contract:read`; the commissions' total and the payable's fields are what the company owes him, so they are `null` for a caller without `commission:read` (the owner has it).
- `GET /commissions` and `GET /commissions/{id}` answer each commission with `id`, `brokerage_id`, `contract_id`, `contract_number` (`null` for a contract without one), `contract_kind` (`purchase` or `sale`), `contract_partner_id`, `contract_partner_name` (the contract's producer or buyer), `product_name` and `harvest_name` (the contract's), `broker_id`, `broker_name`, `origin` (`purchase`, `sale`, or `fixed`) and `origin_id` (the delivery's id; `null` for `fixed`), `earned_on`, `rate` (`{ kind, value }`), `value`, `status`, and its brokerage's `due_on` and payable as `title_id` and `title_status` (all three `null` while the brokerage has no date: "a pagar, sem data"). The list is ordered by `earned_on DESC`, then `created_at DESC, id DESC`; its `meta` adds `totals`: `earned`, `without_due_date` (of brokerages without `due_on`), `open`, and `settled`, where `earned = without_due_date + open + settled`. A payable's payments split between `open` and `settled` as in Choosing the commission paid; each commission answers its `open_amount` (`null` when it counts in no payable). A purchase or sale carries its `commission` (`id`, `value`, `status`) only for a caller with `commission:read` (the owner has it); for anyone else it is `null`, as for a purchase or sale without one, so the API, not only the screen, keeps the commissions from members who may not see them.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `commission_below_paid` | 422 | O valor da comissão não pode ficar abaixo do que já foi pago ao corretor. | contract `update` lowering a `Fixed` amount below what its payable already settled; purchase `update` whose tax change would leave a net percentage commission below it (nothing is written) |
| `commission_below_paid` | 422 | Estorne o Não cobrado antes. | the same, when the amount is below what was settled only because of a live "Perdoado pelo credor" on the payable (#140 A11.2) |
| `contract_in_use` | 422 | Este contrato tem comissão de uma venda antiga, que fica no histórico. Por enquanto não dá para tirar o corretor, trocar entre valor fixo e comissão por entrega, nem excluir o contrato. Você pode trocar por outro corretor, corrigir o valor da comissão sem mudar o tipo ou encerrar o contrato. | contract `update` removing the broker or switching to or from `Fixed`, when it would delete a commission linked in `finance.sale_allocation_legacy_links` (its foreign key refuses it). Never happens before a release writes the links |
| `contract_has_commission_history` | 422 | the same text | contract `remove`, for the same reason |

A broker without a rate is `invalid` on `rate` ("Informe a comissão do corretor."); a rate out of range, or a percentage with more than 2 decimal places, is `invalid` on `rate`.

## Tables

| Table | Description |
|---|---|
| `finance.brokerages` | brokerages; index on `contract_id`; unique `contract_id` where `ended_at` is `NULL`; `leftover` (`dropped`, `passed` or `NULL`; migration `20270306100000`), which an older version leaves as it is |
| `finance.commissions` | commissions; index on `brokerage_id`; unique `(origin, origin_id)` among those neither `canceled` nor `reversed` where `origin_id` is set (`commissions_origin_active_key`; migration `20270110120000` dropped the older `commissions_origin_key`, which counted the reversed ones; user, 2026-12-13); index on `(origin, origin_id)` of the `canceled` and `reversed` ones (`commissions_inactive_origin_idx`, `20270110110000`). A `reversed` row never changes, is deleted only by the company purge, and needs its reversal at commit |
| `finance.commission_reversals` | one per reversed commission: amount, `reason_code`, reason, `reversed_on`, `created_by`, and `offset_id`, the "Não cobrar" that took it back (only, and always, with the reason `not_charged`); insert-only (deleted only by the company purge) |
| `finance.broker_debit_proposals` | the part of a reversed commission already paid to the broker (ADR 0037 R2 §12.3); insert-only, one per reversal, all of one company and brokerage |

## Paying before the buyer paid

`GET /titles/{id}` of a broker's payable of a sale contract answers `contract_sales_open_amount` to who has `sale:read`: the open amount of the receivables of the contract's sales and fixations. The "Dar baixa" dialog warns when it is above zero and never blocks (COR K4). A purchase contract answers nothing.

## Asked when the contract closes (COR-06, K5)

"Encerrar contrato" asks the payment date when the current broker's commission is a percentage with no date. It may be left empty. A typed date is saved by `PATCH /contracts/{id}` before the close; the server has no new rule.

## What is left when a paid broker leaves (COR contradiction 1, K3)

On replacing or removing a broker who was paid in part, whatever his commission, the person says what happens to what is still open: pay it, don't pay it, or pass it to the new broker. `PATCH /contracts/{id}` takes `brokerage_leftover: { keeps, passes, reason }`:

- `keeps`, from what was paid to what he earned, stays with him. It covers his commissions as a payment does (Choosing the commission paid): the marked ones first, then the oldest; each of the others drops to what is covered, or is `Canceled`, and his payable follows. A load still without a price stays his only when he keeps everything; otherwise its commission is given up too, at R$ 0,00 for good, or, with `passes`, waits for its price with the new broker, at the old percentage.
- `passes`, optional, at most the rest and only when he is replaced, goes to the new broker as one amount beside his own rate: a commission of origin `Fixed`, dated the day he starts. A later rate or a switch to a fixed amount doesn't change it. Without it, what he doesn't keep is given up.
- What was decided is kept in `leftover` and followed by the late deliveries (The broker of the day). The reason goes to the audit, with both amounts.
- A load undone after that and launched again takes its commission back as the choice left it, whatever weight or day it is typed with now: what he kept of it is his again, what was passed on or given up isn't owed twice, and nothing paid is taken back (`Book::returning`). It is the load of the same ticket; without one, the one undone of the same day; then, on a day of his, any other of his undone, the newest first, since nothing tells a load typed again apart. One undone before he left wasn't in the choice: it comes back as a late one, and nothing entered after he left takes its place. That is also so of a purchase with no moment of its undoing, left only by the versions that removed its bill instead of reversing it: they knew no choice. What a payment undone took off an undone purchase's commission doesn't come back.
- A commission of a closed month can't be lowered (`period_closed`): there he keeps it all, or the month is reopened.

Never by the assistant: it can't replace or remove a paid broker who still has something to receive, a load without a price included, whatever his commission. While a `Fixed` amount is paid in part the choice is required: a change that replaces or removes its broker without `brokerage_leftover` is `invalid` on it (422), paying him the rest included (`keeps` = all he earned). For per saca and percentage it is optional, and without it he keeps what he earned. A member or an integration key without `title:read` and `commission:read` is told that who has them must decide, and the assistant is sent to the screen, neither with the amount.

A passed on amount is no longer tied to the old broker's deliveries: undoing one of them later doesn't lower it.
