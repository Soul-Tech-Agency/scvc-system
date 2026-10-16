# Module: finance

The company's money: bank and cash accounts, payables and receivables with their payments and categories, grain purchase and sale contracts with their price fixations and the links between them, the lousa's price history, the purchases, sales, and withdrawals that follow the stock, the purchases of supplies, and freight.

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
| Safra do contrato | `Contract.harvest_id` |
| Preço fixo / a fixar | `Pricing::Fixed` / `Pricing::ToBeFixed` |
| Modalidade de pagamento: a prazo / por fixação / sobre rodas | `PaymentModality::Term` / `OnFixation` / `OnDelivery` |
| Fixação | a `Purchase` of a `ToBeFixed` purchase contract; a `Fixation` of a `ToBeFixed` sale contract |
| Preço da lousa / adicional | `board_price` / `premium` |
| Ligação entre contrato de compra e de venda | `ContractLink` |
| Coberto / descoberto / margem | computed from a contract's `ContractLink`s (see ContractLink) |
| Compra de grão do produtor | `Purchase` |
| Venda (saída do estoque próprio) | `Sale` |
| Saca (60 kg) | sack |
| Lousa (o preço em vigor a partir de um momento) | `BoardPrice` |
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
- A `Purchase` (the company buying a producer's grain) is registered here, in one step, with its price (the lousa in effect plus an adicional, or the producer's purchase contract) and, optionally, the installments of its payable. A fixation of a purchase contract a fixar is such a purchase: the grain becomes the company's when the producer fixes. `inventory` then moves the grain from the producer to the company's own stock with a `Purchase` transfer; if the producer no longer has it, the purchase is canceled.
- An exit from a producer's balance is a `Withdrawal`: he takes his own grain and pays the drying and cleaning fee per saca (`drying_cleaning_fee_per_sack`), a receivable.
- An exit from the company's own stock is a `Sale` to the movement's buyer: priced by a typed price (the buyer's) or by the buyer's sale contract, it generates the receivable (for a sale contract a fixar, one receivable per fixation).
- A transfer with purpose `Sale` (from the company's own stock to a producer) is also a `Sale`, to that producer: the grain he buys when he wants to withdraw more than he has, at the lousa in effect at that moment (`BoardPrice`) plus `withdrawal_markup_per_sack`.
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
| harvest_id | `Uuid` | required: every contract is for one harvest (e.g., 500 sacas of Soja 2025/26); an `inventory` harvest of the company (`HarvestCatalog`, `NotFound` otherwise) of the product's crop (`DomainError::Rule` with code `harvest_crop_mismatch`) |
| quantity | `i64` | grams; greater than 0 |
| pricing | `Pricing` | `Fixed(price_per_sack)`: the contract's price; or `ToBeFixed`: a purchase contract's purchases take the lousa in effect when each one is registered, plus `premium`; a sale contract's sales take the prices of its fixations (the buyer's, typed) |
| premium | `Option<i64>` | only for a `ToBeFixed` purchase contract, where it is required: the adicional over the lousa, in cents per saca; greater than or equal to 0; default 0 |
| payment_modality | `PaymentModality` | `Term` (a prazo), `OnFixation` (por fixação), or `OnDelivery` (sobre rodas); independent of the pricing, except that `OnFixation` needs `ToBeFixed` (`DomainError::Invalid` with field `payment_modality`). The due dates are in Titles in `docs/stock-and-pricing.md` |
| payment_term_days | `Option<i32>` | greater than or equal to 0; for `Term`, the days after each purchase or sale (after each fixation, for a `ToBeFixed` sale contract), unless `payment_due_on` is set; for `OnFixation`, the days after each fixation (default 0); absent for `OnDelivery` |
| payment_due_on | `Option<NaiveDate>` | only for `Term`: one due date for every purchase or sale (never before the purchase, sale, or fixation it pays); a `Term` contract has exactly one of `payment_term_days` and `payment_due_on` |
| delivery_from | `NaiveDate` | start of the delivery period |
| delivery_until | `NaiveDate` | end of the delivery period; not before `delivery_from` |
| notes | `Option<String>` | |
| closed_at | `Option<DateTime<Utc>>` | set by `close`; a closed contract takes no new allocations, fixations, or links |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

Computed in `get` and `list`: `delivered` (the quantity of the purchases or sales allocated to it that aren't `Canceled`: `Pending`, `Priced`, and `Reverted` ones count), `fixed` (for a sale contract, the sum of its fixations; for a purchase contract, the same as `delivered`, since each purchase is priced when registered), and, from its links, `covered`, `uncovered`, and the margin (see ContractLink).

Only purchases and sales of the contract's harvest are allocated to it: one of another harvest, or sem safra, is `DomainError::Rule` with code `contract_harvest_mismatch` ("A safra da compra ou da venda não é a safra do contrato."). A sale whose grain left from another harvest is fixed in `inventory` or `weighing` (a ticket is reverted and reposted with the contract's harvest).

### Fixation

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| contract_id | `Uuid` | an open sale contract with `ToBeFixed` pricing; a purchase contract has no fixations, because each of its purchases is priced when registered (`DomainError::Rule` with code `fixation_not_allowed`) |
| quantity | `i64` | grams; greater than 0; the contract's fixations together can't exceed its quantity |
| price_per_sack | `i64` | cents; greater than 0; the buyer's price, typed |
| fixed_on | `NaiveDate` | not in the future |
| created_at | `DateTime<Utc>` | set in `new` |

A fixation generates one receivable from the buyer (a title with the fixation as origin), for the value of the sale items it prices, due by the contract's payment modality (see Titles in `docs/stock-and-pricing.md`).

### ContractLink

Which purchase contract covers which sale contract, and for how much: for planning and margin only. A link never moves stock or money, never allocates purchases or sales, and never creates or changes a title.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| sale_contract_id | `Uuid` | a sale contract of the company, open and not removed |
| purchase_contract_id | `Uuid` | a purchase contract of the company, open and not removed, of the same product and the same harvest as the sale contract (`DomainError::Rule` with code `contracts_not_linkable`, "Só é possível ligar contratos abertos do mesmo produto e da mesma safra."); one link per pair |
| quantity | `i64` | grams; greater than 0; a contract's links together never exceed its quantity, on either side (`DomainError::Rule` with code `link_exceeds_contract`, "A quantidade ligada passa do que o contrato ainda tem livre.") |
| created_at | `DateTime<Utc>` | set in `new` |

- A sale contract can be linked to several purchase contracts, and a purchase contract to several sale contracts.
- Closing a contract keeps its links as history; removing a contract removes its links.
- Computed in a contract's `get` and `list`:

| Figure | pt-BR | How |
|---|---|---|
| `covered` | Coberto | the sum of its links' quantities |
| `uncovered` | Descoberto (sem destino, for a purchase contract) | its quantity minus `covered` |
| `average_linked_price` | Preço médio do outro lado | the linked contracts' prices, weighted by each link's quantity |
| `margin_per_sack` | Margem por saca | the sale price minus the average purchase price |
| `margin_total` | Margem total | the sum, over the links, of the value of the link's quantity at (sale price minus purchase price), with the money rules above |
| `margin_partial` | Parcial | true while a side's price isn't known for all of the linked quantity |

- A contract's price for the margin: `Fixed`, its price; a `ToBeFixed` purchase contract, the average price of its purchases; a `ToBeFixed` sale contract, the average price of its fixations. While part of it isn't priced yet, the margin uses what is priced and is marked partial; with nothing priced on a side, there is no margin ("preço a fixar").
- The margin is gross: no freight, drying, taxes, or the cost of the payment terms.
- A `margin_total` too large to compute in a 64-bit integer of cents (only with absurd quantities, around 10^17 grams or more) is `null`, with `margin_per_sack` still shown; the quantities themselves are never refused for it.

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
| spot_price | `Option<SpotPrice>` | the lousa entry it used (`board_price_id`, with its price copied into `board_price`) and the adicional (`premium`, typed, 0 when there is none), in cents per saca; not together with `contract_id` |
| contract_id | `Option<Uuid>` | a purchase contract of the producer for this product and this purchase's harvest (see Contract); not together with a spot price |
| items | `Vec<PurchaseItem>` | one item once priced: `quantity`, `price_per_sack` (`None` while unpriced), `board_price_id` (the lousa entry, when the price came from the lousa: a spot price or a `ToBeFixed` contract), and `value` |
| status | `CommercialStatus` | `Pending`, `Priced`, `Canceled`, or `Reverted`; once `Priced`, it has a payable (a title with this purchase as origin) |
| stock_movement_id | `Option<Uuid>` | the `Purchase` transfer that moved the grain, recorded when its `MovementRegistered` arrives; `None` until then |
| rejection_code | `Option<String>` | the code of the `PurchaseRejected` that canceled it, if any |

### Sale

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| movement_id | `Uuid` | the exit from the company's own stock |
| movement_kind | `MovementKind` | `Exit` (an exit from the company's own stock) or `Transfer` (a `Sale` transfer to a producer) |
| ticket_id | `Option<Uuid>` | the ticket, when the movement came from one |
| buyer_id | `Option<Uuid>` | starts as the movement's `counterparty_id`; can be set while `Pending` |
| product_id | `Uuid` | |
| quantity | `i64` | grams |
| sold_on | `NaiveDate` | the date of the movement's `occurred_at` |
| occurred_at | `DateTime<Utc>` | the movement's `occurred_at`, the moment whose lousa prices a sale to a producer |
| harvest_id | `Option<Uuid>` | the `inventory` harvest of the grain, from the movement; `None` = sem safra |
| price_per_sack | `Option<i64>` | a typed price (the buyer's); not together with `contract_id` |
| contract_id | `Option<Uuid>` | a sale contract of the buyer for this product and this sale's harvest (see Contract) |
| items | `Vec<SaleItem>` | the priced portions: `quantity`, `price_per_sack` (`None` while unpriced), `fixation_id`, `board_price_id` (the lousa entry, for a sale to a producer priced at the lousa), and `value` |
| status | `CommercialStatus` | `Pending`, `Priced`, `Canceled`, or `Reverted`; once `Priced`, it has a receivable (a title with this sale as origin), except a sale of a `ToBeFixed` contract, whose value is in the receivables of the fixations that priced it |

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

The lousa: the price the company posts for a grain. It can change several times in the same day, so it is a price history per product: each entry is the price from a moment on.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| product_id | `Uuid` | a `Grain` product of the company |
| effective_at | `DateTime<Utc>` | when the price takes effect; defaults to now; not in the future; unique together with `company_id` and `product_id` |
| price_per_sack | `i64` | cents; greater than 0 |
| created_at | `DateTime<Utc>` | set in `new` |

- **The lousa in effect at a moment** is the product's entry with the latest `effective_at` at or before that moment. For an operation that has only a date (a purchase's `purchased_on`), it is the entry in effect at the end of that date in Brasília time (for today, the one in effect now), unless the request names another entry in effect at some moment of that date (`DomainError::Rule` with code `board_price_not_in_effect` otherwise). With no entry in effect: `DomainError::Rule` with code `board_price_missing` ("Não há lousa de {produto} em vigor nesse momento.").
- An entry never changes: a new price is a new entry. Every purchase or sale priced by the lousa keeps the entry it used (`board_price_id`) and a copy of its price, so a later entry never changes it.
- The lousa isn't per harvest: one history per product. A lousa per harvest (old and new crop priced differently) may come later as an optional harvest on an entry, which only adds a column.

### Settings

One per company. Until the owner first changes it, `get` answers the defaults (below) without writing a row; the first `update` writes the row.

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
- `PaymentModality`: `Term` (a prazo), `OnFixation` (por fixação), or `OnDelivery` (sobre rodas). Stored as `term` / `on_fixation` / `on_delivery`.
- `CommercialStatus`: `Pending`, `Priced`, `Canceled`, or `Reverted`. Stored as `pending` / `priced` / `canceled` / `reverted`.
- `InputPurchaseStatus`: `Registered`, `Canceled`, or `Reverted`. Stored as `registered` / `canceled` / `reverted`.
- `TransactionOrigin`: `Manual(category_id)`, `Settlement(settlement_id)`, or `Transfer(transfer_id)`. Stored as `origin` (`manual` / `settlement` / `transfer`), `origin_id` (`NULL` for `manual`), and `category_id` (only for `manual`).
- `TitleOrigin`: `Manual`, `Purchase(id)`, `Sale(id)`, `Fixation(id)`, `Withdrawal(id)`, `Freight(id)`, or `InputPurchase(id)`. Stored as `origin` (`manual` / `purchase` / `sale` / `fixation` / `withdrawal` / `freight` / `input_purchase`) and `origin_id` (`NULL` for `manual`).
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
contract_link:create  contract_link:read  contract_link:update  contract_link:delete
purchase:create  purchase:read  purchase:update
sale:read  sale:update
board_price:create  board_price:read  board_price:delete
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

### Contract, Fixation, and ContractLink

| Usecase | Who can | Rules |
|---|---|---|
| contract register | owner or `contract:create` | see Contract; a non-`Grain` product is `DomainError::Rule` with code `product_not_grain` |
| contract get / list | owner or `contract:read` | with the computed figures (see Contract and ContractLink); filters: `kind`, `partner_id`, `product_id`, `harvest_id`, `payment_modality`, open or closed |
| contract update | owner or `contract:update` | the notes, the delivery period, and the payment term (`payment_term_days` or `payment_due_on`, for purchases and sales from then on); the quantity, if not below what is delivered, fixed, or linked; the pricing, the `premium`, the payment modality, and the harvest only before any allocation or fixation |
| contract close | owner or `contract:update` | `CloseContractUseCase`: sets `closed_at` |
| contract remove | owner or `contract:delete` | only without allocations and fixations; also removes its links |
| fixation register | owner or `fixation:create` | see Fixation (`fixation_exceeds_contract`); then prices what waits for it and generates its receivable (see `docs/stock-and-pricing.md`). A purchase contract's fixation is a purchase register |
| fixation get / list | owner or `fixation:read` | filter: `contract_id` |
| fixation remove | owner or `fixation:delete` | only while no sale item uses it (`fixation_in_use`); a hard delete, with its receivable |
| contract link register | owner or `contract_link:create` | see ContractLink |
| contract link get / list | owner or `contract_link:read` | filters: `sale_contract_id`, `purchase_contract_id` |
| contract link update | owner or `contract_link:update` | only the quantity, with the same limits |
| contract link remove | owner or `contract_link:delete` | a hard delete |

### Purchase and Sale

| Usecase | Who can | Rules |
|---|---|---|
| purchase register | owner or `purchase:create` | `RegisterPurchaseUseCase`; see Registering a purchase in `docs/stock-and-pricing.md` |
| purchase get / list | owner or `purchase:read` | filters: `producer_id`, `product_id`, `harvest_id`, status, a period |
| purchase update | owner or `purchase:update` | sets the spot price (the lousa entry, by default the one in effect on `purchased_on`, and the adicional) or allocates the purchase to an open purchase contract of the producer for the product and the purchase's harvest, which prices it and generates its payable; only while `Pending` (`purchase_not_pending`), so a priced purchase's spot price or contract never changes; a request with neither changes nothing, and one with both is `invalid` on `contract` |
| sale get / list | owner or `sale:read` | filters: `buyer_id`, `product_id`, `harvest_id`, status, a period |
| sale update | owner or `sale:update` | sets the buyer, the typed price, or the sale contract (of the sale's harvest); only while `Pending` (`sale_not_pending`) |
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
| board price register | owner or `board_price:create` | see BoardPrice; then prices the sales waiting for a lousa in effect at their moment (see `docs/stock-and-pricing.md`) |
| board price get / list | owner or `board_price:read` | filters: `product_id`, a period by `effective_at`, and `in_effect_at` (a moment: for each product, only the entry in effect then); ordered by `effective_at DESC, id DESC` |
| board price update | — | not exposed: a new price is a new entry |
| board price remove | owner or `board_price:delete` | only an entry no purchase or sale used (`board_price_in_use`); a hard delete |
| settings get | any member of the company | |
| settings update | owner only | writes only the fields the request changes, so two updates of different fields at the same time both land; setting `drying_cleaning_fee_per_sack` values the `Pending` withdrawals; answers the settings as stored after the change |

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
| update | owner or `freight:update` | any field but `ticket_id`; when `company_pays`, recalculates the value; the payable changes only when the value, the due date, or the carrier changes, and then only while it has no settlement (`title_has_settlements`); a change that keeps them (e.g., only `terms`, without a ticket) is allowed with a settled payable, which stays as it is |
| remove | owner or `freight:delete` | only while its payable has no settlement; removes the payable too |

## Routes

The standard routes (`/accounts`, `/transactions`, `/categories`, `/titles`, `/settlements`, `/board-prices`, `/contracts`, `/fixations`, `/contract-links`, `/purchases`, `/sales`, `/withdrawals`, `/input-purchases`, `/freights`), plus `POST /accounts/{id}/transfer`, `POST /contracts/{id}/close`, `POST /sales/{id}/cancel`, `POST /withdrawals/{id}/cancel`, `GET` and `PATCH /finance/settings`, and `GET /finance/reports/categories?from=&to=` (both dates required). Sales and withdrawals have no register route (they follow the stock), purchases, sales, and withdrawals no remove or purge, input purchases only register, get, and list, and board prices no update.

- Responses embed what the screens show as flat fields: `partner_name`, `producer_name`, `buyer_name`, `supplier_name`, `carrier_name` (`PartnerDirectory.names`), `product_name` (and an input purchase item's `product_category`, `product_subcategory`, `product_unit`), `harvest_name`, `account_name`, `category_name`, and `ticket_scale_code` (`TicketDirectory`). A product, harvest, or partner the other module no longer finds has its name `null`. A response to a remove, purge, or cancel carries the names as `null`.
- A purchase or sale carries its contract as `contract_id`, `contract_kind`, `contract_partner_name`, `contract_quantity`, `contract_pricing`, `contract_price_per_sack`, `contract_premium`, and `contract_payment_modality`; a purchase, sale, withdrawal, input purchase, or freight carries its generated title as `title_id`, `title_description`, `title_amount`, `title_status` (`open`, `partial`, or `settled`), `title_overdue`, `title_next_due_on`, `title_installments_count`, and `title_has_settlements`, all `null` when it has none. A purchase also carries `stock_movement_id` and `rejection_code`; its spot price and each item carry the lousa entry's price and `effective_at`. A sale's items carry their fixation's `fixed_on` and its receivable.
- A title carries `amount`, `settled_amount`, `open_amount`, `status`, `overdue`, `has_settlements`, `next_due_on`, `version`, each installment's `open`, `status`, and `overdue`, and, for a generated title, the operation's status (`origin_status`). `GET`, `POST`, and `PATCH /titles` answer the title with its settlements not removed. `GET /titles` is ordered by the next open due date (settled titles last), then `created_at DESC, id DESC`; `status=open` keeps the titles with anything left to settle (partial and overdue included), `overdue` those with an open installment past its due date (Brasília's today), and `settled` the rest; `from` and `to` keep the titles with an installment due in the period; `origin` and `origin_id` filter by the operation. Its `meta` adds `totals`: `open_amount` and `overdue_amount` of the whole filtered set. `PATCH /titles/{id}` and `POST /settlements` take an optional `version`, the title's version the client read; a different one answers 409 `conflict`.
- A transaction carries `balance_after`, the account's balance after it (the opening balance plus the account's transactions not removed up to it, by `occurred_on`, `created_at`, then `id`), `title_id` for a settlement's transaction, and `counterpart_account_id` and `counterpart_account_name` for a transfer's side. A settlement's transaction carries its title's category as `category_id`, and the `category_id` filter finds it too. `POST /accounts/{id}/transfer` takes `to_account_id`, `amount`, `occurred_on`, and `description`, and answers both sides. An account carries its `balance` and `has_transactions`.
- A contract carries `status` (`open` or `closed`), its figures (`delivered`, `fixed`, `covered`, `uncovered`, `average_linked_price`, `margin_per_sack`, `margin_total`, `margin_partial`), `effective_price` (the fixed price, or the average price of a purchase contract's purchases or of a sale contract's fixations, rounded to the cent; `null` while nothing is priced), and `unpriced_delivered` (only for a sale contract a fixar: the delivered grams no fixation priced yet; `null` otherwise). `GET /contracts` takes `status=open|closed`. A link carries both contracts (partner, quantity, pricing, price, `effective_price`, `covered`, `uncovered`, `status`) and their product and harvest. A fixation carries `used_quantity`, `free_quantity`, and its receivable.
- `GET /purchases` takes `contract_id`; `GET /sales` takes `contract_id`, `ticket_id`, and `movement_id`; `GET /withdrawals` takes `ticket_id` and `movement_id`. Their `from` and `to` are dates on `purchased_on`, `sold_on`, or `withdrawn_on`. `GET /freights` filters `from` and `to` by the registration date in Brasília time. `GET /board-prices` takes `from` and `to` (moments, on `effective_at`), `in_effect_at` (a moment: for each product, the entry in effect then), and `in_effect_on` (a date: the entries in effect at some moment of that date in Brasília time, the one in effect when the day starts and those that took effect during it, the ones a purchase of that date may name). Lists of purchases, sales, withdrawals, and input purchases are ordered by their date, then `created_at DESC, id DESC`; settlements by `settled_on`, then `created_at DESC, id DESC`; fixations by `fixed_on`, then `created_at DESC, id DESC`; contracts, links, and freights by `created_at DESC, id DESC`.
- `POST /purchases` takes `spot_price: { board_price_id, premium }` (both optional: the entry in effect at the end of `purchased_on` and no premium) or `contract: { contract_id, board_price_id }` (`board_price_id` only for a contract a fixar), and optional `installments` (`due_on`, `amount`). `PATCH /purchases/{id}` takes the same `spot_price` or `contract`. `PATCH /sales/{id}` takes `buyer_id`, `price_per_sack`, or `contract_id`. `PATCH /withdrawals/{id}` takes `fee_per_sack`. `POST /input-purchases` takes `items` (`product_id`, `quantity`, `cost`) and either `installments` or `paid_from: { account_id, settled_on }`. `POST /freights` takes `payment: { method, rate, measure, due_on }`, where `measure` is a decimal string with up to 3 places.
- `PATCH` bodies carry only the fields that change; an unknown field answers 400 `bad_request`; `null` clears the optional fields that may be cleared (an account's `bank`; a contract's `notes`, `payment_term_days`, `payment_due_on`, `price_per_sack`, and `premium`; a freight's `payment` and `informed_value`). An update that changes nothing writes nothing.
- Names, descriptions, notes, bank details, and invoice numbers are trimmed, and are `invalid` when they hold a control character or exceed 200 characters.

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/CLAUDE.md`):

| Code | Status | Message | When |
|---|---|---|---|
| `account_name_in_use` | 409 | Já existe uma conta com este nome nesta companhia. | account `register` or `update` with the name of another account not removed |
| `account_has_transactions` | 422 | O tipo, o saldo inicial e a data de abertura não podem mudar depois do primeiro lançamento. / A conta tem lançamentos e não pode ser apagada. | account `update` of the kind or the opening after a transaction; account `purge` of an account with transactions |
| `account_has_balance` | 422 | A conta ainda tem saldo. Zere o saldo antes de remover. | account `remove` with a balance |
| `transaction_from_settlement` | 422 | Este lançamento é de uma baixa: estorne a baixa para removê-lo. | transaction `remove` of a settlement's transaction |
| `category_name_in_use` | 409 | Já existe uma categoria com este nome nesta companhia. | category `register` or `update` with the name of another category not removed |
| `category_kind_mismatch` | 422 | Use uma categoria de despesa para saídas e contas a pagar, e uma de receita para entradas e contas a receber. | a title, transaction, or input purchase with a category of the other kind |
| `system_category` | 422 | Esta categoria é usada pelo sistema e não pode ser removida. | category `remove` of a system category |
| `category_in_use` | 422 | A categoria está em uso em contas ou lançamentos e não pode ser removida. | category `remove` while a title or manual transaction not removed uses it |
| `title_generated` | 422 | Esta conta foi gerada por uma operação e não pode ser removida por aqui. Desfaça a operação. | title `remove` or `purge` of a generated title |
| `title_has_settlements` | 422 | A conta já tem baixas. Estorne as baixas antes. | changing the installments, removing, or revaluing a title with settlements (title, withdrawal, freight, fixation, and sale usecases) |
| `title_total_fixed` | 422 | O total de uma conta gerada por uma operação não pode mudar. | title `update` changing a generated title's total |
| `settlement_exceeds_installment` | 422 | O valor passa do que falta pagar desta parcela. | settlement `register` above what the installment still owes |
| `product_not_grain` | 422 | A lousa e os contratos são só para produtos da categoria Grão. | a board price, contract, or purchase of a product outside `Grain` |
| `product_is_grain` | 422 | Uma compra de insumos não leva grão: a compra de grão do produtor é registrada em Compras. | input purchase `register` with a `Grain` product |
| `board_price_exists` | 409 | Já existe uma lousa deste produto valendo a partir desse momento. | board price `register` at a moment another entry of the product already takes effect |
| `board_price_missing` | 422 | Não há lousa de {produto} em vigor nesse momento. | pricing by the lousa with no entry in effect |
| `board_price_not_in_effect` | 422 | Essa lousa não estava em vigor nessa data para este produto. | a purchase naming an entry not in effect at any moment of its date, or of another product |
| `board_price_in_use` | 422 | Esta lousa já foi usada em compras ou vendas e não pode ser apagada. | board price `remove` of an entry a purchase or sale used |
| `harvest_crop_mismatch` | 422 | A safra é de outra cultura, não da cultura do produto. | a contract or purchase with a harvest of another crop |
| `contract_closed` | 422 | O contrato está encerrado e não recebe novas entregas, fixações ou ligações. | allocating a purchase or sale to, or fixing, a closed contract |
| `contract_mismatch` | 422 | O contrato não é deste parceiro e deste produto, ou não é do tipo desta operação. | allocating a purchase or sale to a contract of another partner, product, or kind |
| `contract_harvest_mismatch` | 422 | A safra da compra ou da venda não é a safra do contrato. | allocating a purchase or sale of another harvest, or sem safra |
| `contract_in_use` | 422 | O contrato já tem compras, vendas ou fixações: o preço, o adicional, a modalidade de pagamento e a safra não mudam mais. / O contrato já tem compras, vendas ou fixações e não pode ser removido. | contract `update` of the terms, or `remove`, after an allocation or fixation |
| `contract_linked` | 422 | A safra não pode mudar enquanto o contrato tem ligações com outros contratos. | contract `update` of the harvest while it has links |
| `contract_quantity_below_used` | 422 | A quantidade não pode ficar abaixo do que já foi entregue, fixado ou ligado. | contract `update` of the quantity below what is delivered, fixed, or linked |
| `fixation_not_allowed` | 422 | Num contrato de compra, cada fixação é uma compra: registre a compra pelo contrato. / Só contratos de venda a fixar recebem fixações. | fixation `register` on a purchase contract or a fixed sale contract |
| `fixation_exceeds_contract` | 422 | As fixações passam da quantidade do contrato. | fixation `register` past the contract's quantity |
| `fixation_in_use` | 422 | Esta fixação já precificou vendas e não pode ser apagada. | fixation `remove` while an item of a sale not canceled uses it |
| `contracts_not_linkable` | 422 | Só é possível ligar contratos abertos do mesmo produto e da mesma safra. | contract link `register` of contracts that aren't an open sale and an open purchase contract of the same product and harvest |
| `link_exceeds_contract` | 422 | A quantidade ligada passa do que o contrato ainda tem livre. | contract link `register` or `update` past a contract's quantity |
| `contract_link_exists` | 409 | Esses contratos já estão ligados. Altere a quantidade da ligação. | contract link `register` of a pair already linked |
| `insufficient_stock` | 422 | O produtor não tem essa quantidade desse grão e dessa safra no armazém. | purchase `register` above the producer's balance (`StockDirectory`) |
| `installments_total_mismatch` | 422 | O total das parcelas deve ser igual ao valor da compra. / O total das parcelas deve ser igual ao total dos itens. | purchase or input purchase `register` whose installments don't add up |
| `purchase_not_pending` | 422 | Esta compra já tem preço ou foi cancelada. | purchase `update` of a purchase not `Pending` |
| `sale_not_pending` | 422 | Esta venda já tem preço ou foi cancelada. | sale `update` or `cancel` of a sale not `Pending` |
| `withdrawal_undone` | 422 | Esta retirada foi cancelada ou desfeita. | withdrawal `update` or `cancel` of a canceled or reverted withdrawal |
| `freight_payer_fixed` | 422 | Quem paga o frete não muda depois de registrado. Remova o frete e registre de novo. | freight `update` that would change `company_pays` |

A partner, product, harvest, ticket, account, category, contract, or lousa entry that doesn't exist where the request says answers 404 `not_found`. Two requests at the same time can still get the kernel's generic 409 `conflict` (see Concurrency).

## Concurrency

- Every write goes through the `UnitOfWork`: the usecase hands it a `Changes` (the entities to insert, change, or delete, its `ActionPerformed`s, its events, and the inbox entry of an event), and `PgUnitOfWork` writes them in one transaction with the outbox; with an inbox entry already recorded, it writes nothing. The usecases receive the module's repositories (`Repositories`) and ports (`Ports`) as two bundles.
- Accounts, titles, contracts, purchases, sales, withdrawals, input purchases, and freights have a `version`: a change writes only if the version is the one read (`UPDATE ... SET version = version + 1 WHERE ... AND version = $v`), otherwise `RepositoryError::Conflict` and nothing is written. A write that depends on a contract without changing it (an allocation, a fixation, a link, releasing a sale's fixation items) bumps the contract's version the same way, so two of them on one contract never interleave.
- A new transaction locks its account (`FOR SHARE`) and refuses a removed one; removing an account locks it (`FOR UPDATE`) and refuses it when its balance isn't zero; changing its kind or opening refuses it when it has transactions. Removing a category locks it and refuses it while a title or transaction not removed uses it; a new title, a title update that changes its category, a manual transaction, or an input purchase locks its category and refuses a removed one.
- Undoing or repricing a sale priced by fixations changes the fixations' receivables in the order of the receivables' ids, so two of them never lock the same receivables in opposite orders.
- Deleting a lousa entry used by a purchase or sale, or a fixation used by a sale not canceled, fails on the foreign key or the guard and answers 409 `conflict`.

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/CLAUDE.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `PartnerDirectory` | `exists(company_id, partner_id)`, `names(company_id, ids)` | `party::find_partners` |
| `ProductCatalog` | `find(company_id, ids)`: the `id`, `name`, `category`, `subcategory` (a `Grain` product's crop, to check harvests), and `unit` of the products that exist | `inventory::find_products` |
| `TicketDirectory` | `find(company_id, ids)`: the `scale_code`, `direction` (finance's own `TicketDirection`: `Inbound` or `Outbound`), `net_weight_kg`, `carrier_id` (the partner linked to the `Carrier` participant, if any), and `second_weighing_at` of the tickets that exist | `weighing::find_tickets` |
| `HarvestCatalog` | `find(company_id, ids)`: the `name` and `crop` of the harvests that exist and aren't removed | `inventory::find_harvests` |
| `StockDirectory` | `quantity(company_id, product_id, owner_id, harvest_id)`: the balance's quantity, 0 if there is none | `inventory::find_balances` |

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `find_sales(company_id, ids)` | `Vec<SaleSummary>`: `id`, `buyer_id`, `product_id`, `quantity`, `sold_on`, `ticket_id`, `status` (the `CommercialStatus` as stored: `pending`, `priced`, `canceled`, or `reverted`), `fully_priced` (every item has a price; a `canceled` or `reverted` sale may be fully priced, and a `pending` one without a buyer too, so only `status` `priced` is a sale ready to invoice), the priced items (`quantity`, `price_per_sack`, `value`), `value`, the installments of its receivable (for a sale priced by fixations, one per item: its fixation's due date and the item's value), and, when a freight exists for its ticket, the freight's `terms` and `carrier_id` | `fiscal`, through its `FinanceDirectory` port |
| `find_operation_ids(company_id, kind, ids)` | the ids, among `ids`, of the purchases, sales, input purchases, or freights (`kind`) that exist | `fiscal`, through its `FinanceDirectory` port |
| `export_company(company_id)` | the company's files for its data export, in `financeiro/`: `contas.csv`, `lancamentos.csv`, `categorias.csv`, `titulos.csv`, `parcelas.csv`, `baixas.csv`, `contratos.csv`, `fixacoes.csv`, `ligacoes_entre_contratos.csv`, `compras.csv`, `itens_das_compras.csv`, `vendas.csv`, `itens_das_vendas.csv`, `retiradas.csv`, `compras_de_insumos.csv`, `itens_das_compras_de_insumos.csv`, `lousas.csv`, `fretes.csv`, `configuracoes.csv`, in the format of `crates/data_export/CLAUDE.md`; it reads a removed company. Only stored data, no computed figures (balances, title status, contract figures); grain quantities in kg; the lousa's `effective_at` and a sale's `occurred_at` with their seconds; an input purchase item's quantity in the product's smallest unit, whose unit is in `estoque/produtos.csv` (joined by the product's id); `configuracoes.csv` always has one row, the defaults when the company never saved its settings, as `get` answers | `data_export`, through its `CompanyDataSource` port |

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
| `PurchaseRejected` | `inventory` | cancels the purchase and keeps the code as its `rejection_code` (see Registering a purchase in `docs/stock-and-pricing.md`); every code is handled the same way: `invalid` (a quantity not positive), `product_not_found`, `owner_not_found`, `harvest_not_found`, and `insufficient_stock`. The data export writes the cause in words: `invalid` as "A quantidade da compra é inválida.", the others as the purchase screen does, and an unknown code as "O estoque recusou a compra. Código: {código}" |
| `CompanyPurged` | `party` | purges all of the company's financial data (already in its data export) |

`PartnerPurged` is not consumed: titles, contracts, purchases, sales, and withdrawals keep the partner id as history.

## Audit

What the change records mark (see Audit in `backend/CLAUDE.md`):

- **Personal fields:** every text the user types, wherever a record carries it: an account's `name` and bank details (`bank_code`, `branch`, `number`), a category's `name`, a transaction's and a title's `description`, and a contract's `notes`, with the path of each place it appears (`/out/description` and `/in/description` in a transfer, `/notes` and `/contract/notes` in a contract `remove`). An input purchase's `invoice_number` is a fiscal document's number, not personal data: it stays unmarked, so a supplier purge keeps it for accounting traceability. The record of the default categories holds only the system's names and marks nothing. No record copies a partner's name, document, or contact; one that ever does marks it too.
- **Subjects:** every partner the record is about: the title's partner (also in its settlements' records), the contract's counterparty (both contracts' in a link's record, the sale contract's in a fixation's), the purchase's producer, the sale's buyer, the withdrawal's producer, the input purchase's supplier, and the freight's carrier; when an update changes a sale's buyer or a freight's carrier, both the old and the new one. Accounts, categories, transactions, lousa entries, and settings are about no partner.

## Tables

All tables live in the `finance` schema (see Migrations in `backend/CLAUDE.md`) and follow Table design in `backend/CLAUDE.md`.

| Table | Description |
|---|---|
| `finance.accounts` | accounts; with `version`; unique `(company_id, name)` among those not removed |
| `finance.bank_accounts` | the bank details of each `bank` account, 1:1 (primary key `account_id`) |
| `finance.transactions` | transactions; `origin`, `origin_id`, and `category_id`, with a `CHECK` that `category_id` is set only for `manual`; indexes on `(account_id, occurred_on)` and `(origin, origin_id)` |
| `finance.titles` | titles; with `version`; `origin` and `origin_id`, unique `(origin, origin_id)` where `origin_id` is set and the title isn't removed (an operation's removed title doesn't block a new one) |
| `finance.installments` | installments; primary key `(title_id, number)` |
| `finance.settlements` | settlements |
| `finance.contracts` | contracts; with `version`; `CHECK` constraints tying `price_per_sack` and `premium` to `pricing`, `on_fixation` to `to_be_fixed`, and `payment_term_days` and `payment_due_on` to `payment_modality` |
| `finance.fixations` | fixations |
| `finance.contract_links` | links between a sale contract and a purchase contract; unique `(sale_contract_id, purchase_contract_id)`; index on `purchase_contract_id` |
| `finance.purchases` | purchases; with `version`, `stock_movement_id`, and `rejection_code` (only on a canceled or reverted purchase) |
| `finance.purchase_spot_prices` | the spot price of each purchase that has one, 1:1 (primary key `purchase_id`): `board_price_id`, the copied `board_price`, and `premium` |
| `finance.purchase_items` | the items of each purchase |
| `finance.sales` | sales; with `version`, `movement_kind`, and `occurred_at`; unique `(company_id, movement_id)` |
| `finance.sale_items` | the items of each sale |
| `finance.board_prices` | the lousa's history; unique `(company_id, product_id, effective_at)`, which also serves the "in effect at" lookup |
| `finance.settings` | one row per company |
| `finance.freights` | freights; with `version`; index on `ticket_id` |
| `finance.freight_payments` | the payment of each freight the company pays, 1:1 (primary key `freight_id`) |
| `finance.withdrawals` | withdrawals; with `version`; unique `(company_id, movement_id)` |
| `finance.withdrawal_charges` | the fee of each withdrawal that has one, 1:1 (primary key `withdrawal_id`) |
| `finance.input_purchases` | input purchases; with `version` |
| `finance.input_purchase_items` | the items of each input purchase |
| `finance.categories` | categories; unique `(company_id, name)` among those not removed, and `(company_id, system_key)` where `system_key` is set |
| `finance.inbox` | events already processed (see Events in `backend/CLAUDE.md`) |

## Pending (do not implement until defined)

- Whether manual records should be able to reference a partner, so a partner purge anonymizes their text. Today manual transactions, accounts, and categories have no subject, so a partner purge never anonymizes the text marked in their audit records.
