# Module: fiscal

Notas fiscais: the NF-e the company issues through SEFAZ, and the notes issued elsewhere that it keeps, such as the producer's note on a purchase or the carrier's CT-e.

**Not this module's responsibility:**
- Purchases, sales, freight, and money: `finance` module (read through `FinanceDirectory`)
- Names, documents, state registrations, and addresses of partners and companies: `party` module
- Products: `inventory` module; this module only adds their fiscal data (`ProductTax`)

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Nota fiscal | `Invoice` |
| Nota emitida / nota recebida (anexada) | `InvoiceDirection::Issued` / `Received` |
| Chave de acesso | `access_key` |
| Protocolo de autorização | `protocol` |
| DANFE | the PDF of an issued note |
| Natureza da operação, CFOP, CST | `TaxRule` |
| NCM | `ProductTax.ncm` |
| Inscrição estadual (IE) | `state_registration` |
| Regime tributário (CRT) | `TaxRegime` |
| Certificado digital A1 | the profile's certificate |
| Homologação / produção | `NfeEnvironment::Homologation` / `Production` |
| Nota rejeitada / denegada | `IssueStatus::Rejected` / `Denied` |

## The issuing engine can be swapped

The `fiscal` crate is tried first; if it doesn't work out, sped-nfe takes its place without changes outside `infra/gateways/`.

