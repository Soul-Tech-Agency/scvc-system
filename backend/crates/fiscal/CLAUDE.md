# Module: fiscal

Notas fiscais: the NF-e the company issues through SEFAZ, and the notes issued elsewhere that it keeps, such as the producer's note on a purchase or the carrier's CT-e.

**Not this module's responsibility:**
- Purchases, sales, freight, and money: `finance` module (read through `FinanceDirectory`)
- Names, documents, state registrations, and addresses of partners and companies: `party` module
- Products: `inventory` module; this module only adds their fiscal data (`ProductTax`)

## Topics

The detailed rules are in `docs/`. Read only the files the task touches.

| File | What it covers | Read it when |
|---|---|---|
| `docs/pending.md` | what is not decided yet (a regime other than normal, more notes, contingency, sale a fixar, plates, NFS-e, the #121 notes) | before implementing anything in this module |
| `docs/profile-and-certificate.md` | `FiscalProfile`, homologation and production, the A1 certificate (upload, encryption, opening limits, memory), the expiry warning job, their usecases, routes, errors, and tables | the profile, the environment, the certificate, or its warning |
| `docs/tax-rules.md` | `ProductTax`, `CustomerTaxProfile`, `PartnerTaxProfile`, `TaxRule`, configurable NF-e issuing (tax values are settings, never code), choosing a note's rule, their usecases, routes, errors, and tables | tax rules, tax profiles, a product's fiscal data, how a note's rule is chosen, or any tax value a note carries |
| `docs/issuing.md` | the `NfeGateway` engine and the SEFAZ client, the technical supplier's code (CSRT), issuing, retrying, checking, and canceling a note, the correction letter (CC-e), voiding unused numbers, the concurrency of those saves, and their errors | issuing, retry, cancel, correction letters, number voidings, the 5-minute checks, or the gateway |
| `docs/invoices.md` | `Invoice`, `IssueData`, keeping a note issued elsewhere (attach), the invoice CRUD and downloads, their routes, errors, and tables | invoices, attach, get, list, update, remove, purge, download, or the invoice tables |
| `docs/import.md` | import batches (screen, assistant, integration key), confirm and K-B, the hand-attach restore, the A7 detail and partner draft, idempotency, the import jobs and revoked keys | importing notes, batches, the hand attach of a removed key, or the import jobs |
| `docs/integration.md` | ports, the public query and the data export, events published and consumed, the inbox | another module's data or events, the data export, or the company purge |
| `docs/period-close.md` | what a closed month (#129, decided, not built) locks in this module | attaching, importing, changing, removing, or canceling a note dated in the past |

## Glossary

Business terms (as users say them, in Portuguese) and their names in code.

| Business term (pt-BR) | Code name |
|---|---|
| Nota fiscal | `Invoice` |
| Nota emitida / nota recebida (anexada) | `InvoiceDirection::Issued` / `Received` |
| Chave de acesso | `access_key` |
| Protocolo de autorização | `protocol` |
| Carta de correção (CC-e) | `InvoiceCorrection` |
| Inutilização de números | `NumberVoiding` |
| DANFE | the PDF of an issued note |
| Natureza da operação, CFOP, CST | `TaxRule` |
| Operação (venda...) | `FiscalOperation` |
| Perfil fiscal do cliente (produtor rural, contribuinte, não contribuinte...) | `CustomerTaxProfile` |
| Perfil fiscal de um parceiro | `PartnerTaxProfile` |
| Dentro / fora do estado | `Destination::InState` / `OutOfState` |
| NCM | `ProductTax.ncm` |
| Inscrição estadual (IE) | `state_registration` |
| Regime tributário (CRT) | `TaxRegime` |
| Certificado digital A1 | the profile's certificate |
| Homologação / produção | `NfeEnvironment::Homologation` / `Production` |
| Responsável técnico / CSRT | `TechnicalSupplier` / `SupplierCode` |
| Nota rejeitada / denegada | `IssueStatus::Rejected` / `Denied` |

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
invoice:create  invoice_import:create  invoice:read  invoice:update  invoice:delete
tax_rule:create  tax_rule:read  tax_rule:update  tax_rule:delete
tax_profile:create  tax_profile:read  tax_profile:update  tax_profile:delete
partner_tax_profile:read  partner_tax_profile:update
product_tax:read  product_tax:update
fiscal_profile:read
```

The fiscal profile and the certificate are owner only, except reading the profile (`fiscal_profile:read`). Only an owner grants `tax_rule:create`, `tax_rule:update`, `tax_rule:delete`, `fiscal_profile:read`, `product_tax:update`, `tax_profile:create`, `tax_profile:update`, `tax_profile:delete`, and `partner_tax_profile:update` (`OWNER_GRANTED_PERMISSIONS`).

## Routes

- `PATCH` bodies carry only the fields that change; an unknown field answers 400 `bad_request`. Names are trimmed and refused with a control character or past 200 characters; the names on the note (`legal_name`, `trade_name`, `nature`) have the NF-e's 60, and `additional_info` (the rule's and the user's) the NF-e's 5,000.
- An unknown multipart part, or a body that is not multipart, answers 400 `bad_request`.
- The multipart routes check who is calling before reading any of the body: `POST /invoices` and the batch upload need `invoice:create` or `invoice_import:create`, and `POST /fiscal-profile/certificate` the owner. A caller without it gets 403 `forbidden` at once, so an upload never holds a request open for a caller who can't send it.

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/docs/http.md`):

- each topic file in `docs/` has the table of its own codes.

A sale, product, partner, profile, rule, operation, or note that doesn't exist in the company answers 404 `not_found`. A repeated access key on attach answers the kernel's 409 `conflict`.

## Tables

All tables live in the `fiscal` schema (see Migrations in `backend/docs/database.md`) and follow Table design in `backend/docs/database.md`.

Each topic file in `docs/` lists its own tables.

## Pending (do not implement until defined)

NF-e issuing is configurable (user, 2026-12-17): tax values and the like are settings the company's accountant fills in the system, never code and never asked of the accountant before building (`docs/tax-rules.md`, Configurable NF-e issuing). The open items are in `docs/pending.md`: read it before implementing anything in this module.
