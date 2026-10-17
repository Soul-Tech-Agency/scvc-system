# Integration: concurrency, ports, queries, events, and audit

## Concurrency

- Every write goes through the `UnitOfWork`: the usecase hands it a `Changes` (the entities to insert, change, or delete, its `ActionPerformed`s, its events, and the inbox entry of an event), and `PgUnitOfWork` writes them in one transaction with the outbox; with an inbox entry already recorded, it writes nothing. The usecases receive the module's repositories (`Repositories`) and ports (`Ports`) as two bundles.
- Accounts, titles, contracts, purchases, sales, withdrawals, input purchases, and freights have a `version`: a change writes only if the version is the one read (`UPDATE ... SET version = version + 1 WHERE ... AND version = $v`), otherwise `RepositoryError::Conflict` and nothing is written. A write that depends on a contract without changing it (an allocation, a fixation, a link, releasing a sale's fixation items) bumps the contract's version the same way, so two of them on one contract never interleave.
- A new transaction locks its account (`FOR SHARE`) and refuses a removed one; removing an account locks it (`FOR UPDATE`) and refuses it when its balance isn't zero; changing its kind or opening refuses it when it has transactions. Removing a category locks it and refuses it while a title or transaction not removed uses it; a new title, a title update that changes its category, a manual transaction, or an input purchase locks its category and refuses a removed one.
- Undoing or repricing a sale priced by fixations changes the fixations' receivables in the order of the receivables' ids, so two of them never lock the same receivables in opposite orders.
- A commission is created, valued, or undone in the transaction of its delivery's allocation, pricing, or undoing, which already bumps the contract's version, so two deliveries of one contract never change its brokerage's payable at the same time. A brokerage change goes through contract `update`, with the contract's version.
- A purchase that grows or shrinks a month's withheld-tax payable locks its `MonthlyWithholding` rows (`FOR UPDATE`, in the order of their ids) before changing the payable, so two purchases of the same month and tax wait for each other instead of failing; creating a month uses its unique `(company_id, tax_id, month)` with `INSERT ... ON CONFLICT`, then reads it.
- A contract `register` without `number` takes a transaction-level advisory lock per company, kind, and year, then reads the highest sequence and checks again, inside the transaction, that the suggestion is free before saving it; it tries up to 5 times, then answers the generic 409 `conflict` (see Contract number in `docs/contracts.md`). Two requests that type the same number at the same moment meet at the unique index, and the second gets the generic 409 `conflict`.
- Deleting a lousa entry used by a purchase or sale, or a fixation used by a sale not canceled, fails on the foreign key or the guard and answers 409 `conflict`.

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/docs/events-and-queries.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `PartnerDirectory` | `exists(company_id, partner_id)`, `names(company_id, ids)`; `primary_payment_accounts(company_id, ids)`: each partner's primary payment account, for a payable's screen | `party::find_partners`; `party::find_primary_payment_accounts` |
| `ProductCatalog` | `find(company_id, ids)`: the `id`, `name`, `category`, `subcategory` (a `Grain` product's crop, to check harvests), and `unit` of the products that exist | `inventory::find_products` |
| `TicketDirectory` | `find(company_id, ids)`: the `scale_code`, `direction` (finance's own `TicketDirection`: `Inbound` or `Outbound`), `net_weight_kg`, `carrier_id` (the partner linked to the `Carrier` participant, if any), and `second_weighing_at` of the tickets that exist | `weighing::find_tickets` |
| `HarvestCatalog` | `find(company_id, ids)`: the `name` and `crop` of the harvests that exist and aren't removed | `inventory::find_harvests` |
| `StockDirectory` | `quantity(company_id, product_id, owner_id, harvest_id)`: the balance's quantity, 0 if there is none | `inventory::find_balances` |

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `find_sales(company_id, ids)` | `Vec<SaleSummary>`: `id`, `buyer_id`, `product_id`, `quantity`, `sold_on`, `ticket_id`, `status` (the `CommercialStatus` as stored: `pending`, `priced`, `canceled`, or `reverted`), `fully_priced` (every item has a price; a `canceled` or `reverted` sale may be fully priced, and a `pending` one without a buyer too, so only `status` `priced` is a sale ready to invoice), the priced items (`quantity`, `price_per_sack`, `value`), `value`, the installments of its receivable (for a sale priced by fixations, one per item: its fixation's due date and the item's value), and, when a freight exists for its ticket, the freight's `terms` and `carrier_id` | `fiscal`, through its `FinanceDirectory` port |
| `find_operation_ids(company_id, kind, ids)` | the ids, among `ids`, of the purchases, sales, input purchases, or freights (`kind`) that exist | `fiscal`, through its `FinanceDirectory` port |
| `export_company(company_id)` | the company's files for its data export, in `financeiro/`: `contas.csv`, `lancamentos.csv`, `categorias.csv`, `titulos.csv`, `parcelas.csv`, `baixas.csv`, `contratos.csv`, `fixacoes.csv`, `ligacoes_entre_contratos.csv`, `compras.csv`, `itens_das_compras.csv`, `vendas.csv`, `itens_das_vendas.csv`, `retiradas.csv`, `compras_de_insumos.csv`, `itens_das_compras_de_insumos.csv`, `lousas.csv`, `fretes.csv`, `configuracoes.csv`, `impostos_retidos.csv` (the taxes' registry), `retencoes_dos_produtores.csv` (the producers' settings), `retencoes_das_compras.csv` (each purchase's withholdings, the rate as a percentage, the status as `Retida`, `Cancelada`, or `Revertida`), `retencoes_mensais.csv` (the months, with the tax, payee, and due date; in `titulos.csv`, their payables' origin reads `Imposto retido no mês`), `corretagens.csv`, `comissoes.csv`, `padroes_de_classificacao.csv` (the items of each product's standard), and `classificacao_dos_contratos.csv` (each sale contract's items), in the format of `crates/data_export/docs/contents-and-format.md`; it reads a removed company. Only stored data, no computed figures (balances, title status, contract figures); grain quantities in kg; the lousa's `effective_at` and a sale's `occurred_at` with their seconds; an input purchase item's quantity in the product's smallest unit, whose unit is in `estoque/produtos.csv` (joined by the product's id); `configuracoes.csv` always has one row, the defaults when the company never saved its settings, as `get` answers | `data_export`, through its `CompanyDataSource` port |

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `PurchaseRegistered` | after purchase `register` | `purchase_id`, `company_id`, `producer_id`, `product_id`, `harvest_id`, `quantity`, `occurred_at` (the start of `purchased_on` in Brasília time) | `inventory` (moves the grain) |
| `InputPurchaseRegistered` | after input purchase `register` | `input_purchase_id`, `company_id`, `occurred_at` (the start of `purchased_on` in Brasília time), and `items` (`product_id`, `quantity`, `cost`) | `inventory` (registers the entries) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `MovementRegistered` | `inventory` | creates purchases, sales, and withdrawals (see `docs/stock-and-pricing.md`); the reversal of an input purchase's entries cancels it (see `docs/input-purchases.md`) |
| `PurchaseRejected` | `inventory` | cancels the purchase and keeps the code as its `rejection_code` (see Registering a purchase in `docs/stock-and-pricing.md`); every code is handled the same way: `invalid` (a quantity not positive), `product_not_found`, `owner_not_found`, `harvest_not_found`, and `insufficient_stock`. The data export writes the cause in words: `invalid` as "A quantidade da compra é inválida.", the others as the purchase screen does, and an unknown code as "O estoque recusou a compra. Código: {código}" |
| `CompanyPurged` | `party` | purges all of the company's financial data (already in its data export) |

`PartnerPurged` is not consumed: titles, contracts, brokerages, commissions, purchases, sales, withdrawals, withholding taxes, and producers' withholding settings keep the partner id as history.

| Table | Description |
|---|---|
| `finance.inbox` | events already processed (see Events in `backend/docs/events-and-queries.md`) |

## Audit

What the change records mark (see Audit in `backend/docs/gateways-and-audit.md`):

- **Personal fields:** every text the user types, wherever a record carries it: an account's `name` and bank details (`bank_code`, `branch`, `number`), a category's `name`, a transaction's and a title's `description`, a contract's `notes`, a withholding tax's `name` (and its copy in a purchase's `withholdings`), and a quality item's `name` and `text` (in a standard and in a contract's `quality_items`), with the path of each place it appears (`/out/description` and `/in/description` in a transfer, `/notes` and `/contract/notes` in a contract `remove`). An input purchase's `invoice_number` is a fiscal document's number, not personal data: it stays unmarked, so a supplier purge keeps it for accounting traceability; so is a contract's `number`. The record of the default categories holds only the system's names and marks nothing. No record copies a partner's name, document, or contact; one that ever does marks it too.
- **Subjects:** every partner the record is about: the title's partner (also in its settlements' records), the contract's counterparty (both contracts' in a link's record, the sale contract's in a fixation's), the purchase's producer, the sale's buyer, the withdrawal's producer, the input purchase's supplier, the freight's carrier, a contract's broker (in the contract's records and in those of the operations that create, value, or undo his commissions), a withholding tax's payee (also in the records of the purchases that create or change a month's payable to him), and the producer of a producer's withholding setting; when an update changes a sale's buyer, a freight's carrier, or a contract's broker, both the old and the new one. Accounts, categories, transactions, lousa entries, quality standards, and settings are about no partner.
