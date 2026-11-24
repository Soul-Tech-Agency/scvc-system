# Module: finance

The company's money: bank and cash accounts, payables and receivables with their payments and categories, grain purchase and sale contracts with their price fixations and the links between them, service contracts (cleaning and drying of a client's grain) with their statements, the lousa's price history, the purchases, sales, and withdrawals that follow the stock, the purchases of supplies, and freight.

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
| Fixação | a `Fixation` of a `ToBeFixed` sale contract, or of a `ToBeFixed` purchase contract with `PurchaseFixationRule::PartialFixations`; for a purchase contract created before #29 (`PerPurchase`), a `Purchase` of the contract |
| Regra de fixação da compra (contratos de antes / com fixações parciais) | `Contract.purchase_fixation_rule` (`PerPurchase` / `PartialFixations`) |
| Prazo para fixar | `Contract.fixation_deadline` |
| Entrega a fixar (grão já da empresa, sem preço) | a `Pending` `Purchase` of a `PartialFixations` contract |
| Preço da lousa / adicional | `board_price` / `premium` |
| Ligação entre contrato de compra e de venda | `ContractLink` |
| Coberto / descoberto / margem | computed from a contract's `ContractLink`s (see ContractLink) |
| Compra de grão do produtor | `Purchase` |
| Venda (saída do estoque próprio) | `Sale` |
| Saca (60 kg) | sack |
| Lousa (o preço em vigor a partir de um momento) | `BoardPrice` |
| Retirada (o produtor tira o grão dele do armazém) | `Withdrawal` |
| Taxa de secagem e limpeza (cobrada por saca na retirada) | `drying_cleaning_fee_per_sack` |
| Acréscimo na compra de grão pelo produtor (R$ 10,00 por saca) | `withdrawal_markup_per_sack` |
| Compra de insumo (diesel, adubo, sementes, peças...) | `InputPurchase` |
| Nota do fornecedor | `invoice_number` (the nota itself is attached in `fiscal`) |
| Frete / CIF / FOB | `Freight` / `FreightTerms::Cif` / `FreightTerms::Fob` |
| Contrato de prestação de serviço (limpeza, secagem) | `ServiceContract` |
| Linha de serviço / tipo de serviço | `ServiceLine` / `ServiceType` (`Cleaning` / `Drying`) |
| Ticket vinculado ao contrato de serviço | `ServiceTicketLink` |
| Medição (fechamento de serviço) / estorno da medição | `ServiceStatement` / `reverse` |
| Base de cobrança: peso líquido / peso final | `BillingBasis::NetBeforeDiscounts` / `FinalAfterDiscounts` |
| Isenta taxa de retirada | `ServiceContract.waives_withdrawal_fee` |
| Categoria (setor) | `Category` |
| Despesa / receita | `CategoryKind::Expense` / `Income` |

## Money, prices, and quantities

- Money is an integer number of cents (`i64`, `BIGINT`), never floating point. The API receives and returns cents.
- Grain prices are per saca of 60 kg, in cents (`price_per_sack`). Quantities are in grams, as in `inventory`.
- The value of a quantity is `quantity_grams × price_per_sack / 60_000`, computed in `i128` and rounded half up to the cent.
- Purchases, sales, and contracts exist only for products of the `Grain` category: for movements, by the `category` that comes in `MovementRegistered`; for contracts and board prices, checked with `ProductCatalog`. Input purchases are only for products outside it.

## The stock and the money

`finance` follows every stock movement through `inventory`'s `MovementRegistered` event. **The rules are in `docs/stock-and-pricing.md` (in this module): read it when working on purchases, sales, contracts, or fixations.** In short:

