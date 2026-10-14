# Module: finance

The company's money: bank and cash accounts, payables and receivables with their payments and categories, grain purchase and sale contracts with their price fixations, the purchases, sales, and withdrawals that follow the stock, the purchases of supplies, and freight.

**Not this module's responsibility:**
- Stock quantities and balances: `inventory` module (`finance` follows its movements)
- Partners (producers, buyers): `party` module
- Notas fiscais, issued or received: `fiscal` module

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Conta bancária / caixa | `Account` (`AccountKind::Bank` / `Cash`) |
| Lançamento na conta | `Transaction` |
| Transferência entre contas | `transfer`: two transactions with origin `Transfer` and the same `transfer_id` |
| Conta a pagar / a receber | `Title` (`TitleKind::Payable` / `Receivable`) |
| Parcela | `Installment` |
| Baixa / estorno da baixa | `Settlement` / `remove` a settlement |
| Juros e multa / desconto | `interest` / `discount` |
| Contrato de compra / de venda | `Contract` (`ContractKind::Purchase` / `Sale`) |
| Preço fixo / a fixar | `Pricing::Fixed` / `Pricing::ToBeFixed` |
| Fixação | `Fixation` |
| Preço da lousa / adicional | `board_price` / `premium` |
| Compra de grão do produtor | `Purchase` |
| Venda (saída do estoque próprio) | `Sale` |
| Saca (60 kg) | sack |
| Preço da lousa do dia | `BoardPrice` |
| Retirada (o produtor tira o grão dele do armazém) | `Withdrawal` |
| Taxa de secagem e limpeza (cobrada por saca na retirada) | `drying_cleaning_fee_per_sack` |
| Acréscimo na compra para retirada (R$ 10,00 por saca) | `withdrawal_markup_per_sack` |
| Compra de insumo (diesel, adubo, sementes, peças...) | `InputPurchase` |
| Nota do fornecedor | `invoice_number` (the nota itself is attached in `fiscal`) |
| Frete / CIF / FOB | `Freight` / `FreightTerms::Cif` / `FreightTerms::Fob` |
| Categoria (setor) | `Category` |
| Despesa / receita | `CategoryKind::Expense` / `Income` |

## Money, prices, and quantities

- Money is an integer number of cents (`i64`, `BIGINT`), never floating point. The API receives and returns cents.
- Grain prices are per saca of 60 kg, in cents (`price_per_sack`). Quantities are in grams, as in `inventory`.
- The value of a quantity is `quantity_grams × price_per_sack / 60_000`, computed in `i128` and rounded half up to the cent.
- Purchases, sales, and contracts exist only for products of the `Grain` category: for movements, by the `category` that comes in `MovementRegistered`; for contracts and board prices, checked with `ProductCatalog`. Input purchases are only for products outside it.

## The stock and the money

`finance` follows every stock movement through `inventory`'s `MovementRegistered` event. **The rules are in `docs/stock-and-pricing.md` (in this module): read it when working on purchases, sales, contracts, or fixations.** In short:

