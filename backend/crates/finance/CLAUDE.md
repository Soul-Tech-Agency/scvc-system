# Module: finance

The company's money: bank, cash and card accounts, payables and receivables with their payments and categories, grain contracts with their fixations and links, the lousa's price history, the purchases, sales, and withdrawals that follow the stock, supply purchases, and freight.

**Not this module's responsibility:**
- Stock quantities and balances: `inventory` module (`finance` follows its movements)
- Partners (producers, buyers): `party` module
- Notas fiscais, issued or received: `fiscal` module

## Topics

This file holds the rules every task in `finance` needs. Each file in `docs/` holds one subject's entities, value objects, usecases, routes, errors, and tables: read only the ones the task touches.

| File | What it covers | Read it when |
|---|---|---|
| `docs/glossary.md` | pt-BR business terms and their code names | naming, or a user's term is unclear |
| `docs/routes-and-permissions.md` | routes, response names, bodies, trimming, common errors, permission notes | a route, response, body, error, or permission |
| `docs/cards.md` | `Card`, a payment's card (ADR 0053) | cards, `card_id` |
| `docs/card-bills.md` | Credit cards, bills, `/payables`, paying a bill (ADR 0053) | credit cards, card bills |
| `docs/paid-by-other.md` | labels of others' cards, bills to pay back (ADR 0053 C4) | `card_labels`, `reimbursement`, who is owed |
| `docs/accounts-and-transactions.md` | `Account`, `Transaction`, transfers, balances | accounts, manual transactions, transfers |
| `docs/titles-and-settlements.md` | `Title`, `Installment`, `Settlement` (baixa, estorno) | payables, receivables, their payments |
| `docs/contracts.md` | `Contract`, `Fixation`, `ContractLink`, coverage, margin | contracts, fixations, links |
| `docs/brokerage.md` | `Brokerage`, `Commission` | brokers, commissions, the margin |
| `docs/quality-standards.md` | `QualityStandard`, `QualityItem` | quality standards |
| `docs/withholdings.md` | withheld taxes (Funrural), the net payable, the month's payable | withheld taxes, a purchase's value or payable |
| `docs/purchases-sales-withdrawals.md` | `Purchase`, `Sale`, `Withdrawal`; most list orders and bodies | purchases, sales, withdrawals, a list order or body |
| `docs/stock-and-pricing.md` | registering a purchase, pricing, due dates | purchases, sales, contracts, fixations |
| `docs/input-purchases.md` | `InputPurchase` | purchases of supplies |
| `docs/employee-payments.md` | `EmployeePayment` | payments to employees |
| `docs/partner-contracts.md` | `PartnerContract` (ADR 0019) | partner contracts, or anything that must never count them |
| `docs/service-contracts.md` | `ServiceContract` and its tickets and statements (#84) | service contracts, or anything that must never count them |
| `docs/contract-attachments.md` | `ContractAttachment`, the `signed` mark | a contract's signed copy |
| `docs/staged-uploads.md` | files sent in parts (ADR 0029) on the five upload routes | `upload_id`, the prechecks, claim, settle and release |
| `docs/documents.md` | `Document` on titles and settlements (ADR 0016) | documents, the titles' document filters, `categories.is_payroll` |
| `docs/purchase-request-expenses.md` | expenses naming a `procurement` request | input purchases, manual payables, what `procurement` learns |
| `docs/titles-from-fiscal-notes.md` | titles from a `fiscal` note's duplicatas (ADR 0018) | titles from notes, `fiscal_invoice_id` |
| `docs/planting-expenses.md` | expenses naming a `farming` plantio | manual payables or lançamentos, what `farming` reads |
| `docs/board-price-and-settings.md` | `BoardPrice` (the lousa), `Settings` | the lousa or the finance settings |
| `docs/harvest-position.md` | the harvest position, `HarvestClosing` | a harvest's figures or its closing |
| `docs/company-kinds.md` | what a farm sees | any screen-facing feature |
| `docs/cash-forecast.md` | the cash forecast (FIN-S4) | "Previsão do caixa", or a status that undoes an operation |
| `docs/receiving-capacity.md` | the receiving capacity | the receiving-capacity panel |
| `docs/categories-and-report.md` | `Category`, the report by category | categories or the report |
| `docs/expense-report.md` | the sócios' expense report (ADR 0020) | that report, or `finance.installments` writes |
| `docs/freights.md` | `Freight` | freights |
| `docs/sharing-links.md` | `SharingLink`, `AccountOffer` (ADR 0025 S1-A) | links, offers, anything across two companies |
| `docs/intercompany-payments.md` | `IntercompanyPayment` (ADR 0025 S1-B) | these payments, kind or origin `intercompany` |
| `docs/shareholder-position.md` | the sócio's position (#128, ADR 0042 D8) | the sócio's position, or anything that must never count it |
| `docs/period-close.md` | statements, reconciliation, close and reopen, the locks (#129, ADR 0045; the month lock built in part) | any write dated in the past, statements, or closes |
| `docs/integration.md` | concurrency, ports, queries, events, inbox, audit | a usecase that writes, a port, query, or event |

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
shareholder_account:read  shareholder_account:post
bank_statement:create  bank_statement:reconcile
price:negotiate
```

Their notes (owner-granted, what grants nothing on what, decided but not built): `docs/routes-and-permissions.md`.

## Routes, errors, and tables

Routes: `docs/routes-and-permissions.md`; each topic file adds the fields, filters, and orders of its own routes. Errors: each topic file lists the codes it answers besides the kernel's (see Errors in `backend/docs/http.md`). The common 404 and 409 are in `docs/routes-and-permissions.md`. Tables: all in the `finance` schema (see Migrations in `backend/docs/database.md`), following Table design in `backend/docs/database.md`; each topic file lists its own, `finance.inbox` is in `docs/integration.md`.

## Pending (do not implement until defined)

- Withholding competence, Q-7 (spec `withholding-competence-by-nf.md`; `docs/withholdings.md`, Resolving it): whether a document whose key is present but ignored (wrong check digit, out of range) may use its typed issue date. Built on the default until the user answers: no, only a document with no key at all uses its typed date.

1. **Funrural not withheld (accountant A1, open):** whether a producer "na folha" still has the SENAR withheld, whether a CNPJ producer never has withholding, other cases. PO recommendation if SENAR stays due: a second tax in the registry. Nothing changes until the answer (`docs/withholdings.md`).
2. **PIS/COFINS on service revenue (accountant A4, open):** on the service contracts' revenue (#84) and the drying fee; asked with the NFS-e (fiscal Pending 5). Revenue only, no tax (S18), until then.
3. **"Negociar preço" (#97):** who starts with `price:negotiate` at the release (Q1 of `docs/product/features/lousa-suggested-price.md`); blocks only turning on the refusal.
4. **A payment typed by mistake (user, open):** whether one where no money moved is reversed without the proof of the refund, and by whom. Until the answer the proof is always asked; the answer comes before `REFUND_PROOF_ACTIVE` is turned on (`docs/titles-and-settlements.md`, `remove`).
5. **A sale undone while paid, when its payment is reversed (user, open):** the commission of a whole load on one contract (today it stays), and a part priced by fixations, whose receivable other loads share (today it stays on its contract). A split part with its own bill is decided and built (`docs/brokerage.md`).