- A producer's grain is just his balance in `inventory`, never split by ticket. He can sell to the company only what he has, but he can withdraw more, and his balance goes negative (decided 2026-11-23, #32; see Negative balances in `crates/inventory/CLAUDE.md`).
- A `Purchase` (the company buying a producer's grain) is registered here, in one step, with its price (the lousa in effect plus an adicional, or the producer's purchase contract) and, optionally, the installments of its payable. Under a purchase contract a fixar (`PartialFixations`), each delivery is such a purchase, registered without a price (`Pending`): the grain becomes the company's on delivery, and the contract's fixations price it later; under a contract a fixar created before #29 (`PerPurchase`), each fixation is a purchase, and the grain becomes the company's when the producer fixes. `inventory` then moves the grain from the producer to the company's own stock with a `Purchase` transfer; if the producer no longer has it, the purchase is canceled.
- An exit from a producer's balance is a `Withdrawal`: he takes his own grain and pays the drying and cleaning fee per saca (`drying_cleaning_fee_per_sack`), a receivable. One `Withdrawal` for the movement's whole quantity, also when it takes his balance below 0, with the fee on the whole quantity (#32 N8; when the fee is charged: Pending 2); no sale is created for the part above his balance (#32 N7). A client whose service contract has `waives_withdrawal_fee` on pays no withdrawal fee (see Service contracts).
- An exit from the company's own stock is a `Sale` to the movement's buyer: priced by a typed price (the buyer's) or by the buyer's sale contract, it generates the receivable (for a sale contract a fixar, one receivable per fixation).
- A transfer with purpose `Sale` (from the company's own stock to a producer) is also a `Sale`, to that producer: grain he agrees to buy instead of owing it, optional since #32 N7 (a withdrawal above his balance no longer needs it), at the lousa in effect at that moment (`BoardPrice`) plus `withdrawal_markup_per_sack`.
- A transfer with purpose `Correction` is neither a purchase nor a sale: it only fixes whose grain it is.
- A reversal (of a ticket's movement, or of a `Purchase` or `Sale` transfer) cancels the withdrawal, sale, or purchase it undoes and removes its title.
- A purchase or sale without all its prices waits (`Pending`) and generates its title once the prices arrive.

## Input purchases

A purchase of supplies (fuel, fertilizer, seeds, parts...) is registered once, in `finance`, usually from the supplier's nota fiscal: the supplier, the items with their quantities and total costs, and how it is paid.

- In one transaction, `register` saves the `InputPurchase`, its payable to the supplier, and the `InputPurchaseRegistered` event. `inventory` then registers one `Entry` per item, with its cost, in the company's own stock, which updates the item's average cost.
- Without a nota, it is the same, with `invoice_number` empty. When it was already paid, the request says from which account and on which date, and the payable is settled in the same transaction.
- With a nota, its XML or PDF can be attached in `fiscal`, linked to the input purchase.
- If `inventory` can't register the entries (an item's product no longer exists in the company, or a quantity or cost it refuses), it registers none and answers `InputPurchaseRejected` with the code (decided 2026-11-22, board question 28). `finance` then cancels the input purchase (`Canceled`) and removes its payable (the screen shows only the cancellation text, not one per code); if the payable already has settlements, it keeps both, marked `Reverted`, as for a reversal.
- A purchase typed wrong is undone in `inventory`, by reversing its entries (all at once, and only while the stock still has them). `finance` then cancels it and removes its payable; if the payable already has settlements, it keeps both, marked `Reverted`. To undo one already paid, remove the settlement first.
- The payable is described as `Compra de insumos em {dd/mm/aaaa}`, or `Compra de insumos (NF {invoice_number}) em {dd/mm/aaaa}` with a nota.

## Service contracts

Decided 2026-11-24 (#56, answers S1–S19, `docs/product/features/service-contracts.md` at the repository root). A grain merchant also cleans and dries grain it doesn't own: the grain stays the client's (his balance in `inventory`), and the company charges a fee for the service.

- **No ownership change.** A service contract never creates a purchase, a sale, a fixation, a stock movement, or a `ContractLink`. It is its own aggregate (`ServiceContract`), never a `Contract`: it never appears in contract `get`/`list`, `covered`/`uncovered`, links, margin, fixations, or the allocation of purchases and sales, nor in any position or totals read built later (#21).
- **Only grain merchants** (S15): the service routes are gated to `GrainMerchant` by `app`, like `weighing`'s, although `finance` serves both kinds: `finance` exports them in a router of their own, with `SERVICE_COMPANY_KINDS: &[CompanyKind] = &[GrainMerchant]`, and `app` applies its company-kind gate to that router (the gate becomes per router, not only per module). Usecases still never check the kind.
- **Prices are the user's** (S1): no price, default price, or base moisture exists in code, seeds, or migrations; every price is typed on the contract's service lines. Tests use example values.
- **The weight loss stays the client's**: linking or billing a ticket never changes the ticket, the stock, or a balance. The client's balance is what the ticket posted (today the net weight; weighing Pending 1, B1.1).
- **Billed with statements, in money** (S4): the user bills the linked tickets he chooses (or a date range) whenever he wants; each confirmed statement generates one receivable. A statement is never edited: a wrong one is reversed and billed again. Payment in grain: Pending 9.
- **Derived, never stored**: billed quantity, billed amount, received, open, and progress against the estimated quantity are computed in `get`/`list` from the statements and their titles.
- **Withdrawal fee** (S7): a service contract has the option `waives_withdrawal_fee` ("Isenta taxa de retirada"), off by default. While on, the client's withdrawals of the contract's product dated in the contract's period are created with no fee (see Applying a movement, step 4, in `docs/stock-and-pricing.md`). Turning it on or off changes only withdrawals created from then on; existing ones change only through withdrawal `update` or `cancel`.
- **The drying and cleaning fee on receipt for every depositor** (#34, Pending 2) stays open: a service contract is the per-client mechanism (S8).
- **Taxes and NFS-e** (S18): v1 only records the revenue; the service note and its taxes wait for the accountant (`fiscal` Pending 8, backlog #54).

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
| description | `String` | required; personal data (it may hold a person's name): `/description` is in the `personal_fields` of its `ActionPerformed` (register, remove, and both sides of a transfer), as a title's (decided 2026-11-22, board question 34). A manual transaction names no partner, so a name typed in it isn't anonymized when a partner is purged: it is masked for readers who aren't owners and cleared with the company's purge (accepted 2026-11-22) |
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
| description | `String` | required; personal data: `/description` is in the `personal_fields` of its `ActionPerformed`, with the partner in `subject_ids` |
| category_id | `Uuid` | an `Expense` category for a payable, an `Income` one for a receivable (`DomainError::Rule` with code `category_kind_mismatch`); a generated title gets its system category (see Category) |
| origin | `TitleOrigin` | `Manual`, or the operation that generated it: `Purchase(id)`, `Sale(id)`, `Fixation(id)` (a fixation of a sale contract or of a `PartialFixations` purchase contract; see Fixation), `Withdrawal(id)`, `Freight(id)`, `InputPurchase(id)`, or `ServiceStatement(id)` |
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

Each settlement creates one transaction, with origin `Settlement`: `In` for a receivable, `Out` for a payable, of `amount + interest - discount`, which must be greater than 0. The transaction keeps copying the title's description ("Baixa da parcela n de ..."), treated as personal data: `/description` in `personal_fields` and the title's partner in `subject_ids` (decided 2026-11-22, board question 35).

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
| pricing | `Pricing` | `Fixed(price_per_sack)`: the contract's price; or `ToBeFixed`: a purchase contract's purchases take the prices of its fixations (each one the lousa in effect at the fixation plus `premium`, never typed), or, under `PerPurchase`, the lousa in effect when each purchase is registered, plus `premium`; a sale contract's sales take the prices of its fixations (the buyer's, typed) |
| purchase_fixation_rule | `PurchaseFixationRule` | read only for a `ToBeFixed` purchase contract (decided 2026-11-22, #29 F1 and F11): `PartialFixations`, every contract registered from #29 on: each delivery is a `Pending` purchase, the grain becomes the company's on delivery, and fixations price the deliveries; `PerPurchase`, the contracts that existed before #29, which keep that rule: no fixations, each fixation is a purchase priced at registration, the grain stays the producer's until then. Set once, at `register`, never changed (confirmed 2026-11-22, block L); no per-contract choice (rejected) |
| fixation_deadline | `Option<NaiveDate>` | the date by which the producer fixes (decided 2026-11-22, #29 F5); required on a `ToBeFixed` purchase contract with `PartialFixations`, absent on any other contract; never before `delivery_from`; changed by `update`, like the delivery period, with the same bound (decided 2026-11-22, #29 G3; rejected: optional, no deadline). Missing or before `delivery_from`: `DomainError::Invalid` on `fixation_deadline` (text pending `ux-ui-designer`, #29 F15) |
| premium | `Option<i64>` | only for a `ToBeFixed` purchase contract, where it is required: the adicional over the lousa, in cents per saca; greater than or equal to 0; default 0 |
| payment_modality | `PaymentModality` | `Term` (a prazo), `OnFixation` (por fixação), or `OnDelivery` (sobre rodas); independent of the pricing, except that `OnFixation` needs `ToBeFixed` (`DomainError::Invalid` with field `payment_modality`). The due dates are in Titles in `docs/stock-and-pricing.md` |
| payment_term_days | `Option<i32>` | greater than or equal to 0; for `Term`, the days after each purchase or sale (after each fixation, for a `ToBeFixed` sale contract or a `PartialFixations` purchase contract), unless `payment_due_on` is set; for `OnFixation`, the days after each fixation (default 0); absent for `OnDelivery` |
| payment_due_on | `Option<NaiveDate>` | only for `Term`: one due date for every purchase or sale (never before the purchase, sale, or fixation it pays); a `Term` contract has exactly one of `payment_term_days` and `payment_due_on` |
| delivery_from | `NaiveDate` | start of the delivery period |
| delivery_until | `NaiveDate` | end of the delivery period; not before `delivery_from` |
| notes | `Option<String>` | |
| closed_at | `Option<DateTime<Utc>>` | set by `close`; a closed contract takes no new allocations, fixations, or links |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

Computed in `get` and `list`: `delivered` (the quantity of the purchases or sales not canceled allocated to it), `fixed` (for a sale contract or a `PartialFixations` purchase contract, the sum of its fixations; for any other purchase contract, the same as `delivered`, since each purchase is priced when registered), for a `PartialFixations` purchase contract `to_fix` (`delivered` minus `fixed`, "A fixar") and `fixation_overdue` (`fixation_deadline` before today in Brasília time and `to_fix` above 0), for a sale contract or a `PartialFixations` purchase contract the average fixed price (its fixations' prices weighted by their quantities, on the sale side as on the purchase side; confirmed 2026-11-22, block L), and, from its links, `covered`, `uncovered`, and the margin (see ContractLink).

Only purchases and sales of the contract's harvest are allocated to it: one of another harvest, or sem safra, is `DomainError::Rule` with code `contract_harvest_mismatch` ("A safra da compra ou da venda não é a safra do contrato."). A sale whose grain left from another harvest is fixed in `inventory` or `weighing` (a ticket is reverted and reposted with the contract's harvest).

### Fixation

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| contract_id | `Uuid` | an open contract with `ToBeFixed` pricing: a sale contract, or a purchase contract with `PartialFixations`; a `PerPurchase` purchase contract has no fixations, because each of its purchases is priced when registered (`DomainError::Rule` with code `fixation_not_allowed`) |
| quantity | `i64` | grams; greater than 0; a sale contract's fixations together can't exceed its quantity (`fixation_exceeds_contract`); a purchase contract's fixation can't exceed its delivered and unfixed quantity, `delivered` minus `fixed` (`DomainError::Rule` with code `fixation_exceeds_delivered`; decided 2026-11-22, #29 F4: never fixing ahead of delivery) |
| price_per_sack | `i64` | cents; greater than 0; on a sale contract, the buyer's price, typed; on a purchase contract, the lousa in effect at the fixation plus the contract's `premium`, never typed (decided 2026-11-22, #29 F2; rejected: a typed or editable price), the lousa entry chosen as for a purchase's `purchased_on` (see BoardPrice); the same rule past `fixation_deadline`: the day's lousa plus the `premium` (decided 2026-11-22, #29 G4; rejected: the lousa alone) |
| board_price_id | `Option<Uuid>` | only on a purchase contract's fixation: the lousa entry it used, with its price copied into `board_price`, so a later entry never changes it |
| fixed_on | `NaiveDate` | not in the future |
| created_at | `DateTime<Utc>` | set in `new` |

- A sale contract's fixation generates one receivable from the buyer (a title with the fixation as origin), for the value of the sale items it prices, due by the contract's payment modality (see Titles in `docs/stock-and-pricing.md`).
- A purchase contract's fixation (decided 2026-11-22, #29) prices the contract's `Pending` purchases, oldest first, at once (it never exceeds what was delivered and is unfixed), and generates one payable to the producer (F3), a title with the fixation as origin, for the value of the purchase items it prices: with the installments typed in the fixation (their total must equal that value, `installments_total_mismatch`), or without them one installment due by the contract's payment modality, counted from the fixation (F10; see Titles in `docs/stock-and-pricing.md`).
- Each fixation names one of the partner's establishments (#28, `docs/product/features/branches.md` at the repository root): on a purchase contract, the producer's, default the contract's, else his main one (decided 2026-11-22, #29 F12), and its payable names it; written into this doc with the #28 slice.
- Only the contract's harvest counts: a fixation prices only purchases allocated to the contract, which are all of its harvest (see Contract, `contract_harvest_mismatch`; #29 F14).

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

- A contract's price for the margin: `Fixed`, its price; a `ToBeFixed` purchase contract with `PartialFixations`, the average price of its fixations, weighted by their quantities (decided 2026-11-22, #29 F13); a `PerPurchase` one, the average price of its purchases; a `ToBeFixed` sale contract, the average price of its fixations, weighted by their quantities (confirmed 2026-11-22, block L). While part of it isn't priced yet, the margin uses what is priced and is marked partial; with nothing priced on a side, there is no margin ("preço a fixar").
- The margin is gross: no freight, drying, taxes, or the cost of the payment terms.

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
| items | `Vec<PurchaseItem>` | the priced portions: `quantity`, `price_per_sack` (`None` while unpriced), `fixation_id` (the fixation that priced it, under a `PartialFixations` contract), `board_price_id` (the lousa entry, when the price came from the lousa: a spot price, a `PerPurchase` contract, or a fixation), and `value`; one item, except under a `PartialFixations` contract (see Items in `docs/stock-and-pricing.md`) |
| status | `CommercialStatus` | `Pending`, `Priced`, `Canceled`, or `Reverted`; once `Priced`, it has a payable (a title with this purchase as origin), except a purchase of a `PartialFixations` contract, whose value is in the payables of the fixations that priced it |
| rejection_code | `Option<String>` | the `code` of the `PurchaseRejected` that canceled or reverted it (`insufficient_stock`, `invalid_quantity`, `product_not_found`, `owner_not_found`, `harvest_not_found`, ...); `None` otherwise, and for purchases canceled before it was kept |

The text the screen shows for each `rejection_code` (approved 2026-11-22, U4):

| `rejection_code` | Text |
|---|---|
| `insufficient_stock` | A compra foi cancelada: o produtor não tinha esse grão no estoque quando ela foi registrada. |
| `invalid_quantity` | A compra foi cancelada: a quantidade é inválida. |
| `product_not_found` | A compra foi cancelada: o produto não existe mais no estoque. |
| `owner_not_found` | A compra foi cancelada: o produtor não está mais cadastrado. |
| `harvest_not_found` | A compra foi cancelada: a safra não existe mais. |
| any other | A compra foi cancelada por uma regra do estoque. Confira o saldo do produtor. |

Only a purchase is canceled because the producer lacks the grain: a sale or a withdrawal is created from a movement `inventory` already recorded, so it is never canceled for that (see `docs/stock-and-pricing.md`).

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
| charge | `Option<WithdrawalCharge>` | the fee, once there is one: `fee_per_sack` (cents; starts as `drying_cleaning_fee_per_sack` from Settings, or 0 when a service contract waives it, and can be changed while the receivable has no settlement, e.g., to leave out the grain he bought to withdraw) and `value` (the value of `quantity` at that fee) |
| waived_by_service_contract_id | `Option<Uuid>` | the service contract with `waives_withdrawal_fee` that set its fee to 0 when it was created (S7); `None` otherwise; kept as history even if the fee is changed later |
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

One per company, created with the defaults the first time it is read.

| Field | Type | Rules |
|---|---|---|
| company_id | `Uuid` | the primary key |
| withdrawal_markup_per_sack | `i64` | cents, greater than or equal to 0; what a producer pays above the lousa for grain he buys from the company (a `Sale` transfer to him, optional since #32 N7); default `1000` (R$ 10,00) |
| drying_cleaning_fee_per_sack | `Option<i64>` | cents, greater than or equal to 0; the default drying and cleaning fee of a withdrawal; while it isn't set, withdrawals wait as `Pending`. Once set, it can't go back to `None` (decided 2026-11-22, board question 40): 0 means no fee (`DomainError::Invalid` on `drying_cleaning_fee_per_sack`, "Informe a taxa. Use 0 para não cobrar.", approved) |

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

The company's categories are created the first time they are read: the system ones, `Compra de grão` (`GrainPurchase`, expense), `Venda de grão` (`GrainSale`, income), `Frete` (`Freight`, expense), and `Taxa de secagem e limpeza` (`DryingCleaningFee`, income), and these suggestions: `Energia`, `Salários`, `Combustível`, `Manutenção`, `Impostos`, and `Outras despesas` (expenses), and `Outras receitas`, `Receita de limpeza`, and `Receita de secagem` (income; S13, ordinary categories, not system ones). A company whose categories already exist gets the two new suggestions on the next read, only if no category with that name exists (not removed), recorded as `finance.category.seed`.

### Freight

The freight of a trip.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| ticket_id | `Option<Uuid>` | the trip's ticket, checked with `TicketDirectory`; a ticket has at most one freight not removed (decided 2026-11-22, board question 30; a unique partial index, a second one is `RepositoryError::Conflict`) |
| carrier_id | `Uuid` | a partner of the company (`PartnerDirectory`); defaults to the partner linked to the ticket's `Carrier` |
| terms | `FreightTerms` | `Cif` (the seller pays) or `Fob` (the buyer pays) |
| company_pays | `bool` | with a ticket: true for an outbound ticket with `Cif` or an inbound one with `Fob`; without a ticket, chosen by the user |
| payment | `Option<FreightPayment>` | required when `company_pays`, absent otherwise: `method` (`PerKm`, `PerTon`, `PerHour`, or `Fixed`), `rate` (cents per km, per ton, or per hour, or the whole amount for `Fixed`), `measure` (the km or the hours, `rust_decimal`, `NUMERIC(12,3)`; for `PerTon`, the ticket's net weight in tons when not typed; absent for `Fixed`), `value` (cents: `rate × measure` rounded half up, or `rate` for `Fixed`), and `due_on` (the payable's due date). The payable to the carrier is a title with this freight as origin |
| informed_value | `Option<i64>` | only when the company doesn't pay: the value the carrier informed, in cents, if any |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

### ServiceContract

Aggregate: loaded and saved together with its lines, with a `version`.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| partner_id | `Uuid` | the client; must exist in the company (`PartnerDirectory`) |
| product_id | `Uuid` | a `Grain` product of the company (`product_not_grain` otherwise) |
| harvest_id | `Uuid` | an `inventory` harvest of the company of the product's crop (`harvest_crop_mismatch`) |
| estimated_quantity | `Option<i64>` | grams; greater than 0 when set; informational, for progress only |
| billing_basis | `BillingBasis` | `NetBeforeDiscounts` (default: the ticket's net weight) or `FinalAfterDiscounts` (the ticket's final weight, net minus the scale's discounts) (S3) |
| payment_modality | `PaymentModality` | `Term` or `OnDelivery`; `OnFixation` is `DomainError::Invalid` on `payment_modality` (S16) |
| payment_term_days / payment_due_on | `Option<i32>` / `Option<NaiveDate>` | as on `Contract`: for `Term`, exactly one of them, counted from or never before the statement's date; absent for `OnDelivery` (due on the statement's date) |
| delivery_from / delivery_until | `NaiveDate` | the service period; `delivery_until` not before `delivery_from` |
| waives_withdrawal_fee | `bool` | "Isenta taxa de retirada"; default `false` (S7; see Service contracts) |
| notes | `Option<String>` | personal data when it names a person: `/notes` in `personal_fields` |
| lines | `Vec<ServiceLine>` | at least one; at most one per `service_type` |
| closed_at | `Option<DateTime<Utc>>` | set by `close`; a closed contract takes no new links or statements |
| version | `i64` | concurrency control |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

The trading fields of a `Contract` (`pricing`, `price_per_sack`, `premium`, `purchase_fixation_rule`, `fixation_deadline`, `quantity` as a required amount) don't exist on it: a request that sends any of them is `DomainError::Invalid` with that field, never ignored. The contract number, the signed flag, and the signed copy are decided for v1 (S9) but not specified: Pending 10.

### ServiceLine

Exists only inside a `ServiceContract`.

| Field | Type | Rules |
|---|---|---|
| service_type | `ServiceType` | `Cleaning` or `Drying`; values are only added (a storage fee, #24, may come later) |
| pricing | `ServicePricing` | `PerSack(price)`: cents per saca of 60 kg of the billing weight; `PerTon(price)`: cents per tonne of the billing weight; `PerSackPerMoisturePoint { price, base_moisture }`: only for `Drying`, cents per saca per moisture point above `base_moisture` (a percentage, `rust_decimal`, at most 3 decimal places, between 0 and 100, typed by the user, no default in code). Every price greater than 0 and typed by the user (S1). `PerSackPerMoisturePoint` on `Cleaning` is `DomainError::Invalid` on `pricing`. No moisture table (S2) |

### ServiceTicketLink

A ticket of the client linked to a service contract (S19: a ticket is linked to at most one service contract not removed).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| service_contract_id | `Uuid` | an open service contract of the company |
| ticket_id | `Uuid` | checked with `TicketDirectory`: an inbound ticket, not `third_party`, `Posted` in the stock, whose owner (the partner linked to its `Producer` participant) is the contract's client and whose product is the contract's product (`DomainError::Rule` with code `ticket_not_linkable`); not linked to another service contract not removed (`ticket_already_linked`; a unique index on `ticket_id`, a second one is `RepositoryError::Conflict`) |
| created_at | `DateTime<Utc>` | set in `new` |

A link is removed (a hard delete) only while its ticket is on no `Confirmed` statement (`ticket_billed`).

### ServiceStatement

A medição: the frozen bill of a set of linked tickets. Never edited.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| service_contract_id | `Uuid` | an open service contract |
| issued_on | `NaiveDate` | the statement's date; not in the future; the receivable's due date counts from it |
| category_id | `Uuid` | an `Income` category chosen by the user (S13; `category_kind_mismatch` otherwise); the screen proposes `Receita de limpeza` or `Receita de secagem` by the contract's lines |
| items | `Vec<ServiceStatementItem>` | at least one; one per ticket and line: `ticket_id`, `service_type`, `basis_weight_grams` (the ticket's net or final weight × 1000, by the contract's `billing_basis` at confirmation), `measured_moisture` and `moisture_points` (only for `PerSackPerMoisturePoint`), the line's pricing copied, and `value` |
| total | `i64` | cents; the sum of the items' values |
| status | `ServiceStatementStatus` | `Confirmed` or `Reversed` |
| reversed_at | `Option<DateTime<Utc>>` | set by `reverse` |
| created_at | `DateTime<Utc>` | set in `new` |

- Item values, each computed in `i128` and rounded half up to the cent: `PerSack`, `grams × price / 60_000`; `PerTon`, `grams × price / 1_000_000`; `PerSackPerMoisturePoint`, `grams × price × points / 60_000`, where `points` = measured moisture minus `base_moisture`, proportional, never below 0 (S12; e.g., 18,5% over 14% is 4,5 points).
- The measured moisture is the `measured_value` of the ticket's discount whose alias is marked as moisture in `weighing` (S11). A ticket on a `PerSackPerMoisturePoint` line without it can't be billed (`DomainError::Rule` with code `ticket_without_moisture`); the preview flags it, and the user corrects the ticket in `weighing` or leaves it out.
- A ticket is on at most one `Confirmed` statement (`ticket_billed`); a `Reversed` statement frees its tickets.
- A `Confirmed` statement with `total` above 0 has one receivable from the client, with origin `ServiceStatement(id)`, the statement's category, described `Prestação de serviço de {product} em {dd/mm/aaaa}`, with one installment due by the contract's payment modality counted from `issued_on` (see Titles in `docs/stock-and-pricing.md`); a total of 0 generates no title.
- A linked ticket later reverted in the stock, corrected, or removed in `weighing` never changes a statement (S10): contract `get` flags it (`ticket_changed_after_billing`, from `TicketDirectory`: not found, not `Posted`, or a weight different from the item's), and the user reverses the statement and bills again. An unbilled linked ticket in that state can't be billed (`ticket_not_linkable`).

### Value objects

- `AccountKind`: `Bank` or `Cash`. Stored as `bank` / `cash`.
- `CashDirection`: `In` or `Out`. Stored as `in` / `out`.
- `TitleKind`: `Payable` or `Receivable`. Stored as `payable` / `receivable`.
- `ContractKind`: `Purchase` or `Sale`. Stored as `purchase` / `sale`.
- `Pricing`: `Fixed(price_per_sack)` or `ToBeFixed`. Stored as two columns: `pricing` (`fixed` / `to_be_fixed`) and `price_per_sack` (`NULL` for `to_be_fixed`).
- `PurchaseFixationRule`: `PerPurchase` or `PartialFixations` (see Contract). Stored as `per_purchase` / `partial_fixations`.
- `PaymentModality`: `Term` (a prazo), `OnFixation` (por fixação), or `OnDelivery` (sobre rodas). Stored as `term` / `on_fixation` / `on_delivery`.
- `CommercialStatus`: `Pending`, `Priced`, `Canceled`, or `Reverted`. Stored as `pending` / `priced` / `canceled` / `reverted`.
- `InputPurchaseStatus`: `Registered`, `Canceled`, or `Reverted`. Stored as `registered` / `canceled` / `reverted`.
- `TransactionOrigin`: `Manual(category_id)`, `Settlement(settlement_id)`, or `Transfer(transfer_id)`. Stored as `origin` (`manual` / `settlement` / `transfer`), `origin_id` (`NULL` for `manual`), and `category_id` (only for `manual`).
- `TitleOrigin`: `Manual`, `Purchase(id)`, `Sale(id)`, `Fixation(id)`, `Withdrawal(id)`, `Freight(id)`, `InputPurchase(id)`, or `ServiceStatement(id)`. Stored as `origin` (`manual` / `purchase` / `sale` / `fixation` / `withdrawal` / `freight` / `input_purchase` / `service_statement`) and `origin_id` (`NULL` for `manual`); `service_statement` is a value only added to the `CHECK`.
- `ServiceType`: `Cleaning` or `Drying`. Stored as `cleaning` / `drying`.
- `ServicePricing`: `PerSack(price)`, `PerTon(price)`, or `PerSackPerMoisturePoint { price, base_moisture }`. Stored as `pricing` (`per_sack` / `per_ton` / `per_sack_per_moisture_point`), `price`, and `base_moisture` (`NUMERIC(6,3)`, only for the last, tied by a `CHECK`).
- `BillingBasis`: `NetBeforeDiscounts` or `FinalAfterDiscounts`. Stored as `net_before_discounts` / `final_after_discounts`.
- `ServiceStatementStatus`: `Confirmed` or `Reversed`. Stored as `confirmed` / `reversed`.
- `FreightTerms`: `Cif` or `Fob`. Stored as `cif` / `fob`.
- `FreightMethod`: `PerKm`, `PerTon`, `PerHour`, or `Fixed`. Stored as `per_km` / `per_ton` / `per_hour` / `fixed`.
- `CategoryKind`: `Expense` or `Income`. Stored as `expense` / `income`.
- `SystemCategory`: `GrainPurchase`, `GrainSale`, `Freight`, or `DryingCleaningFee`. Stored as `grain_purchase` / `grain_sale` / `freight` / `drying_cleaning_fee`.

## Rule error texts

Approved by the user (2026-11-22, board question 27):

| Code | Text |
|---|---|
| `name_in_use` | Já existe uma conta com este nome. (account) / Já existe uma categoria com este nome. (category) |
| `category_kind_mismatch` | A categoria não é do tipo certo (despesa ou receita). |
| `account_has_balance` | A conta ainda tem saldo. |
| `account_has_transactions` | A conta tem lançamentos e não pode ser apagada. |
| `transaction_before_opening` | A data é anterior à abertura da conta. |
| `transaction_from_settlement` | Este lançamento veio de uma baixa: estorne a baixa. |
| `title_total_fixed` | O total deste título vem da operação e não pode mudar. |
| `title_generated` | Este título foi gerado por uma operação e não pode ser excluído. |
| `title_has_settlements` | O título já tem baixas. Estorne-as antes. |
| `settlement_exceeds_installment` | O valor passa do que a parcela ainda deve. |
| `settlement_total_not_positive` | O valor da baixa, com juros e desconto, precisa ser maior que zero. |
| `purchase_not_pending` | Só é possível alterar uma compra pendente. |
| `sale_not_pending` | Só é possível alterar uma venda pendente. |
| `installments_total_mismatch` | A soma das parcelas é diferente do valor total. |
| `product_is_grain` | Compras de insumo não aceitam produtos da categoria Grãos. |
| `product_not_grain` | Este produto não é da categoria Grãos. |
| `board_price_not_in_effect` | Esta lousa não estava em vigor nessa data. |
| `board_price_missing` | Não há lousa de {produto} em vigor nesse momento. |
| `board_price_in_use` | Esta lousa já foi usada em compras ou vendas. |
| `system_category` | Categorias do sistema não podem ser excluídas. |
| `category_in_use` | A categoria está em uso. |
| `harvest_crop_mismatch` | A safra não é da cultura do produto. |
| `withdrawal_not_open` | Esta retirada foi cancelada ou desfeita e não pode mudar. |

The texts of `fixation_exceeds_delivered`, `contract_has_unfixed_grain`, `purchase_has_fixation` (#29 G2), and the `invalid` messages of `fixation_deadline` (missing; before `delivery_from`; #29 G3) come from `ux-ui-designer` (#29 F15) and are approved by the user before they are written here.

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
service_contract:create  service_contract:read  service_contract:update  service_contract:delete
service_statement:create  service_statement:read  service_statement:delete
```

`contract:*` gives no access to service contracts (S14). The `service_*` permissions belong to the `GrainMerchant`-only router: the catalog `app` builds lists them with `SERVICE_COMPANY_KINDS`, so granting them in a `Farm` is `permission_not_for_company_kind`.

## Usecases

### Account

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `account:create` | name unique within the company; bank details required for `Bank`, absent for `Cash` |
| get / list | owner or `account:read` | with the balance and `has_transactions`: whether the account has any transaction, removed ones included, the same rule that blocks `purge` (`account_has_transactions`), so the screen knows whether to offer it; computed in the same query as the balance, no extra query per account; `list` is ordered by `name, id` |
| update | owner or `account:update` | the name and the bank details; `kind`, `opening_balance`, and `opening_on` can't change after the first transaction |
| remove | owner or `account:delete` | only with a zero balance (`DomainError::Rule` with code `account_has_balance`) |
| purge | owner only | only for an account without transactions |
| transfer | owner or `transaction:create` | `TransferBetweenAccountsUseCase`: from one account to another of the company, with amount, date, and description; creates two transactions (`Out` and `In`) with origin `Transfer` and the same `transfer_id` |

### Transaction

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `transaction:create` | a manual transaction, with its category |
| get / list | owner or `transaction:read` | `list` is ordered by `occurred_on DESC, created_at DESC, id DESC`; filters: `account_id`, a period, `direction`, `category_id`. A settlement's transaction shows, and is filtered by, its title's category (read from the title, never stored on the transaction); a transfer's has none |
| remove | owner or `transaction:delete` | a manual one, or a transfer's side, which removes both sides; one from a settlement is removed only with it (`DomainError::Rule` with code `transaction_from_settlement`) |

### Title

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `title:create` | a manual title, with its category and installments |
| get / list | owner or `title:read` | `list` is ordered by the next open due date; filters: `kind`, `partner_id`, `category_id`, status (open, overdue, settled), a due period, the origin, `origin_id` (with the origin, it finds an operation's title; alone, it matches any origin), and `ids`, a comma-separated list of at most 100 UUIDs (more, or a value that isn't a UUID, is `DomainError::Invalid` with field `ids`; parsed by the kernel's shared helper), combined with the other filters, in the list's order, still paginated. Even with `ids`, removed titles are not returned (a title with settlements can't be removed, so a settlement's or a baixa transaction's title is always found) |
| update | owner or `title:update` | the description and the category, and the installments while none has a settlement; a generated title keeps its total (`DomainError::Rule` with code `title_total_fixed`) |
| remove | owner or `title:delete` | only a manual title without settlements (`title_generated`, `title_has_settlements`) |
| purge | owner only | same rule as `remove` |
| summary | owner or `title:read` | `SummarizeTitlesUseCase`, `GET /titles/summary` (`Cache-Control: no-store`; `date` is today in Brasília and `as_of` the time of the read, with the Brasília offset), for the home dashboard (`docs/product/features/home-dashboard.md`, at the repository root); changes nothing. For payables and receivables each, over the installments not fully settled of titles not removed: overdue (`due_on` before today), due today, and due in the 7 days after today, each with the count of installments and the sum of what they still owe (`amount - settled`); "today" is the current date in Brasília time. Totals only: no partner. The accounts' balances come from account `list` (`account:read`). Integration keys holding `title:read` may call it |

### Settlement

| Usecase | Who can | Rules |
|---|---|---|
| register | owner or `settlement:create` | see Settlement; saves the title and the transaction in one transaction, with the title's version |
| get / list | owner or `settlement:read` | with `direction`, the direction of the transaction it created (`in` for a receivable, `out` for a payable), read from the title's kind; filters: `title_id`, `account_id`, a period |
| remove | owner or `settlement:delete` | estorno da baixa: also removes its transaction. A settlement whose transaction is in a removed account is refused (decided 2026-11-22, board question 41: `DomainError::Rule` with code `account_removed`, "Esta baixa é de uma conta excluída e não pode ser estornada."; there is no account restore; rejected: allow it) |

### Contract, Fixation, and ContractLink

| Usecase | Who can | Rules |
|---|---|---|
| contract register | owner or `contract:create` | see Contract; a non-`Grain` product is `DomainError::Rule` with code `product_not_grain` |
| contract get / list | owner or `contract:read` | with the computed figures (see Contract and ContractLink); filters: `kind`, `partner_id`, `product_id`, `harvest_id`, `payment_modality`, open or closed, and `fixation_overdue` (the purchase contracts past their fixation deadline with grain to fix, for an employee to fix the rest at the day's lousa plus the `premium` (#29 G4) by hand; no job fixes it: decided 2026-11-22, #29 F5, rejected: automatic fixation, grain back to the producer's balance, no deadline) |
| contract update | owner or `contract:update` | the notes, the delivery period, the `fixation_deadline` of a `PartialFixations` purchase contract (never before `delivery_from`, whichever of the two changes; #29 G3), and the payment term (`payment_term_days` or `payment_due_on`, for purchases and sales from then on); the quantity, if not below what is delivered, fixed, or linked; the pricing, the `premium`, the payment modality, and the harvest only before any allocation or fixation |
| contract close | owner or `contract:update` | `CloseContractUseCase`: sets `closed_at`; a `PartialFixations` purchase contract only with no delivered grain unfixed (`to_fix` 0; `DomainError::Rule` with code `contract_has_unfixed_grain`; decided 2026-11-22, #29 F7, confirmed as the close rule in block L: the producer who gives up has his delivered grain fixed first, or its purchases reversed) |
| contract remove | owner or `contract:delete` | only without allocations and fixations; also removes its links |
| fixation register | owner or `fixation:create` | see Fixation (`fixation_exceeds_contract`, `fixation_exceeds_delivered`, `installments_total_mismatch`); then prices what waits for it and generates its receivable or payable (see `docs/stock-and-pricing.md`), in one transaction with its `ActionPerformed` (`finance.fixation.register`, the partner in `subject_ids`). A `PerPurchase` purchase contract's fixation is a purchase register (`fixation_not_allowed`) |
| fixation get / list | owner or `fixation:read` | filter: `contract_id` |
| fixation remove | owner or `fixation:delete` | a sale contract's: only while no sale item uses it (`fixation_in_use`); a purchase contract's: only while its payable has no settlement (`title_has_settlements`; decided 2026-11-22, #29 F6), and the purchase items it priced are unpriced again (their purchases back to `Pending`); a hard delete, with its title; `ActionPerformed` `finance.fixation.remove` |
| contract link register | owner or `contract_link:create` | see ContractLink |
| contract link get / list | owner or `contract_link:read` | filters: `sale_contract_id`, `purchase_contract_id` |
| contract link update | owner or `contract_link:update` | only the quantity, with the same limits |
| contract link remove | owner or `contract_link:delete` | a hard delete |

### ServiceContract and ServiceStatement

Routes: `/service-contracts`, `/service-contracts/{id}/tickets` (links), `/service-contracts/{id}/ticket-suggestions`, `/service-statements`; `GrainMerchant` only (see Service contracts).

| Usecase | Who can | Rules |
|---|---|---|
| service contract register | owner or `service_contract:create` | see ServiceContract and ServiceLine |
| service contract get / list | owner or `service_contract:read` | with the computed figures: billed quantity (the basis weight of its `Confirmed` statements' tickets), billed amount, received (settled on their titles), open, progress against `estimated_quantity`, and the tickets flagged `ticket_changed_after_billing`; filters: `partner_id`, `product_id`, `harvest_id`, open or closed; ordered by `created_at DESC, id DESC` |
| service contract update | owner or `service_contract:update` | while it has no `Confirmed` statement: every field; after: only `notes`, `delivery_until` (not before `delivery_from`), `estimated_quantity`, and `waives_withdrawal_fee` (`DomainError::Rule` with code `service_contract_billed` otherwise) |
| service contract close | owner or `service_contract:update` | `CloseServiceContractUseCase`: sets `closed_at`; allowed with linked unbilled tickets (the screen warns) |
| service contract remove | owner or `service_contract:delete` | only with no linked ticket and no statement (`service_contract_in_use`) |
| ticket link register | owner or `service_contract:update` | links one or more tickets at once (see ServiceTicketLink); all or none |
| ticket link remove | owner or `service_contract:update` | see ServiceTicketLink (`ticket_billed`) |
| ticket suggestions | owner or `service_contract:read` | the client's tickets linkable to the contract (see ServiceTicketLink), not linked to any service contract, with `second_weighing_at` in the contract's period (Brasília dates); changes nothing; nothing is linked until the user confirms |
| statement preview | owner or `service_statement:create` | `PreviewServiceStatementUseCase`, `POST /service-statements/preview`: for the given contract and tickets (or a period: its linked unbilled tickets), the items, flags (`ticket_without_moisture`, `ticket_not_linkable`), and total, exactly as confirm would compute them; changes nothing |
| statement register (confirm) | owner or `service_statement:create` | the request carries the contract, the tickets, `issued_on`, `category_id`, and the preview's `total`; recomputes, and a different total is `UseCaseError::Conflict` with code `statement_changed`; saves the statement, its receivable, and an `ActionPerformed` (`finance.service_statement.register`, the client in `subject_ids`) in one transaction |
| statement get / list | owner or `service_statement:read` | filters: `service_contract_id`, `partner_id`, status, a period by `issued_on` |
| statement reverse | owner or `service_statement:delete` | `ReverseServiceStatementUseCase`, `POST /service-statements/{id}/reverse`: only a `Confirmed` statement whose receivable has no settlement (`title_has_settlements`); becomes `Reversed` (kept), its title is removed, its tickets are free to bill again |

The rule texts (`ticket_not_linkable`, `ticket_already_linked`, `ticket_billed`, `ticket_without_moisture`, `service_contract_billed`, `service_contract_in_use`, `statement_changed`) come from `ux-ui-designer` and are approved by the user before they are written here.

### Purchase and Sale

| Usecase | Who can | Rules |
|---|---|---|
| purchase register | owner or `purchase:create` | `RegisterPurchaseUseCase`; see Registering a purchase in `docs/stock-and-pricing.md` (under a `PartialFixations` contract, a delivery, `Pending`); a harvest of another crop than the product's is `DomainError::Rule` with code `harvest_crop_mismatch` ("A safra não é da cultura do produto.") |
| purchase get / list | owner or `purchase:read` | filters: `producer_id`, `product_id`, `harvest_id`, status, a period |
| purchase update | owner or `purchase:update` | sets the spot price (the lousa entry, by default the one in effect on `purchased_on`, and the adicional) or allocates the purchase to an open purchase contract of the producer for the product and the purchase's harvest, or undoes either; only while `Pending` (`purchase_not_pending`). A `Pending` purchase with an item priced by a fixation can't be changed (`DomainError::Rule` with code `purchase_has_fixation`, text pending `ux-ui-designer`): the fixation is removed first (fixation remove) (decided 2026-11-22, #29 G2) |
| sale get / list | owner or `sale:read` | filters: `buyer_id`, `product_id`, `harvest_id`, status, a period |
| sale update | owner or `sale:update` | sets the buyer, the typed price, or the sale contract (of the sale's harvest); only while `Pending` (`sale_not_pending`). Once a sale has a buyer, it can't go back to none, and a sale to a producer from a `Transfer` always has its buyer (decided 2026-11-22, board question 37: `DomainError::Invalid` on `buyer_id`, "Informe o comprador.", approved). The buyer of a sale to a producer from a `Transfer` is fixed: it is the producer who got the grain and can't be changed (decided 2026-11-22) |
| sale cancel | owner or `sale:update` | `CancelSaleUseCase`: a `Pending` sale from an `Exit` that isn't a sale (an exit for another reason) becomes `Canceled`. A sale from a `Transfer` (the grain a producer buys to withdraw) can't be canceled (decided 2026-11-22, board question 38: `DomainError::Rule` with code `sale_not_cancelable`, "Esta venda veio de uma transferência para o produtor e não pode ser cancelada. Estorne a transferência no estoque.", approved) |
| withdrawal get / list | owner or `withdrawal:read` | filters: `producer_id`, `product_id`, `harvest_id`, status, a period |
| withdrawal update | owner or `withdrawal:update` | sets `fee_per_sack`; then values the withdrawal and creates or updates its receivable, only while it has no settlement (`title_has_settlements`) and isn't `Canceled` or `Reverted` (`DomainError::Rule` with code `withdrawal_not_open`: "Esta retirada foi cancelada ou desfeita e não pode mudar.") |
| withdrawal cancel | owner or `withdrawal:update` | `CancelWithdrawalUseCase`: a withdrawal that shouldn't be charged becomes `Canceled`, and its receivable is removed, if it has no settlement; one already `Canceled` or `Reverted` is `withdrawal_not_open` |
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
| board price remove | owner or `board_price:delete` | only an entry no purchase, sale, or fixation used (`board_price_in_use`); a hard delete |
| settings get | owner or any permission of this module (decided and confirmed 2026-11-22, board question 33; an integration key without a `finance` permission gets `Forbidden`) | the first read still creates the row (`finance.settings.seed`) |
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
| get / list | owner or `freight:read` | filters: `ticket_id`, `carrier_id`, `company_pays`, a period by `created_at` (a freight has no trip date: decided 2026-11-22, U3) |
| update | owner or `freight:update` | any field but `ticket_id`, only the ones sent: an absent field keeps the saved value (the carrier stays the one chosen; `payment` and `informed_value` are cleared with `null`, and each is dropped when the new `company_pays` doesn't allow it); `payment` is required only when the result has `company_pays` and no payment; when `company_pays`, recalculates the value and updates the payable. A freight whose payable has settlements can't be updated at all, not even its terms or informed value (`title_has_settlements`), and a freight whose ticket was reversed answers `NotFound` on any update (both confirmed 2026-11-22, board question 42) |
| remove | owner or `freight:delete` | only while its payable has no settlement; removes the payable too |

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/CLAUDE.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `PartnerDirectory` | `exists(company_id, partner_id)` | `party::find_partners` |
| `ProductCatalog` | `find(company_id, ids)`: the `id`, `name`, `category`, and `subcategory` (a `Grain` product's crop, to check harvests) of the products that exist | `inventory::find_products` |
| `TicketDirectory` | `find(company_id, ids)`: the `direction`, `net_weight_kg`, `carrier_id` (the partner linked to the `Carrier` participant, if any), and `second_weighing_at` of the tickets that exist; for service contracts also `final_weight_kg`, `owner_id` (the partner linked to the `Producer` participant), `product_id` (the product linked to its product alias), `third_party`, `stock_status`, and `moisture` (the `measured_value` of its discount whose alias is marked as moisture, if any); `search(company_id, owner_id, product_id, from, until)`: the inbound tickets of that owner and product weighed in the period | `weighing::find_tickets`, `weighing::search_tickets` |
| `HarvestCatalog` | `find(company_id, ids)`: the `crop` of the harvests that exist and aren't removed | `inventory::find_harvests` |
| `StockDirectory` | `quantity(company_id, product_id, owner_id, harvest_id)`: the balance's quantity, 0 if there is none | `inventory::find_balances` |

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `find_sales(company_id, ids)` | `Vec<SaleSummary>`: `id`, `buyer_id`, `product_id`, `quantity`, `sold_on`, `ticket_id`, the priced items (`quantity`, `price_per_sack`, `value`), `value`, the installments of its receivable (for a sale priced by fixations, one per item: its fixation's due date and the item's value), and, when a freight exists for its ticket, the freight's `terms` and `carrier_id` | `fiscal`, through its `FinanceDirectory` port |
| `find_operation_ids(company_id, kind, ids)` | the ids, among `ids`, of the purchases, sales, input purchases, or freights (`kind`) that exist | `fiscal`, through its `FinanceDirectory` port |
| `export_company(company_id)` | the company's files for its data export, in `financeiro/`: `contas.csv`, `lancamentos.csv`, `categorias.csv`, `titulos.csv`, `parcelas.csv`, `baixas.csv`, `contratos.csv`, `fixacoes.csv` (sale and purchase fixations), `ligacoes_entre_contratos.csv`, `compras.csv` (with the purchase's `rejection_code`, decided 2026-11-22), `itens_das_compras.csv`, `vendas.csv`, `itens_das_vendas.csv`, `retiradas.csv`, `contratos_de_servico.csv`, `linhas_dos_contratos_de_servico.csv`, `tickets_dos_contratos_de_servico.csv`, `medicoes.csv`, `itens_das_medicoes.csv`, `compras_de_insumos.csv`, `itens_das_compras_de_insumos.csv`, `lousas.csv`, `fretes.csv`, `configuracoes.csv`, in the format of `crates/data_export/CLAUDE.md`; it reads a removed company | `data_export`, through its `CompanyDataSource` port |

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
| `InputPurchaseRejected` | `inventory` | cancels the input purchase and removes its payable, or marks both `Reverted` when the payable has settlements (see Input purchases) |
| `CompanyPurged` | `party` | purges all of the company's financial data (already in its data export) |

`PartnerPurged` is not consumed: titles, contracts, purchases, sales, and withdrawals keep the partner id as history.

## Tables

All tables live in the `finance` schema (see Migrations in `backend/CLAUDE.md`) and follow Table design in `backend/CLAUDE.md`.

| Table | Description |
|---|---|
| `finance.accounts` | accounts; unique `(company_id, name)` among those not removed |
| `finance.bank_accounts` | the bank details of each `bank` account, 1:1 (primary key `account_id`) |
| `finance.transactions` | transactions; `origin`, `origin_id`, and `category_id`, with a `CHECK` that `category_id` is set only for `manual`; indexes on `(company_id, occurred_on DESC, created_at DESC, id DESC)`, `(company_id, account_id)` (whether an account has transactions, removed ones included, and its foreign key), `(account_id) INCLUDE (direction, amount) WHERE deleted_at IS NULL` (the balance), and `(origin, origin_id)` |
| `finance.titles` | titles; with `version`, written with `WHERE version = $v` by every change to its installments or settlements; `origin` and `origin_id`, unique `(origin, origin_id)` where `origin_id` is set and the title isn't removed; `next_due_on` (the earliest `due_on` not fully settled, `NULL` when all are), kept in the same transaction as installments and settlements; indexes on `(company_id, next_due_on, id)` (the list's order, `next_due_on` nulls last) and `(company_id, partner_id)` |
| `finance.installments` | installments; primary key `(title_id, number)`, unique `(company_id, title_id, number)`; `settled` stored, `CHECK (settled BETWEEN 0 AND amount)` |
| `finance.settlements` | settlements; foreign key `(company_id, title_id, installment_number)` to `installments`, `DEFERRABLE INITIALLY DEFERRED` because a title's write deletes and inserts its installments again; `CHECK`s `amount > 0`, `interest >= 0`, `discount >= 0`, `amount + interest - discount > 0`; indexes on `(company_id, settled_on DESC, id DESC)`, `(title_id)`, `(account_id)` |
| `finance.contracts` | contracts; `CHECK` constraints tying `price_per_sack` and `premium` to `pricing`, `on_fixation` to `to_be_fixed`, and `payment_term_days` and `payment_due_on` to `payment_modality`; `purchase_fixation_rule` and `fixation_deadline` (see below) |
| `finance.fixations` | fixations; `board_price_id` and `board_price` (nullable: only a purchase contract's fixation has them) |
| `finance.contract_links` | links between a sale contract and a purchase contract; unique `(sale_contract_id, purchase_contract_id)`; index on `purchase_contract_id` |
| `finance.purchases` | purchases; `rejection_code` (nullable), written by the `PurchaseRejected` subscriber in the same transaction as the cancellation; indexes on `(company_id, purchased_on DESC, id DESC)` and `(company_id, producer_id)` |
| `finance.purchase_spot_prices` | the spot price of each purchase that has one, 1:1 (primary key `purchase_id`): `board_price_id`, the copied `board_price`, and `premium` |
| `finance.purchase_items` | the items of each purchase; `fixation_id` (nullable: only an item priced by a purchase contract's fixation), indexed |
| `finance.sales` | sales; unique `movement_id`; `source` (`exit` / `transfer`, the movement it came from) and the movement's `occurred_at`, so a sale to a producer waiting for a lousa is found and priced at its moment; indexes on `(company_id, sold_on DESC, id DESC)` and `(company_id, buyer_id)` |
| `finance.sale_items` | the items of each sale |
| `finance.board_prices` | the lousa's history; unique `(company_id, product_id, effective_at)`, which also serves the "in effect at" lookup |
| `finance.settings` | one row per company |
| `finance.freights` | freights; indexes on `(company_id, created_at DESC, id DESC)`, `(company_id, ticket_id)`, and `(company_id, carrier_id)` |
| `finance.freight_payments` | the payment of each freight the company pays, 1:1 (primary key `freight_id`) |
| `finance.withdrawals` | withdrawals; unique `movement_id`; indexes on `(company_id, withdrawn_on DESC, id DESC)` and `(company_id, producer_id)` |
| `finance.withdrawal_charges` | the fee of each withdrawal that has one, 1:1 (primary key `withdrawal_id`) |
| `finance.input_purchases` | input purchases; indexes on `(company_id, purchased_on DESC, id DESC)` and `(company_id, supplier_id)` |
| `finance.input_purchase_items` | the items of each input purchase |
| `finance.service_contracts` | service contracts; `version`; `CHECK`s tying `payment_term_days` and `payment_due_on` to `payment_modality` (no `on_fixation`); indexes on `(company_id, created_at DESC, id DESC)` and `(company_id, partner_id)` |
| `finance.service_lines` | the lines of each service contract; primary key `(service_contract_id, service_type)`; `CHECK` tying `base_moisture` to `per_sack_per_moisture_point` and that model to `drying` |
| `finance.service_ticket_links` | links; unique `ticket_id`; index on `service_contract_id` |
| `finance.service_statements` | statements; index on `(company_id, issued_on DESC, id DESC)` and `service_contract_id` |
| `finance.service_statement_items` | the items of each statement; index on `ticket_id`. That a ticket is on at most one `confirmed` statement is checked by the usecase under `FOR UPDATE` on the contract's row, which every statement register and reverse takes first |
| `finance.categories` | categories; unique `(company_id, name)` among those not removed, and `(company_id, system_key)` where `system_key` is set |
| `finance.inbox` | events already processed (see Events in `backend/CLAUDE.md`) |

- `finance.withdrawals.waived_by_service_contract_id` is a new nullable column (S7); existing rows stay `NULL`. The service tables are new; no existing table, row, or `CHECK` is narrowed; `titles.origin` only gains `service_statement`.
- `finance.sales` also keeps `source` (`exit` or `transfer`, the movement that created it) and `occurred_at` (the movement's moment, whose lousa prices a sale to a producer), with an index on `(company_id, product_id, occurred_at)` among the `pending` sales from a `transfer`. Both are read-only in the API (`source`, `occurred_at`): a `pending` sale with `source = transfer` waits for a lousa in effect at `occurred_at`.
- `contracts`, `fixations`, and `contract_links` are created by the migration of contracts (backlog #10), not before; until then `purchases.contract_id`, `sales.contract_id`, and `sale_items.fixation_id` are always `NULL` and have no foreign key.
- How the contracts that existed before #29 are told apart (#29 F11; only adds data, no existing row changes): the migration adds `finance.contracts.purchase_fixation_rule TEXT NOT NULL DEFAULT 'per_purchase'` with a `CHECK` on its two values, so every existing row reads `per_purchase`, then sets the column's default to `partial_fixations`; `register` always writes it (`partial_fixations`). `fixation_deadline DATE` is nullable (the existing rows, and every contract that isn't `PartialFixations`, have none); the entity requires it on a `PartialFixations` contract (#29 G3), and no `CHECK` ties the two columns, since adding one over existing rows needs the user's approval (see Changing what is already in production in `backend/CLAUDE.md`). `finance.fixations.board_price_id`, `board_price`, and `finance.purchase_items.fixation_id` are nullable new columns. No migration rewrites a contract, a purchase, a fixation, or a title.
- Everything one usecase or one movement causes is written by one `OperationWriter::commit`, in one transaction; it refuses entity writes without an `ActionPerformed`.
- Creating the company's categories or settings on the first read records `finance.category.seed` or `finance.settings.seed`, only when rows were inserted.
- `ApplyMovementUseCase` reads `reversed_kind` and `reversed_transfer_purpose` from a reversal's `MovementRegistered`: the reversal of an `Exit` or of a `Sale` or `Purchase` transfer whose operation isn't applied yet returns an error, to be retried; any other reversal changes nothing.
- Account `remove` and `purge` take `FOR UPDATE` on the account before checking it; every write of a transaction takes `FOR SHARE` on its account(s), by id. A title `purge` takes `FOR SHARE` on the accounts of its settlements' transactions, by id, before the title's `FOR UPDATE`.
- `OperationWriter::commit` locks in this order: the inbox entry (its unique key); the company's `finance.settings` row `FOR UPDATE`, when the change carries the settings it read; the board prices a purchase, a sale, or a fixation uses, `FOR SHARE` by id; the entities (purchases, sales, withdrawals, input purchases with `FOR SHARE` on their category, freights), each `UPDATE` guarded by its version; the accounts of the settlements' transactions, `FOR SHARE` by id, with the category of each manual transaction; the titles, updated and removed ones first in id order and then the new ones, each after `FOR SHARE` on its category.
- `finance.purchases`, `finance.sales`, `finance.withdrawals`, and `finance.freights` have a `version`, written with `WHERE version = $v` (and, for a purchase, a sale, or a withdrawal, its expected status) by every update.
- Pricing is serialized per company on its `finance.settings` row. A change priced from the settings (settings update, board price register, a purchase registered or updated with a price from the lousa (decided 2026-11-22, board question 31), a purchase contract's fixation, a withdrawal or a sale to a producer from a movement) carries the settings it read; `commit` takes `FOR UPDATE` on that row before any other lock but the inbox entry, and answers `RepositoryError::Conflict` when the row changed. Inside the same transaction it then re-checks what the change assumed, with a conflict when it no longer holds: a settings update that sets the fee leaves no `Pending` withdrawal; a new board price leaves no sale waiting for a lousa at or after its moment; a new sale to a producer used the lousa in effect at its moment (none when it waits). A movement's conflict fails its event, which is delivered again. A board price register that meets a sale to a producer of the same product arriving at the same moment answers 409 `conflict`, and the user repeats it (accepted 2026-11-22, board question 32).
- Freight `value` is rounded to the cent with `rust_decimal`'s `MidpointAwayFromZero`, then converted with `i64::try_from`. Decimals are checked against their column (at most 3 places, within `NUMERIC(12,3)`) before the database, as `DomainError::Invalid`.

## Pending (do not implement until defined)

1. **A reverted delivery of a purchase contract a fixar, follow-ups of #29 G1** (G1 decided 2026-11-22, block L: the purchase becomes `Reverted` and the user redoes the fixation; see Applying a movement in `docs/stock-and-pricing.md`; questions G5–G7 in `docs/product/features/purchase-to-be-fixed.md`, at the repository root):
   - G5: whether a `Reverted` purchase still counts in the contract's `delivered` (today: the purchases not canceled), and so in `to_fix`, in the limit of a new fixation (F4), and in the close rule (F7).
   - G6: what fixation remove does to the items it priced on a `Reverted` purchase (the rule today sends their purchases back to `Pending`).
   - G7: a reverted delivery whose fixation's payable already has a settlement, which fixation remove refuses (`title_has_settlements`): what the user does then.
   G1 itself is built (`ApplyMovementUseCase` makes such a purchase `Reverted` and changes nothing else); what G5–G7 ask is not, until decided.
2. **When the drying and cleaning fee is charged, follow-up of #32 N8** (`docs/product/features/negative-grain-balance.md`, at the repository root): N8 decided the fee stays on the whole withdrawn quantity, as built, including the part above the producer's balance. Still open: whether the business charges it when the grain enters (a fee on delivery) or when it leaves (today). Nothing changes until decided. **Rules review 2026-11-23 (PENDENTE — decisão do Luan; B1.2, backlog #34):** proposes charging it on receipt, tiered by moisture band, in kg (a transfer to the company's own stock with a purpose of its own) or in R$ (a receivable per ticket), so a producer who sells to the company pays it too and grain he bought to withdraw doesn't. That answers this item and also changes N8's base (withdrawn quantity → received quantity), so it is a reopening proposal of N8. It needs the moisture measured on the ticket (`weighing` discounts, which `finance` doesn't read today) and a transition rule (proposed: per harvest, since balances aren't split by ticket). Decided 2026-11-24 (#56 S8): a service contract (see Service contracts) is the per-client way to charge cleaning and drying on receipt; this item stays open for the default fee of every other depositor.

Items 3 to 8 come from the same review. Options, recommendation, and impact for each are in `docs/product/decisoes-para-o-luan.md` (at the repository root), under the item's code. Until each one is decided, the rules above stand.

3. **The lousa of a past-dated operation (PENDENTE — decisão do Luan; B2.4, backlog #36):** an operation dated today already takes the lousa in effect now; one with a past date takes the entry in effect at the end of that date unless the user names another (see BoardPrice). Proposed: a purchase (and a purchase contract's fixation) carries the time of the deal, default now, and takes the lousa in effect then, keeping the choice of another entry of the same date. `purchased_on` is a date today; a time would be a new nullable column (only added). Purchases already registered keep their `board_price_id`.
4. **Negative premium (PENDENTE — decisão do Luan; B2.5, backlog #37):** `premium` is ≥ 0 on a spot purchase (entity and the `purchase_spot_prices_premium_check` constraint) and on a `ToBeFixed` purchase contract (see Contract). Proposed: below the lousa allowed on spot purchases and purchase contracts a fixar, only with a new permission, the final price still above 0. Widening the constraint changes no row.
5. **A typed fixation price, reopening proposal (PENDENTE — decisão do Luan; B2.6, backlog #38):** decided 2026-11-22, #29 F2 ("fixation price = the lousa of the moment + the contract's premium, not typed"; rejected: "negotiated typed price; editable default") and G4 (past the deadline, the day's lousa + the premium). The review proposes a typed price as an exception, with a specific permission and a required reason, the lousa plus premium still the default. The decided rule (Fixation) stands until the user reopens it. Nothing is built (#10, #29).
6. **One lousa per product (PENDENTE — decisão do Luan; B2.7, backlog #39):** already recorded as "not now" for #10 (BoardPrice; `docs/product/features/contract-payment-modalities.md`, Decisions). The review asks to confirm it before #10 is built, or to add an optional harvest on an entry now.
7. **Average cost of the company's own grain (PENDENTE — decisão do Luan; B2.8, backlog #40):** grain has no cost anywhere (`inventory` values only products outside `Grain`), so there is no cost of grain sold, real margin, or stock value. Proposed: a derived figure here, per product and harvest, from priced purchases, with grain still a fixar estimated at the day's lousa and marked partial, as part of the position per harvest (backlog #21); nothing stored, `inventory` unchanged.
8. **"Margem bruta" on screen (PENDENTE — decisão do Luan; B4.18, backlog #50):** the margin is gross (see ContractLink). Proposed: screens label it "Margem bruta", with help saying what it leaves out; a net margin is future work under #21 (#26 Q13, provisional). The text comes from `ux-ui-designer`.
9. **Payment of a service statement in grain (#56 S5, not answered; asked again):** whether any client pays the cleaning or drying fee in sacks withheld from his balance. v1 bills in money only; nothing about payment in grain is built or assumed. If decided, it would be a second settlement mode of a statement and an `inventory` transfer with a purpose of its own (see `crates/inventory/CLAUDE.md` Pending 1).
10. **Contract number, signed flag, and signed copy (#56 S9 follow-up):** the user decided they come in v1 for service contracts "with the same sequence and fields as purchase and sale contracts", but purchase and sale contracts have none of them in this repository. Open: whether they are added to every contract or only to service contracts, how existing contracts are numbered, and where the signed copy is stored (attachments are `fiscal`'s today). Nothing is built until answered.