- The usecases build an `NfeDocument`, this module's own struct (emitter, recipient, items, taxes, transport, payment, and additional information), and hand it to the `NfeGateway` trait. No type of the `fiscal` crate or of sped-nfe appears outside `infra/gateways/`.
- `NfeGateway`:
  - `sign(certificate, environment, document)`: the signed XML and its access key;
  - `transmit(certificate, environment, signed_xml)`: `Authorized` (protocol and the authorized XML, `nfeProc`), `Rejected` (code and message), `Denied` (code and message), or `Processing` (receipt);
  - `query(certificate, environment, access_key, signed_xml)`: the same results, for a note left processing;
  - `cancel(certificate, environment, access_key, protocol, reason)`: `Canceled` (protocol and the event's XML) or `Rejected`;
  - `danfe(authorized_xml)`: the DANFE in PDF.
- `app` picks the implementation with `NFE_ENGINE`:
  - `fiscal` (the first one): `FiscalCrateGateway`, with the `fiscal` crate, a Rust port of sped-nfe that builds the XML (with IBS and CBS), signs it, and talks to SEFAZ. It doesn't make the DANFE, so this gateway renders it with a PDF crate, following the official DANFE layout.
  - `sped` (the fallback, see Pending): `SpedNfeGateway`, calling over HTTP a small service with `nfephp-org/sped-nfe` and `sped-da`.

## Homologation first

- A new profile starts in `Homologation`: its notes go to SEFAZ's test environment and have no fiscal value. Only the owner switches to `Production`, and only with a complete profile and a valid certificate.
- In `Homologation`, the recipient's name goes as `NF-E EMITIDA EM AMBIENTE DE HOMOLOGACAO - SEM VALOR FISCAL`, as SEFAZ requires.

## Entities

### FiscalProfile

The company as the issuer of notes. One per company.

| Field | Type | Rules |
|---|---|---|
| company_id | `Uuid` | the primary key; the CNPJ comes from `party` (`CompanyDirectory`) |
| legal_name | `String` | required (razão social) |
| trade_name | `Option<String>` | nome fantasia |
| state_registration | `String` | required (IE) |
| tax_regime | `TaxRegime` | required |
| address | `Address` (shared_kernel) | required |
| environment | `NfeEnvironment` | starts as `Homologation` |
| series | `i32` | default 1 |
| next_number | `i64` | the next note's number in the series; starts at 1, or after the last note issued elsewhere |
| certificate | `Option<Certificate>` | the A1 certificate, once uploaded: the `.pfx` file and its password, encrypted, the `owner` (the name in it), and `expires_at` (see Certificate) |
| updated_at | `DateTime<Utc>` | |

### Certificate

- Uploaded as a `.pfx` file with its password (`multipart/form-data`, axum's `Multipart`). It must open with the password, belong to the company's CNPJ root (the kernel's `Document::root()`), and not be expired (`DomainError::Invalid` otherwise).
- The file and the password are stored encrypted with AES-256-GCM, with the key in `CERTIFICATE_KEY` (see `app/CLAUDE.md`): the only credential kept in the database. They are decrypted only to call the gateway, and never go to a response, a log, an audit record, or an event.
- The profile's `get` shows only the certificate's `owner` and `expires_at`.

### ProductTax

The fiscal data of a product.

| Field | Type | Rules |
|---|---|---|
| product_id | `Uuid` | a product of the company (`ProductCatalog`); the primary key with `company_id` |
| company_id | `Uuid` | |
| ncm | `String` | 8 digits |
| unit | `String` | the commercial unit on the note; default `KG` |

### TaxRule

The taxes of one kind of operation, filled with the accountant. Each issued note uses one rule.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company among rules not removed (e.g., "Venda de milho dentro do estado") |
| nature | `String` | the natureza da operação |
| cfop_in_state | `String` | 4 digits; used when the recipient is in the issuer's state |
| cfop_out_of_state | `String` | 4 digits; used otherwise |
| taxes | `serde_json::Value` (`JSONB`) | the CST or CSOSN and the rates of ICMS (including deferral), PIS, COFINS, IBS, and CBS, and the IBS/CBS classification; its exact shape is set with the accountant (see Pending) |
| additional_info | `Option<String>` | the legal text the note must carry |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

Tax values are always data from the accountant: never invent a CFOP, a CST, or a rate in code.

### Invoice

Aggregate: the fields every note has, issued or received, plus the operation it belongs to and, for an issued note, its issue data.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| direction | `InvoiceDirection` | `Issued` or `Received` |
| kind | `InvoiceKind` | `Nfe` (modelo 55, the producer's included), `Cte` (freight), or `Other` (paper notes and others); only `Nfe` is issued |
| access_key | `Option<String>` | the chave de acesso: 44 digits, the last one a check digit (modulo 11 of the first 43, weights 2 to 9 from the right, repeating; remainder 0 or 1 gives 0, otherwise 11 minus the remainder); required for `Nfe` and `Cte` (for `Issued`, once signed); unique within the company among invoices not removed |
| number | `String` | required |
| series | `Option<String>` | required for `Issued` |
| issuer_document | `Document` (shared_kernel) | for `Issued`, the company's |
| issuer_name | `String` | required |
| recipient_document | `Option<Document>` | |
| issued_on | `NaiveDate` | |
| total | `i64` | cents |
| operation | `Option<InvoiceOperation>` | the `finance` operation it belongs to: `Sale(id)`, `Purchase(id)`, `Freight(id)`, or `InputPurchase(id)`, checked with `FinanceDirectory`; required for `Issued`, always a `Sale` |
| issue | `Option<IssueData>` | present for `Issued` and absent for `Received` (see IssueData) |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove`; only for `Received` |

- An operation can have several invoices.
- Its files are in `fiscal.invoice_files`: for `Issued`, the signed XML, then the authorized one, and the DANFE; for `Received`, the uploaded XML (up to 1 MB), PDF (up to 5 MB), or both.

### IssueData

What only an issued note has. Exists only inside an `Invoice`.

| Field | Type | Rules |
|---|---|---|
| status | `IssueStatus` | the current status |
| environment | `NfeEnvironment` | where it was sent |
| tax_rule_id | `Uuid` | the rule used |
| answers | `Vec<SefazAnswer>` | every answer SEFAZ gave, in order: the `step` (`Transmission`, `Query`, or `Cancellation`), the `result` (an `IssueStatus`), the `code` (cStat) and the `message` (xMotivo), the `reference` it gave, if any (the authorization or cancellation protocol, or the receipt of a note still processing), and `answered_at`. The latest one holds the current protocol, receipt, or rejection |
| cancellation | `Option<Cancellation>` | once canceled: the `reason` (15 to 255 characters), the `protocol`, and `canceled_at` |

### Value objects

- `InvoiceDirection`: `Issued` or `Received`. Stored as `issued` / `received`.
- `InvoiceKind`: `Nfe`, `Cte`, or `Other`. Stored as `nfe` / `cte` / `other`.
- `IssueStatus`: `Processing`, `Authorized`, `Rejected`, `Denied`, or `Canceled`. Stored as `processing` / `authorized` / `rejected` / `denied` / `canceled`.
- `SefazStep`: `Transmission`, `Query`, or `Cancellation`. Stored as `transmission` / `query` / `cancellation`.
- `InvoiceOperation`: `Sale(id)`, `Purchase(id)`, `Freight(id)`, or `InputPurchase(id)`. Stored as `operation` (`sale` / `purchase` / `freight` / `input_purchase`) and `operation_id`.
- `NfeEnvironment`: `Homologation` or `Production`. Stored as `homologation` / `production`.
- `TaxRegime`: `Simples`, `SimplesExcess`, `Normal`, or `Mei`, the CRT codes 1 to 4. Stored as `simples` / `simples_excess` / `normal` / `mei`.

## Keeping a note issued elsewhere

- The user uploads the XML, the PDF, or both, and may link it to a purchase, a sale, a freight, or an input purchase. The producer issues the note of what he sells, and not every purchase has one.
- With an NF-e or CT-e XML, the fields are read from it (`roxmltree` or `quick-xml`) and must match what the user sent, if anything; with only a PDF, the user types them.

## Issuing a note for a sale

`IssueInvoiceUseCase` receives a `finance` sale and a `TaxRule`:

1. Checks: the profile is complete, with a valid certificate (`fiscal_profile_incomplete`); the sale exists and is `Priced` (`FinanceDirectory`); it has no issued note `Processing` or `Authorized` (`sale_already_invoiced`); the buyer has a name, a document, and an address, plus a state registration if he has one (`PartnerDirectory`, `recipient_incomplete`); the product has a `ProductTax` (`product_without_ncm`).
2. Builds the `NfeDocument`:
   - emitter: the profile, with the company's CNPJ;
   - recipient: the buyer;
   - one item per sale item: the product's name, NCM, and unit; the rule's CFOP, in or out of the state, comparing the issuer's and the recipient's states; the quantity in kg; the unit price, the price per saca divided by 60; the item's value; the rule's taxes;
   - transport: when the sale has a freight, `modFrete` by its terms (`Cif`: by the issuer, `Fob`: by the recipient), the carrier, and the ticket's plates (`TicketDirectory`); otherwise, no freight;
   - payment: the installments of the sale's receivable;
   - additional information: the rule's text plus the user's.
3. In one transaction, takes the series' next number (`UPDATE ... SET next_number = next_number + 1 RETURNING`) and saves the invoice as `Processing`.
4. Signs it (`sign`) and saves the signed XML and the access key; then transmits it (`transmit`), saves SEFAZ's answer in its `answers`, and sets its status: `Authorized` (also saving the authorized XML and the DANFE from `danfe`), `Rejected`, `Denied`, or still `Processing` (the answer's reference is the receipt). The SEFAZ calls are never inside a database transaction.

- A `Rejected` note can be sent again after the data is fixed, with the same number (`RetryInvoiceUseCase`). A `Denied` note keeps its number and can't be sent again.
- Every 5 minutes, `app` runs `CheckProcessingInvoicesUseCase`, which resolves the notes `Processing` for more than 2 minutes: with a signed XML, through `query`; without one, by signing and transmitting again.
- `CancelInvoiceUseCase` cancels an `Authorized` note with a reason, through `cancel`, saving the answer and, when accepted, the `cancellation`. If SEFAZ refuses (e.g., past the deadline), the note stays `Authorized` with the refusal in its `answers`, and the usecase returns `DomainError::Rule` with code `cancel_rejected` and SEFAZ's message.

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
invoice:create  invoice:read  invoice:update  invoice:delete
tax_rule:create  tax_rule:read  tax_rule:update  tax_rule:delete
product_tax:read  product_tax:update
```

The fiscal profile and the certificate are owner only.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| profile get / update | owner only | `update` changes everything but `environment`, `next_number` after the first issued note, and the certificate |
| profile set certificate | owner only | see Certificate |
| profile set environment | owner only | see Homologation first |
| product tax get / list | owner or `product_tax:read` | |
| product tax update | owner or `product_tax:update` | creates or changes it |
| tax rule register / update | owner or `tax_rule:create` / `tax_rule:update` | see TaxRule |
| tax rule get / list | owner or `tax_rule:read` | |
| tax rule remove | owner or `tax_rule:delete` | |
| invoice attach | owner or `invoice:create` | `AttachInvoiceUseCase`: see Keeping a note issued elsewhere; a repeated `access_key` is `RepositoryError::Conflict` |
| invoice issue / retry | owner or `invoice:create` | see Issuing a note for a sale |
| invoice cancel | owner or `invoice:update` | see Issuing a note for a sale |
| invoice get / list | owner or `invoice:read` | an issued note with its answers and cancellation; filters: `direction`, `kind`, `status`, `operation` with `operation_id`, `document`, a period by `issued_on` |
| invoice download | owner or `invoice:read` | `GET /invoices/{id}/xml` and `GET /invoices/{id}/pdf` |
| invoice update | owner or `invoice:update` | only a `Received` one: the linked operation, and the typed fields when there is no XML |
| invoice remove | owner or `invoice:delete` | only a `Received` one |
| invoice purge | owner only | only a `Received` one; issued notes are never deleted |
| check_processing | `System` only | `CheckProcessingInvoicesUseCase`, run every 5 minutes by `app` |

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/CLAUDE.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `FinanceDirectory` | `sales(company_id, ids)`: the sale's buyer, product, quantity, items, value, date, ticket, freight, and receivable installments; `operation_ids(company_id, kind, ids)`: which purchases, sales, input purchases, or freights exist | `finance::find_sales` and `finance::find_operation_ids` |
| `PartnerDirectory` | `details(company_id, ids)`: name, document, state registration, and address | `party::find_partner_details` |
| `CompanyDirectory` | `documents(ids)`: the companies' documents | `party::find_companies` |
| `ProductCatalog` | `find(company_id, ids)`: name, unit, and category | `inventory::find_products` |
| `TicketDirectory` | `find(company_id, ids)`: the plates | `weighing::find_tickets` |

## Events

**Publishes:** none.

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `CompanyPurged` | `party` | purges all of the company's fiscal data (see Pending: keeping notes for 5 years) |

## Tables

All tables live in the `fiscal` schema (see Migrations in `backend/CLAUDE.md`) and follow Table design in `backend/CLAUDE.md`.

| Table | Description |
|---|---|
| `fiscal.profiles` | one row per company; `trade_name` is the only nullable column |
| `fiscal.certificates` | the certificate of each profile that has one, 1:1 (primary key `company_id`): the encrypted file and password, the owner, and the expiry |
| `fiscal.product_taxes` | primary key `(company_id, product_id)` |
| `fiscal.tax_rules` | unique `(company_id, name)` among those not removed |
| `fiscal.invoices` | the fields every note has; unique `(company_id, access_key)` among those not removed; unique `(company_id, series, number)` for `issued` |
| `fiscal.invoice_operations` | the operation of each invoice linked to one, 1:1 (primary key `invoice_id`): `operation` and `operation_id`; index on `(operation, operation_id)` |
| `fiscal.issued_invoices` | the issue data of each issued note, 1:1 (primary key `invoice_id`): `status`, `environment`, `tax_rule_id` |
| `fiscal.sefaz_answers` | every answer SEFAZ gave about an issued note, in order; primary key `(invoice_id, answered_at)`; `reference` is the only nullable column |
| `fiscal.invoice_cancellations` | the cancellation of each canceled note, 1:1 (primary key `invoice_id`) |
| `fiscal.invoice_files` | the files of each invoice (`BYTEA`), with content type, size, and SHA-256; primary key `(invoice_id, kind)` |
| `fiscal.inbox` | events already processed (see Events in `backend/CLAUDE.md`) |

## Pending (do not implement until defined)

1. **Tax data:** the exact fields of `TaxRule.taxes` and their values for each operation (CFOP, ICMS on corn including deferral, PIS, COFINS, IBS, and CBS), defined with the accountant during the homologation tests.
2. **More notes:** correction letter (CC-e), voiding unused numbers (inutilização), contingency, and notes for other operations: the return of stored grain on a withdrawal and transfers between companies of different owners.
3. **The sped-nfe fallback:** the service and its API are designed only if the `fiscal` crate doesn't work out.
4. **Keeping notes for 5 years:** the law requires keeping the XMLs; how should that work when a company is purged?
5. **Certificate expiry:** should the owner be warned before the certificate expires?