- A producer's grain is just his balance in `inventory`, never split by ticket: he can sell or withdraw up to what he has.
- A `Purchase` (the company buying a producer's grain) is registered here, in one step, with its price (the lousa plus adicional, or the producer's purchase contract) and, optionally, the installments of its payable. `inventory` then moves the grain from the producer to the company's own stock with a `Purchase` transfer; if the producer no longer has it, the purchase is canceled.
- An exit from a producer's balance is a `Withdrawal`: he takes his own grain and pays the drying and cleaning fee per saca (`drying_cleaning_fee_per_sack`), a receivable.
- An exit from the company's own stock is a `Sale` to the movement's buyer: priced by a typed price or by the buyer's sale contract, it generates the receivable.
- A transfer with purpose `Sale` (from the company's own stock to a producer) is also a `Sale`, to that producer: the grain he buys when he wants to withdraw more than he has, at that day's lousa (`BoardPrice`) plus `withdrawal_markup_per_sack`.
- A transfer with purpose `Correction` is neither a purchase nor a sale: it only fixes whose grain it is.
- A reversal (of a ticket's movement, or of a `Purchase` or `Sale` transfer) cancels the withdrawal, sale, or purchase it undoes and removes its title.
- A purchase or sale without all its prices waits (`Pending`) and generates its title once the prices arrive.

## Input purchases

A purchase of supplies (fuel, fertilizer, seeds, parts...) is registered once, in `finance`, usually from the supplier's nota fiscal: the supplier, the items with their quantities and total costs, and how it is paid.

- In one transaction, `register` saves the `InputPurchase`, its payable to the supplier, and the `InputPurchaseRegistered` event. `inventory` then registers one `Entry` per item, with its cost, in the company's own stock, which updates the item's average cost.
- Without a nota, it is the same, with `invoice_number` empty. When it was already paid, the request says from which account and on which date, and the payable is settled in the same transaction.
- With a nota, its XML or PDF can be attached in `fiscal`, linked to the input purchase.
- A purchase typed wrong is undone in `inventory`, by reversing its entries (all at once, and only while the stock still has them). `finance` then cancels it and removes its payable; if the payable already has settlements, it keeps both, marked `Reverted`. To undo one already paid, remove the settlement first.
- The payable is described as `Compra de insumos em {dd/mm/aaaa}`, or `Compra de insumos (NF {invoice_number}) em {dd/mm/aaaa}` with a nota.

## Entities

### Account

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company among accounts not removed |
| kind | `AccountKind` | `Bank` or `Cash` |
| bank | `Option<BankDetails>` | required for `Bank`, absent for `Cash`: `bank_code` (e.g., `001`), `branch`, and `number`, all required |
| opening_balance | `i64` | cents; can be negative |
| opening_on | `NaiveDate` | the date of the opening balance; no transaction before it |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

The balance is never stored: it is `opening_balance` plus the account's transactions not removed, computed in `get` and `list`.

### Transaction

Money in or out of an account.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| account_id | `Uuid` | an account of the company, not removed |
| direction | `CashDirection` | `In` or `Out` |
| amount | `i64` | cents; greater than 0 |
| occurred_on | `NaiveDate` | not before the account's `opening_on` |
| description | `String` | required |
| origin | `TransactionOrigin` | `Manual(category_id)`: typed by the user, with an `Income` category for `In` or an `Expense` one for `Out`; `Settlement(settlement_id)`: created by a settlement, whose title carries the category; `Transfer(transfer_id)`: one side of a transfer between accounts, both sides with the same `transfer_id` |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

### Title

Aggregate: loaded and saved together with its installments, with a `version` (see Concurrency in `backend/CLAUDE.md`).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| kind | `TitleKind` | `Payable` or `Receivable` |
| partner_id | `Uuid` | who pays or gets paid; must exist in the company (`PartnerDirectory`) |
| description | `String` | required |
| category_id | `Uuid` | an `Expense` category for a payable, an `Income` one for a receivable (`DomainError::Rule` with code `category_kind_mismatch`); a generated title gets its system category (see Category) |
| origin | `TitleOrigin` | `Manual`, or the operation that generated it: `Purchase(id)`, `Sale(id)`, `Withdrawal(id)`, `Freight(id)`, or `InputPurchase(id)` |
| installments | `Vec<Installment>` | at least one |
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

### Contract

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| kind | `ContractKind` | `Purchase` (with a producer) or `Sale` (with a buyer) |
| partner_id | `Uuid` | must exist in the company (`PartnerDirectory`) |
| product_id | `Uuid` | a `Grain` product of the company |
| quantity | `i64` | grams; greater than 0 |
| pricing | `Pricing` | `Fixed(price_per_sack)` or `ToBeFixed` |
| delivery_from | `NaiveDate` | start of the delivery period |
| delivery_until | `NaiveDate` | end of the delivery period; not before `delivery_from` |
| payment_term_days | `i32` | greater than or equal to 0; days after the purchase or sale to pay |
| notes | `Option<String>` | |
| closed_at | `Option<DateTime<Utc>>` | set by `close`; a closed contract takes no new allocations or fixations |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

Computed in `get` and `list`: `delivered` (the quantity of the purchases or sales not canceled allocated to it) and `fixed` (the sum of its fixations).

### Fixation

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| contract_id | `Uuid` | an open contract with `ToBeFixed` pricing |
| quantity | `i64` | grams; greater than 0; the contract's fixations together can't exceed its quantity |
| price_per_sack | `i64` | cents; greater than 0 |
| fixed_on | `NaiveDate` | |
| created_at | `DateTime<Utc>` | set in `new` |

### Purchase

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| producer_id | `Uuid` | a partner of the company (`PartnerDirectory`) |
| product_id | `Uuid` | a `Grain` product of the company |
| quantity | `i64` | grams; greater than 0 |
| purchased_on | `NaiveDate` | not in the future |
| harvest_id | `Option<Uuid>` | the `inventory` harvest the grain comes from; `None` = sem safra |
| spot_price | `Option<SpotPrice>` | the lousa (`board_price`) and the adicional (`premium`, 0 when there is none), in cents per saca; not together with `contract_id` |
| contract_id | `Option<Uuid>` | a purchase contract of the producer for this product; not together with a spot price |
| items | `Vec<PurchaseItem>` | the priced portions: `quantity`, `price_per_sack` (`None` while unpriced), `fixation_id`, `value` |
| status | `CommercialStatus` | `Pending`, `Priced`, `Canceled`, or `Reverted`; once `Priced`, it has a payable (a title with this purchase as origin) |

### Sale

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| movement_id | `Uuid` | the exit from the company's own stock |
| ticket_id | `Option<Uuid>` | the ticket, when the movement came from one |
| buyer_id | `Option<Uuid>` | starts as the movement's `counterparty_id`; can be set while `Pending` |
| product_id | `Uuid` | |
| quantity | `i64` | grams |
| sold_on | `NaiveDate` | the date of the movement's `occurred_at` |
| harvest_id | `Option<Uuid>` | the `inventory` harvest of the grain, from the movement; `None` = sem safra |
| price_per_sack | `Option<i64>` | a typed price; not together with `contract_id` |
| contract_id | `Option<Uuid>` | a sale contract of the buyer for this product |
| items | `Vec<SaleItem>` | the priced portions: `quantity`, `price_per_sack` (`None` while unpriced), `fixation_id`, `value` |
| status | `CommercialStatus` | `Pending`, `Priced`, `Canceled`, or `Reverted`; once `Priced`, it has a receivable (a title with this sale as origin) |

### Withdrawal

A producer taking his own grain out of the warehouse. He pays only the drying and cleaning fee.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| movement_id | `Uuid` | the exit from the producer's balance |
| ticket_id | `Option<Uuid>` | the ticket, when the movement came from one |
| producer_id | `Uuid` | |
| product_id | `Uuid` | |
| quantity | `i64` | grams |
| withdrawn_on | `NaiveDate` | the date of the movement's `occurred_at` |
| harvest_id | `Option<Uuid>` | the `inventory` harvest of the grain, from the movement; `None` = sem safra |
| charge | `Option<WithdrawalCharge>` | the fee, once there is one: `fee_per_sack` (cents; starts as `drying_cleaning_fee_per_sack` from Settings, and can be changed while the receivable has no settlement, e.g., to leave out the grain he bought to withdraw) and `value` (the value of `quantity` at that fee) |
| status | `CommercialStatus` | `Pending` (no fee yet), `Priced`, `Canceled`, or `Reverted`; once `Priced` with a value above 0, it has a receivable from the producer (a title with this withdrawal as origin) |

### InputPurchase

A purchase of supplies (see Input purchases).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| supplier_id | `Uuid` | a partner of the company (`PartnerDirectory`) |
| invoice_number | `Option<String>` | the number of the supplier's nota, when there is one |
| purchased_on | `NaiveDate` | not in the future |
| category_id | `Uuid` | an `Expense` category for the payable (e.g., `Combustível`) |
| items | `Vec<InputPurchaseItem>` | at least one: `product_id` (a product of the company outside the `Grain` category, checked with `ProductCatalog`; `DomainError::Rule` with code `product_is_grain`), `quantity` (greater than 0, in the product's smallest unit), and `cost` (the item's total, in cents, greater than or equal to 0); the items' total must be greater than 0 |
| status | `InputPurchaseStatus` | `Registered`, `Canceled`, or `Reverted`; it always has a payable to the supplier of the items' total (a title with this input purchase as origin) |
| created_at | `DateTime<Utc>` | set in `new` |

### BoardPrice

The lousa of the day: the market price the company posts for a grain.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| product_id | `Uuid` | a `Grain` product of the company |
| date | `NaiveDate` | unique together with `company_id` and `product_id` |
| price_per_sack | `i64` | cents; greater than 0 |
| created_at | `DateTime<Utc>` | set in `new` |

Changing a lousa doesn't change sales already `Priced`.

### Settings

One per company, created with the defaults the first time it is read.

| Field | Type | Rules |
|---|---|---|
| company_id | `Uuid` | the primary key |
| withdrawal_markup_per_sack | `i64` | cents, greater than or equal to 0; what a producer pays above the lousa for grain he buys to withdraw; default `1000` (R$ 10,00) |
| drying_cleaning_fee_per_sack | `Option<i64>` | cents, greater than or equal to 0; the default drying and cleaning fee of a withdrawal; while it isn't set, withdrawals wait as `Pending` |

### Category

What a payable, a receivable, or a manual transaction is for (the sector of the spending), so the company sees how much goes to each one.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company among categories not removed |
| kind | `CategoryKind` | `Expense` or `Income` |
| system_key | `Option<SystemCategory>` | marks the category the system uses for its own titles; at most one per key in the company; such a category can be renamed but not removed |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

The company's categories are created the first time they are read: the system ones, `Compra de grão` (`GrainPurchase`, expense), `Venda de grão` (`GrainSale`, income), `Frete` (`Freight`, expense), and `Taxa de secagem e limpeza` (`DryingCleaningFee`, income), and these suggestions: `Energia`, `Salários`, `Combustível`, `Manutenção`, `Impostos`, and `Outras despesas` (expenses), and `Outras receitas` (income).

### Freight

The freight of a trip.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| ticket_id | `Option<Uuid>` | the trip's ticket, checked with `TicketDirectory` |
| carrier_id | `Uuid` | a partner of the company (`PartnerDirectory`); defaults to the partner linked to the ticket's `Carrier` |
| terms | `FreightTerms` | `Cif` (the seller pays) or `Fob` (the buyer pays) |
| company_pays | `bool` | with a ticket: true for an outbound ticket with `Cif` or an inbound one with `Fob`; without a ticket, chosen by the user |
| payment | `Option<FreightPayment>` | required when `company_pays`, absent otherwise: `method` (`PerKm`, `PerTon`, `PerHour`, or `Fixed`), `rate` (cents per km, per ton, or per hour, or the whole amount for `Fixed`), `measure` (the km or the hours, `rust_decimal`, `NUMERIC(12,3)`; for `PerTon`, the ticket's net weight in tons when not typed; absent for `Fixed`), `value` (cents: `rate × measure` rounded half up, or `rate` for `Fixed`), and `due_on` (the payable's due date). The payable to the carrier is a title with this freight as origin |
| informed_value | `Option<i64>` | only when the company doesn't pay: the value the carrier informed, in cents, if any |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

### Value objects

- `AccountKind`: `Bank` or `Cash`. Stored as `bank` / `cash`.
- `CashDirection`: `In` or `Out`. Stored as `in` / `out`.
- `TitleKind`: `Payable` or `Receivable`. Stored as `payable` / `receivable`.
- `ContractKind`: `Purchase` or `Sale`. Stored as `purchase` / `sale`.
- `Pricing`: `Fixed(price_per_sack)` or `ToBeFixed`. Stored as two columns: `pricing` (`fixed` / `to_be_fixed`) and `price_per_sack` (`NULL` for `to_be_fixed`).
- `CommercialStatus`: `Pending`, `Priced`, `Canceled`, or `Reverted`. Stored as `pending` / `priced` / `canceled` / `reverted`.
- `InputPurchaseStatus`: `Registered`, `Canceled`, or `Reverted`. Stored as `registered` / `canceled` / `reverted`.
- `TransactionOrigin`: `Manual(category_id)`, `Settlement(settlement_id)`, or `Transfer(transfer_id)`. Stored as `origin` (`manual` / `settlement` / `transfer`), `origin_id` (`NULL` for `manual`), and `category_id` (only for `manual`).
- `TitleOrigin`: `Manual`, `Purchase(id)`, `Sale(id)`, `Withdrawal(id)`, `Freight(id)`, or `InputPurchase(id)`. Stored as `origin` (`manual` / `purchase` / `sale` / `withdrawal` / `freight` / `input_purchase`) and `origin_id` (`NULL` for `manual`).
- `FreightTerms`: `Cif` or `Fob`. Stored as `cif` / `fob`.
- `FreightMethod`: `PerKm`, `PerTon`, `PerHour`, or `Fixed`. Stored as `per_km` / `per_ton` / `per_hour` / `fixed`.
- `CategoryKind`: `Expense` or `Income`. Stored as `expense` / `income`.
- `SystemCategory`: `GrainPurchase`, `GrainSale`, `Freight`, or `DryingCleaningFee`. Stored as `grain_purchase` / `grain_sale` / `freight` / `drying_cleaning_fee`.

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
account:create  account:read  account:update  account:delete
transaction:create  transaction:read  transaction:delete
title:create  title:read  title:update  title:delete
settlement:create  settlement:read  settlement:delete
contract:create  contract:read  contract:update  contract:delete
fixation:create  fixation:read  fixation:delete
purchase:create  purchase:read  purchase:update
sale:read  sale:update
board_price:create  board_price:read  board_price:update  board_price:delete
freight:create  freight:read  freight:update  freight:delete
withdrawal:read  withdrawal:update
input_purchase:create  input_purchase:read
category:create  category:read  category:update  category:delete
finance_report:read
```

## Usecases

### Account

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `account:create` | name unique within the company; bank details required for `Bank`, absent for `Cash` |
| get / list | owner or `account:read` | with the balance; `list` is ordered by `name, id` |
| update | owner or `account:update` | the name and the bank details; `kind`, `opening_balance`, and `opening_on` can't change after the first transaction |
| remove | owner or `account:delete` | only with a zero balance (`DomainError::Rule` with code `account_has_balance`) |
| purge | owner only | only for an account without transactions |
| transfer | owner or `transaction:create` | `TransferBetweenAccountsUseCase`: from one account to another of the company, with amount, date, and description; creates two transactions (`Out` and `In`) with origin `Transfer` and the same `transfer_id` |

### Transaction

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `transaction:create` | a manual transaction, with its category |
| get / list | owner or `transaction:read` | `list` is ordered by `occurred_on DESC, created_at DESC, id DESC`; filters: `account_id`, a period, `direction`, `category_id` |
| remove | owner or `transaction:delete` | a manual one, or a transfer's side, which removes both sides; one from a settlement is removed only with it (`DomainError::Rule` with code `transaction_from_settlement`) |

### Title

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `title:create` | a manual title, with its category and installments |
| get / list | owner or `title:read` | `list` is ordered by the next open due date; filters: `kind`, `partner_id`, `category_id`, status (open, overdue, settled), a due period, and the origin |
| update | owner or `title:update` | the description and the category, and the installments while none has a settlement; a generated title keeps its total (`DomainError::Rule` with code `title_total_fixed`) |
| remove | owner or `title:delete` | only a manual title without settlements (`title_generated`, `title_has_settlements`) |
| purge | owner only | same rule as `remove` |

### Settlement

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `settlement:create` | see Settlement; saves the title and the transaction in one transaction, with the title's version |
| get / list | owner or `settlement:read` | filters: `title_id`, `account_id`, a period |
| remove | owner or `settlement:delete` | estorno da baixa: also removes its transaction |

### Contract and Fixation

| Usecase | Who can | Rules |
|---|---|---|
| contract register | owner or `contract:create` | see Contract; a non-`Grain` product is `DomainError::Rule` with code `product_not_grain` |
| contract get / list | owner or `contract:read` | filters: `kind`, `partner_id`, `product_id`, open or closed |
| contract update | owner or `contract:update` | the notes, the delivery period, and the payment term; the quantity, if not below what is delivered and fixed; the pricing only before any allocation or fixation |
| contract close | owner or `contract:update` | `CloseContractUseCase`: sets `closed_at` |
| contract remove | owner or `contract:delete` | only without allocations and fixations |
| fixation register | owner or `fixation:create` | see Fixation (`fixation_exceeds_contract`); then prices what waits for it (see `docs/stock-and-pricing.md`) |
| fixation get / list | owner or `fixation:read` | filter: `contract_id` |
| fixation remove | owner or `fixation:delete` | only while no purchase or sale item uses it (`fixation_in_use`); a hard delete |

### Purchase and Sale

| Usecase | Who can | Rules |
|---|---|---|
| purchase register | owner or `purchase:create` | `RegisterPurchaseUseCase`; see Registering a purchase in `docs/stock-and-pricing.md` |
| purchase get / list | owner or `purchase:read` | filters: `producer_id`, `product_id`, `harvest_id`, status, a period |
| purchase update | owner or `purchase:update` | sets the spot price (lousa and adicional) or allocates the purchase to an open purchase contract of the producer for the product, or undoes either; only while `Pending` (`purchase_not_pending`) |
| sale get / list | owner or `sale:read` | filters: `buyer_id`, `product_id`, `harvest_id`, status, a period |
| sale update | owner or `sale:update` | sets the buyer, the typed price, or the sale contract; only while `Pending` (`sale_not_pending`) |
| sale cancel | owner or `sale:update` | `CancelSaleUseCase`: a `Pending` sale that isn't a sale (an exit for another reason) becomes `Canceled` |
| withdrawal get / list | owner or `withdrawal:read` | filters: `producer_id`, `product_id`, `harvest_id`, status, a period |
| withdrawal update | owner or `withdrawal:update` | sets `fee_per_sack`; then values the withdrawal and creates or updates its receivable, only while it has no settlement (`title_has_settlements`) |
| withdrawal cancel | owner or `withdrawal:update` | `CancelWithdrawalUseCase`: a withdrawal that shouldn't be charged becomes `Canceled`, and its receivable is removed, if it has no settlement |
| apply_movement | `System` only | `ApplyMovementUseCase`, called by the `MovementRegistered` subscriber (see `docs/stock-and-pricing.md`) |

Sales and withdrawals are never created through the API: they follow the stock. Purchases, sales, and withdrawals are never removed or purged: a mistake is undone by reversing their movement in `inventory`.

### InputPurchase

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `input_purchase:create` | see InputPurchase and Input purchases; the request has either the payable's installments, whose total must equal the items' total (`DomainError::Rule` with code `installments_total_mismatch`), or `paid_from` (`account_id` and `settled_on`) for a purchase already paid: then the payable has one installment, due and settled on that date |
| get / list | owner or `input_purchase:read` | filters: `supplier_id`, `product_id`, status, a period by `purchased_on` |
| update / remove / purge | — | not exposed: a purchase typed wrong is reversed in `inventory` (see Input purchases); its payable's installments and category change through title `update` |

### BoardPrice and Settings

| Usecase | Who can | Rules |
|---|---|---|
| board price register | owner or `board_price:create` | see BoardPrice; then prices the sales waiting for that day's lousa (see `docs/stock-and-pricing.md`) |
| board price get / list | owner or `board_price:read` | filters: `product_id`, a period; ordered by `date DESC, id DESC` |
| board price update | owner or `board_price:update` | only the price |
| board price remove | owner or `board_price:delete` | a hard delete |
| settings get | any member of the company | |
| settings update | owner only | setting `drying_cleaning_fee_per_sack` values the `Pending` withdrawals |

### Category and report

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `category:create` | see Category |
| get / list | owner or `category:read` | ordered by `kind, name, id`; filter: `kind` |
| update | owner or `category:update` | only the name |
| remove | owner or `category:delete` | not a system category (`system_category`), and only while no title or transaction not removed uses it (`category_in_use`) |
| report | owner or `finance_report:read` | `CategoryReportUseCase`, `GET /finance/reports/categories?from=&to=`: for each category, `due` (its titles' installments due in the period) and `done` (what was settled in the period on its titles, `amount + interest - discount`, plus its manual transactions in the period) |

### Freight

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `freight:create` | see Freight; when `company_pays`, generates the payable to the carrier in the same transaction |
| get / list | owner or `freight:read` | filters: `ticket_id`, `carrier_id`, `company_pays`, a period |
| update | owner or `freight:update` | any field but `ticket_id`; when `company_pays`, recalculates the value and updates the payable, only while it has no settlement (`title_has_settlements`) |
| remove | owner or `freight:delete` | only while its payable has no settlement; removes the payable too |

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/CLAUDE.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `PartnerDirectory` | `exists(company_id, partner_id)` | `party::find_partners` |
| `ProductCatalog` | `find(company_id, ids)`: the `id`, `name`, and `category` of the products that exist | `inventory::find_products` |
| `TicketDirectory` | `find(company_id, ids)`: the `direction`, `net_weight_kg`, `carrier_id` (the partner linked to the `Carrier` participant, if any), and `second_weighing_at` of the tickets that exist | `weighing::find_tickets` |
| `HarvestCatalog` | `find(company_id, ids)`: the `crop` of the harvests that exist and aren't removed | `inventory::find_harvests` |
| `StockDirectory` | `quantity(company_id, product_id, owner_id, harvest_id)`: the balance's quantity, 0 if there is none | `inventory::find_balances` |

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `find_sales(company_id, ids)` | `Vec<SaleSummary>`: `id`, `buyer_id`, `product_id`, `quantity`, `sold_on`, `ticket_id`, the priced items (`quantity`, `price_per_sack`, `value`), `value`, the installments of its receivable, and, when a freight exists for its ticket, the freight's `terms` and `carrier_id` | `fiscal`, through its `FinanceDirectory` port |
| `find_operation_ids(company_id, kind, ids)` | the ids, among `ids`, of the purchases, sales, input purchases, or freights (`kind`) that exist | `fiscal`, through its `FinanceDirectory` port |

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `PurchaseRegistered` | after purchase `register` | `purchase_id`, `company_id`, `producer_id`, `product_id`, `harvest_id`, `quantity`, `occurred_at` (the start of `purchased_on` in Brasília time) | `inventory` (moves the grain) |
| `InputPurchaseRegistered` | after input purchase `register` | `input_purchase_id`, `company_id`, `occurred_at` (the start of `purchased_on` in Brasília time), and `items` (`product_id`, `quantity`, `cost`) | `inventory` (registers the entries) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `MovementRegistered` | `inventory` | creates purchases, sales, and withdrawals (see `docs/stock-and-pricing.md`); the reversal of an input purchase's entries cancels it (see Input purchases) |
| `PurchaseRejected` | `inventory` | cancels the purchase (see Registering a purchase in `docs/stock-and-pricing.md`) |
| `CompanyPurged` | `party` | purges all of the company's financial data |

`PartnerPurged` is not consumed: titles, contracts, purchases, sales, and withdrawals keep the partner id as history.

## Tables

All tables live in the `finance` schema (see Migrations in `backend/CLAUDE.md`) and follow Table design in `backend/CLAUDE.md`.

| Table | Description |
|---|---|
| `finance.accounts` | accounts; unique `(company_id, name)` among those not removed |
| `finance.bank_accounts` | the bank details of each `bank` account, 1:1 (primary key `account_id`) |
| `finance.transactions` | transactions; `origin`, `origin_id`, and `category_id`, with a `CHECK` that `category_id` is set only for `manual`; indexes on `(account_id, occurred_on)` and `(origin, origin_id)` |
| `finance.titles` | titles; with `version`; `origin` and `origin_id`, unique `(origin, origin_id)` where `origin_id` is set |
| `finance.installments` | installments; primary key `(title_id, number)` |
| `finance.settlements` | settlements |
| `finance.contracts` | contracts |
| `finance.fixations` | fixations |
| `finance.purchases` | purchases |
| `finance.purchase_spot_prices` | the spot price of each purchase that has one, 1:1 (primary key `purchase_id`) |
| `finance.purchase_items` | the items of each purchase |
| `finance.sales` | sales; unique `movement_id` |
| `finance.sale_items` | the items of each sale |
| `finance.board_prices` | the lousa of each day; unique `(company_id, product_id, date)` |
| `finance.settings` | one row per company |
| `finance.freights` | freights; index on `ticket_id` |
| `finance.freight_payments` | the payment of each freight the company pays, 1:1 (primary key `freight_id`) |
| `finance.withdrawals` | withdrawals; unique `movement_id` |
| `finance.withdrawal_charges` | the fee of each withdrawal that has one, 1:1 (primary key `withdrawal_id`) |
| `finance.input_purchases` | input purchases |
| `finance.input_purchase_items` | the items of each input purchase |
| `finance.categories` | categories; unique `(company_id, name)` among those not removed, and `(company_id, system_key)` where `system_key` is set |
| `finance.inbox` | events already processed (see Events in `backend/CLAUDE.md`) |

## Pending (do not implement until defined)

1. **Harvest in contracts and the lousa:** should a contract, or a day's lousa, be for one harvest (e.g., a purchase contract for Soja 2025/26)? Today they have no harvest.
