# Module: finance

The company's money: bank, cash and card accounts, payables and receivables with their payments and categories, grain purchase and sale contracts with their price fixations and the links between them, the lousa's price history, the purchases, sales, and withdrawals that follow the stock, the purchases of supplies, and freight.

**Not this module's responsibility:**
- Stock quantities and balances: `inventory` module (`finance` follows its movements)
- Partners (producers, buyers): `party` module
- Notas fiscais, issued or received: `fiscal` module

## Topics

This file holds the rules every task in `finance` needs. The rest lives in `docs/`, one subject per file, each with its entities, value objects, usecases, routes, errors, and tables: read only the ones the task touches.

| File | What it covers | Read it when |
|---|---|---|
| `docs/glossary.md` | the business terms in pt-BR and their names in code | naming something, or a user's term is unclear |
| `docs/accounts-and-transactions.md` | `Account`, `Transaction`, transfers between accounts, balances | working on accounts, manual transactions, or transfers |
| `docs/titles-and-settlements.md` | `Title`, `Installment`, `Settlement` (baixa and estorno), the titles' routes and filters | working on payables and receivables, or their payments |
| `docs/contracts.md` | `Contract`, `Fixation`, `ContractLink`, coverage and margin, `product_not_grain` and harvest errors | working on contracts, fixations of a sale contract, or links |
| `docs/brokerage.md` | `Brokerage` and `Commission`: a contract's broker, his commissions and payable, changing them, the margin after the commission | working on brokers, commissions, or the margin |
| `docs/quality-standards.md` | `QualityStandard` and `QualityItem`: the company's classification standard per product and a sale contract's copy | working on quality standards or a sale contract's standard |
| `docs/withholdings.md` | `WithholdingTax`, `ProducerWithholding`, `PurchaseWithholding`, `MonthlyWithholding`: taxes withheld from purchases (Funrural), the net payable, the month's payable to the government | working on withheld taxes, or a purchase's value or payable |
| `docs/purchases-sales-withdrawals.md` | the stock and the money (summary), `Purchase`, `Sale`, `Withdrawal`; also the list orders and request bodies of most routes | working on purchases, sales, or withdrawals, or on a list order or request body |
| `docs/stock-and-pricing.md` | registering a purchase, applying a movement, pricing, items, the titles' due dates, examples | working on purchases, sales, contracts, or fixations |
| `docs/input-purchases.md` | `InputPurchase`: supplies bought with their payable, and how one is undone | working on purchases of supplies |
| `docs/employee-payments.md` | `EmployeePayment`: what is paid to each employee, by type and month of reference, with its payable, and its cancel | working on payments to employees |
| `docs/partner-contracts.md` | `PartnerContract` (contrato de sócio, ADR 0019): a sócio's sale of his own grain in his name, its own numbering, the withdrawals linked to it, permissions, audit, export, purge | working on partner contracts, or on anything that must never count them |
| `docs/service-contracts.md` | `ServiceContract`, `ServiceLine`, `ServiceTicketLink`, `ServiceStatement` (#84): cleaning and drying a client's grain, its tickets, statements (medições) and receivables, the withdrawal fee waiver, number and signed copy, `GrainMerchant`-only router | working on service contracts, or on anything that must never count them |
| `docs/contract-attachments.md` | `ContractAttachment`: the signed copy (PDF or photo) attached to a contract, its file name, sending, viewing, removal, the `signed` mark and filter (the home screen's count), export, purge, audit | working on a contract's signed copy, its files, or the `signed` mark |
| `docs/documents.md` | `Document`, its versions, links and typed fields on payables, receivables and settlements: the indicators and filters (sem comprovante, sem nota fiscal, divergência), payroll restriction, retention and purge job, export, audit (ADR 0016) | working on documents attached to titles or settlements, the titles' document filters, or `categories.is_payroll` |
| `docs/purchase-request-expenses.md` | the expense of a `procurement` purchase request: an input purchase or a manual payable naming it, the checks, `PurchaseRequestExpenseChanged`, its errors and columns | working on input purchases or manual payables, or on what `procurement` learns of them |
| `docs/titles-from-fiscal-notes.md` | a manual payable or receivable made from a `fiscal` note's duplicatas: the preview, the create, its lock and refusals, `fiscal_invoice_id` (ADR 0018) | working on titles from notes, `fiscal_invoice_id`, or what fiscal reads of titles |
| `docs/planting-expenses.md` | the expenses of a talhão: a manual payable or outgoing lançamento naming a `farming` plantio, the check, the routes, the query `farming` reads | working on manual payables or lançamentos, or on what `farming` reads of them |
| `docs/board-price-and-settings.md` | `BoardPrice` (the lousa's history, the lousa in effect) and `Settings` (withdrawal markup, drying and cleaning fee, sócios, payment terms) | working on the lousa or the company's finance settings |
| `docs/harvest-position.md` | the harvest position (bought, sold, average prices, gain, uncovered, balances per owner), the sobra técnica, and `HarvestClosing` ("Fechar safra") | working on a harvest's figures or its closing |
| `docs/company-kinds.md` | which features are a grain merchant's and which a farm's too, restricted on the screens for now | working on any screen-facing feature, or on what a farm sees |
| `docs/receiving-capacity.md` | the receiving capacity: cash, a receber, a pagar a produtores, third parties' grain at the lousa, the terms and the folga | working on the receiving-capacity panel |
| `docs/categories-and-report.md` | `Category`, the system categories, the report by category | working on categories or the report |
| `docs/expense-report.md` | the expense report for the sócios (ADR 0020): paid and due, comparisons, personnel, outside lines, suppliers; `installments.company_id` and its backfill | working on the expense report, or on `finance.installments` writes |
| `docs/freights.md` | `Freight`: who pays, how it is valued, its payable | working on freights |
| `docs/sharing-links.md` | `SharingLink` and `AccountOffer` (ADR 0025 S1-A): linking two companies of the same owner, the accounts each offers to the other, `shared_account:use`, who sees what, locks, purge | working on links, offers, offered accounts, or anything that crosses two companies |
| `docs/intercompany-payments.md` | `IntercompanyPayment` (ADR 0025 S1-B): paying a payable with an account another company offered, the inter-company receivable and payable, the reversal from either side, labels, report exclusions, locks, purge | working on these payments, the settlement kind `intercompany`, the transaction origin `intercompany`, the inter-company titles or categories |
| `docs/integration.md` | concurrency (`UnitOfWork`, versions, locks), ports, public queries, events, the inbox, audit | writing any usecase that changes data, or touching a port, query, or event |

## Money, prices, and quantities

- Money is an integer number of cents (`i64`, `BIGINT`), never floating point. The API receives and returns cents. Every money input (amounts, prices per saca, fees, markups) is capped at R$ 100 bilhões (see Money in `backend/docs/http.md`).
- Grain prices are per saca of 60 kg, in cents (`price_per_sack`). Quantities are in grams, as in `inventory`.
- The value of a quantity is `quantity_grams × price_per_sack / 60_000`, computed in `i128` and rounded half up to the cent.
- Purchases, sales, and contracts exist only for products of the `Grain` category: for movements, by the `category` that comes in `MovementRegistered`; for contracts and board prices, checked with `ProductCatalog`. Input purchases are only for products outside it.

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
account:create  account:read  account:update  account:delete
transaction:create  transaction:read  transaction:update  transaction:delete
title:create  title:read  title:update  title:delete
settlement:create  settlement:read  settlement:update  settlement:delete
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
withholding_tax:create  withholding_tax:read  withholding_tax:update  withholding_tax:delete
commission:read
quality_standard:read  quality_standard:update
employee_payment:create  employee_payment:read  employee_payment:delete
receiving_capacity:read
harvest_closing:create
partner_contract:read  partner_contract:create  partner_contract:update
shared_account:use
service_contract:create  service_contract:read  service_contract:update  service_contract:delete
service_statement:create  service_statement:read  service_statement:delete
```

`service_*` and `contract:*` grant nothing on each other's contracts; `service_statement:delete` is a statement's reverse (see `docs/service-contracts.md`).

`employee_payment:delete` is the cancel of a payment to an employee. `shared_account:use` ("Usar conta de outra companhia") lists the accounts other companies offer (`docs/sharing-links.md`) and, with `settlement:create` or `settlement:delete`, pays with them or reverses such a payment (`docs/intercompany-payments.md`); only an owner grants it (`OWNER_GRANTED_PERMISSIONS`). `partner_contract:*` grants nothing on company contracts, and `contract:*` nothing on partner contracts; a partner contract's remove follows `partner_contract:update` (see `docs/partner-contracts.md`).

## Routes

The standard routes (`/accounts`, `/transactions`, `/categories`, `/titles`, `/settlements`, `/board-prices`, `/contracts`, `/fixations`, `/contract-links`, `/purchases`, `/sales`, `/withdrawals`, `/input-purchases`, `/freights`, `/withholding-taxes`, `/employee-payments`), plus `POST /employee-payments/{id}/cancel`, `GET /employee-payments/summary`, `GET` and `PATCH /producer-withholdings/{producer_id}`, `GET /purchase-withholdings`, `GET /commissions` and `/commissions/{id}`, `GET /quality-standards`, `GET` and `PATCH /quality-standards/{product_id}`, `POST /accounts/{id}/transfer`, `GET /contracts/next-number?kind=`, `POST /contracts/{id}/close`, `POST /sales/{id}/cancel`, `POST /withdrawals/{id}/cancel`, `GET` and `PATCH /finance/settings`, `GET /finance/reports/categories?from=&to=` (both dates required), `GET /finance/reports/expenses?from=&to=` (both dates required; `docs/expense-report.md`), `GET /finance/reports/harvest-position?harvest_id=`, `GET /finance/reports/receiving-capacity`, and `POST`, `GET /harvest-closings` (list), `GET /harvest-closings/preview?harvest_id=`, `GET /harvest-closings/{id}`, and `POST /harvest-closings/{id}/reopen`, and the partner contracts' routes (`docs/partner-contracts.md`), and the sharing links' routes (`GET`, `POST /sharing-links`, `DELETE /sharing-links/{id}`, `POST /sharing-links/{id}/offers`, `DELETE /sharing-links/{id}/offers/{account_id}`, `GET /offered-accounts`; `docs/sharing-links.md`), and the inter-company payments' (`POST`, `GET /intercompany-payments`, `GET`, `DELETE /intercompany-payments/{id}`; `docs/intercompany-payments.md`). Sales and withdrawals have no register route (they follow the stock), purchases, sales, and withdrawals no remove or purge, input purchases only register, get, and list, employee payments only register, get, list, and cancel, and board prices no update.

- Responses embed what the screens show as flat fields: `partner_name`, `producer_name`, `buyer_name`, `supplier_name`, `carrier_name`, `employee_name` (`PartnerDirectory.names`), a sale contract's `buyers[].name` and `buyers[].document` (`PartnerDirectory.summaries`; the document only with `partner:read`, `null` otherwise), `product_name` (and an input purchase item's `product_category`, `product_subcategory`, `product_unit`), `harvest_name`, `account_name`, `category_name`, `ticket_scale_code` (`TicketDirectory`), `purchase_request_number` (`PurchaseRequestDirectory`), and `planting_name` (`PlantingDirectory`). A product, harvest, or partner the other module no longer finds has its name `null`. A response to a remove, purge, or cancel carries the names as `null`.
- `PATCH` bodies carry only the fields that change; an unknown field answers 400 `bad_request`; `null` clears the optional fields that may be cleared (an account's `bank`; a contract's `notes`, `payment_term_days`, `payment_due_on`, `price_per_sack`, `premium`, and `brokerage`, and its brokerage's `due_on`; a freight's `payment` and `informed_value`; the settings' payment terms). An update that changes nothing writes nothing.
- Names, descriptions, notes, bank details, and invoice numbers are trimmed, and are `invalid` when they hold a control character or exceed 200 characters.

Each topic file adds the fields, filters, and orders of its own routes.

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/docs/http.md`):

Each topic file lists its own codes under Errors.

A partner, product, harvest, ticket, account, category, contract, lousa entry, or purchase request that doesn't exist where the request says answers 404 `not_found`. Two requests at the same time can still get the kernel's generic 409 `conflict` (see Concurrency in `docs/integration.md`).

## Tables

All tables live in the `finance` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

Each topic file lists its own tables; `finance.inbox` is in `docs/integration.md`.

## Pending (do not implement until defined)


1. Whether manual records should be able to reference a partner, so a partner purge anonymizes their text. Today manual transactions, accounts, and categories have no subject, so a partner purge never anonymizes the text marked in their audit records.
2. **A service contract's number sequence (#84 Q-1, S9.1 follow-up).** The user decided the service contract uses the existing contract number, `signed`, and signed copy, "the same sequence" as purchase and sale contracts, via `finance_contract_next_number`. Here the sequence is per kind and year (`GET /contracts/next-number?kind=purchase|sale`, gated by `contract:create`), so "the same sequence" is ambiguous: a sequence of its own per company and year (as each kind and as partner contracts), or shared with sale or purchase contracts. Nothing about the number's sequence is built until answered (`register` requires a typed number; no suggestion, no `next-number` route); the rest of the number's rules are in `docs/service-contracts.md`.
3. **A ticket with more than one moisture discount (#84 Q-2, S11).** The user decided one discount code per scale is marked "Umidade" (S11); here `weighing` already lets several codes of a scale be marked (#38, `crates/weighing/docs/linking.md`). Open: which `measured_value` a statement takes when a ticket carries two marked discounts (refuse the ticket as without a single moisture, or another rule), or whether marking becomes one per scale (a narrowing, if production has several marked). Until answered, the rule for such a ticket is not built (the preview flags it and confirm refuses it, provisionally with its own code `ticket_moisture_ambiguous`, see `docs/service-contracts.md`), and the moisture mark stays as it is.
4. **Billing again on a closed service contract (#84 Q-5).** A statement of a closed contract can be reversed, but no new statement can be confirmed on it (`service_contract_closed`), so its tickets stay unbilled. Options: (a) allow a statement on a closed contract, only for tickets already linked; (b) a "Reabrir contrato" action, as partner contracts have (recommended by the PO and the Architect). Until answered, reverse is allowed on a closed contract and confirm is refused, as `docs/service-contracts.md` says; neither (a) nor (b) is built.
5. **The withdrawal fee waiver's own end date (#84 Q-6, S7).** Today the waiver applies only to withdrawals dated in the contract's period and while the contract is open, but the clean grain often leaves after the service ends or after the contract is closed. Options: (a) as it is; (b) the waiver gets its own end date ("Isenta até", starting equal to `delivery_until`), independent of the contract being open (recommended). Until answered, it is built as (a).
6. **A moisture above 100% (#84 Q-7).** `weighing`'s `measured_value` has no upper bound, so a typing or reading error can send a moisture above 100. Recommended: the ticket isn't billable on a drying line, flagged for the user to fix at the scale, as Pending 3. Until answered, it is provisionally refused as `ticket_moisture_ambiguous`.