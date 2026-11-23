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
| Operação (venda...) | `FiscalOperation` |
| Perfil fiscal do cliente (produtor rural, contribuinte, não contribuinte...) | `CustomerTaxProfile` |
| Perfil fiscal de um parceiro | `PartnerTaxProfile` |
| Dentro / fora do estado | `Destination::InState` / `OutOfState` |
| NCM | `ProductTax.ncm` |
| Inscrição estadual (IE) | `state_registration` |
| Regime tributário (CRT) | `TaxRegime` |
| Classificação de IBS/CBS (CST e cClassTrib) | the IBS/CBS classification in `TaxRule.taxes` |
| Calculadora de tributos da reforma (Receita Federal) | the tax calculator (see IBS and CBS calculation) |
| Alíquotas de CBS, IBS estadual e IBS municipal (a partir de 2027) | `IbsCbsRates` |
| Alíquotas do Simples Nacional do mês (linha do PGDAS-D) | `SimplesRates` |
| Simples optante pelo regime regular do IBS/CBS | `FiscalProfile.ibs_cbs_regular` |
| Certificado digital A1 | the profile's certificate |
| Homologação / produção | `NfeEnvironment::Homologation` / `Production` |
| Nota rejeitada / denegada | `IssueStatus::Rejected` / `Denied` |

## Issuing engine

- The usecases build an `NfeDocument`, this module's own struct (emitter, recipient, items, taxes, transport, payment, and additional information), and hand it to the `NfeGateway` trait (see Gateways in `backend/CLAUDE.md`). No type of the `fiscal` crate appears outside `infra/gateways/`.
- `NfeGateway`:
  - `sign(certificate, environment, document)`: the signed XML and its access key;
  - `transmit(certificate, environment, signed_xml)`: `Authorized` (protocol and the authorized XML, `nfeProc`), `Rejected` (code and message), `Denied` (code and message), or `Processing` (receipt);
  - `query(certificate, environment, access_key, signed_xml)`: the same results, for a note left processing;
  - `cancel(certificate, environment, access_key, protocol, reason)`: `Canceled` (protocol and the event's XML) or `Rejected`;
  - `danfe(authorized_xml)`: the DANFE in PDF.
- The implementation, built by `app`, is `FiscalCrateGateway`, with the `fiscal` crate, a Rust port of sped-nfe that builds the XML (with IBS and CBS), signs it, and talks to SEFAZ. It doesn't make the DANFE, so this gateway renders it with a PDF crate, following the official DANFE layout. There is no other engine.
- The IBS and CBS values the document carries come from a second gateway, to the Receita's calculator (see IBS and CBS calculation).

## IBS and CBS calculation

Decided by the user on 2026-11-21 (backlog #26, [tax-reform-calculator](../../../docs/product/features/tax-reform-calculator.md)); the technical study is `docs/architecture/tax-calculator-feasibility.md`.

- The IBS and CBS of an issued note are computed by the Receita Federal's official calculator (Calculadora de Tributos da Reforma Tributária, MIT), never typed and never computed by this module's own code. The values go on the note as the calculator returns them, with its rounding, and are never recomputed.
- Both calculators are in scope: `calculadora-rtc-regime-regular` and `calculadora-rtc-simples-nacional`; each note is computed under its issuer's profile, read in the same flow, never the buyer's (block K decided by the user on 2026-11-22: T5, T6):

| `tax_regime` | `ibs_cbs_regular` | Calculator |
|---|---|---|
| `Normal` | (not read) | regime regular |
| `Simples` | `false` | Simples Nacional, with the month's `SimplesRates` |
| `Simples` | `true` | regime regular; the note keeps its CRT |
| `SimplesExcess` | either | as `Simples` (study §11), to confirm: Pending 4 |
| `Mei` | (not read) | none: the note is refused, `DomainError::Rule` code `mei_not_supported`, "A emissão de notas para MEI ainda não está disponível no sistema." (approved 2026-11-22, block L), until a MEI client appears |

- **Nominal rates from 2027** (T2): from a note dated 2027-01-01, the regime regular calculator receives the CBS, state IBS, and municipal IBS rates of the company's `IbsCbsRates` valid on the note's date (`issued_on`), typed in the system by the accountant until the calculator carries them. A note dated up to 2026-12-31 sends none (the calculator holds the 2026 test rates and refuses rates from the caller). Without rates valid on the note's date, the note is refused: `DomainError::Rule` code `ibs_cbs_rates_missing`, "Faltam as alíquotas de IBS e CBS desta data. Peça-as ao seu contador." (approved 2026-11-22, block L).
- **Simples rates** (T7): the Simples Nacional calculator receives the `SimplesRates` of the note's month (`issued_on`). Without them, the note is refused: `DomainError::Rule` code `simples_rates_missing`, "Faltam as alíquotas do Simples Nacional deste mês. Peça-as ao seu contador.". The calculator's preloaded first-bracket rates are never used.
- **Failures** (T4, T9): the note is refused, never issued without IBS/CBS values. An item the calculator refuses: `DomainError::Rule` code `tax_calculation_refused`, whose message is the calculator's message for that item. The calculator unavailable: `DomainError::Rule` code `tax_calculator_unavailable`, "O cálculo dos tributos está indisponível. Tente de novo em instantes.". The Receita's online calculator is never called, not even as a fallback.
- The calculator runs as a separate Java service on the platform's server, outside the Rust binary, and is called only through a gateway (see Gateways in `backend/CLAUDE.md`), like `NfeGateway`: no type of it appears outside `infra/gateways/`, and the call is never inside a database transaction. Its interface is set by the technical study.
- The calculator doesn't classify: the note sends, per item, the CST and `cClassTrib` of the note's rule (`TaxRule.taxes`), which the accountant fills, plus the date, the place, the NCM, and the item's value. ICMS, PIS, and COFINS stay as the rule says.
- **A rule without the IBS/CBS classification** (decided 2026-11-22, block L): the note is refused before the calculator is called, `DomainError::Rule` code `tax_rule_without_ibs_cbs`; its message is pending the user's approval (proposed: "A regra fiscal {regra} não tem a classificação de IBS/CBS. Complete-a com o seu contador."; Pending 6).
- Only the sale's NF-e is calculated for now (`FiscalOperation::Sale`); the other notes in the backlog come with their own features.
- What is still open before this can be built: Pending 4 to 6 (narrowed by blocks K and L).

## Homologation first

- A new profile starts in `Homologation`: its notes go to SEFAZ's test environment and have no fiscal value. Only the owner switches to `Production`, and only with a complete profile and a valid certificate.
- In `Homologation`, the recipient's name goes as `NF-E EMITIDA EM AMBIENTE DE HOMOLOGACAO - SEM VALOR FISCAL`, as SEFAZ requires.

## Entities

### FiscalProfile

The company as the issuer of notes. One per company.

| Field | Type | Rules |
|---|---|---|
| company_id | `Uuid` | the primary key; the issuer's document comes from `party` (`CompanyDirectory`): a CNPJ, or a CPF (a farm whose company is a rural producer issuing with his CPF) |
| legal_name | `String` | required (razão social, or the producer's name) |
| trade_name | `Option<String>` | nome fantasia |
| state_registration | `String` | required (IE) |
| tax_regime | `TaxRegime` | required |
| ibs_cbs_regular | `bool` | default `false`: a Simples company that pays IBS and CBS in the regular regime (decided 2026-11-22, T6), set by the owner with the accountant; read only when `tax_regime` is `Simples` or `SimplesExcess` (see IBS and CBS calculation) |
| address | `Address` (shared_kernel) | required |
| environment | `NfeEnvironment` | starts as `Homologation` |
| series | `i32` | default 1 |
| next_number | `i64` | the next note's number in the series; starts at 1, or after the last note issued elsewhere |
| certificate | `Option<Certificate>` | the A1 certificate, once uploaded: the `.pfx` file and its password, encrypted, the `owner` (the name in it), `expires_at`, and `last_warned_days` (see Certificate and Certificate expiry warning) |
| updated_at | `DateTime<Utc>` | |

### Certificate

- Uploaded as a `.pfx` file with its password (`multipart/form-data`, axum's `Multipart`). It must open with the password, belong to the root of the company's document (the kernel's `Document::root()`: the whole CPF, or the first 8 characters of the CNPJ), and not be expired (`DomainError::Invalid` otherwise).
- The file and the password are stored encrypted with AES-256-GCM, with the key in `CERTIFICATE_KEY` (see `app/CLAUDE.md`): the only credential kept in the database. They are decrypted only to call the gateway, and never go to a response, a log, an audit record, an event, or the company's data export.
- The profile's `get` shows only the certificate's `owner` and `expires_at`.
- The owners are warned before it expires (see Certificate expiry warning).

### IbsCbsRates

The nominal IBS and CBS rates a company's notes send to the regime regular calculator from 2027, until the calculator carries them (decided 2026-11-22, T2). Typed by the accountant from the official publication, as a member with `ibs_cbs_rates:create` / `update`, or by the owner (decided 2026-11-22, block L); never filled by the system. Kept by the date they take effect (`valid_from`), since the transition changes them each year (confirmed 2026-11-22, block L).

| Field | Type | Rules |
|---|---|---|
| company_id | `Uuid` | |
| valid_from | `NaiveDate` | the first date the rates apply; the primary key with `company_id`; a note uses the row with the latest `valid_from` at or before its `issued_on` |
| cbs | `Decimal` | CBS, in percentage points; 0 to 100, at most 4 places (`NUMERIC(7,4)`) |
| ibs_state | `Decimal` | state IBS; as `cbs` |
| ibs_city | `Decimal` | municipal IBS; as `cbs` |
| created_at | `DateTime<Utc>` | set in `new` |
| updated_at | `DateTime<Utc>` | |

### SimplesRates

A Simples company's effective-rate line of one month, from its PGDAS-D, which the Simples Nacional calculator needs (it doesn't compute the effective rate) (decided 2026-11-22, T7). Typed by the owner or a member with `simples_rates:create` / `update` (decided 2026-11-22, block L).

| Field | Type | Rules |
|---|---|---|
| company_id | `Uuid` | |
| period | `NaiveDate` | the first day of the month (período de apuração); the primary key with `company_id` |
| rates | per annex | `pCBSSN` and `pIBSSN` for annexes I to V, with and without ISS redistribution for III to V, as the calculator's `aliquotasEfetivas`; each a `Decimal` in percentage points, 0 to 100 |
| sublimit_exceeded | `bool` | `impedimentoSublimite` |
| fator_r | `bool` | `fatorR` |
| created_at | `DateTime<Utc>` | set in `new` |
| updated_at | `DateTime<Utc>` | |

### ProductTax

The fiscal data of a product.

| Field | Type | Rules |
|---|---|---|
| product_id | `Uuid` | a product of the company (`ProductCatalog`); the primary key with `company_id` |
| company_id | `Uuid` | |
| ncm | `String` | 8 digits |
| unit | `String` | the commercial unit on the note; default `KG` |

### CustomerTaxProfile

A kind of customer for taxes: a registry each company manages, so a new kind is a new record, never a code change.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company among profiles not removed |
| system_key | `Option<SystemTaxProfile>` | marks the three the system derives from a partner's data (see Choosing a note's tax rule); at most one per key in the company; such a profile can be renamed but not removed |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

The company's profiles are created the first time they are read: `Produtor rural` (`RuralProducer`), `Empresa contribuinte do ICMS` (`Taxpayer`), and `Não contribuinte` (`NonTaxpayer`). A profile the company adds (e.g., `Cooperativa`) reaches a partner only through a `PartnerTaxProfile`.

### PartnerTaxProfile

The profile a partner gets instead of the derived one.

| Field | Type | Rules |
|---|---|---|
| company_id | `Uuid` | |
| partner_id | `Uuid` | a partner of the company (`PartnerDirectory`, `NotFound` otherwise); the primary key with `company_id` |
| profile_id | `Uuid` | a `CustomerTaxProfile` of the company, not removed |

### TaxRule

The taxes of one kind of operation, for one kind of customer, in or out of the state, filled with the accountant. Each issued note uses one rule, chosen by the system (see Choosing a note's tax rule).

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| name | `String` | required; unique within the company among rules not removed (e.g., "Venda a produtor rural dentro do estado") |
| operation | `FiscalOperation` | required |
| profile_id | `Uuid` | a `CustomerTaxProfile` of the company, not removed |
| destination | `Destination` | `InState` or `OutOfState` |
| ncm | `Option<String>` | 8 digits: a rule only for that NCM (e.g., corn), when the accountant says a crop differs; `None` = every product |
| nature | `String` | the natureza da operação |
| cfop | `String` | 4 digits |
| taxes | `serde_json::Value` (`JSONB`) | the CST or CSOSN and the rates of ICMS (including deferral), PIS, and COFINS; for IBS and CBS, only their classification, the CST and the `cClassTrib`, never their rates or values (see IBS and CBS calculation); its exact shape is set with the accountant (see Pending) |
| additional_info | `Option<String>` | the legal text the note must carry |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

- One rule per scope (`operation`, `profile_id`, `destination`, `ncm`) among the rules not removed; another one is `RepositoryError::Conflict`.
- Tax values are always data from the accountant: never invent a CFOP, a CST, a `cClassTrib`, or a rate in code, and never create a rule with values on the company's behalf. The one exception is the IBS and CBS values (rates, reductions, bases, and amounts), which come from the Receita Federal's calculator (see IBS and CBS calculation); their classification is still the accountant's, and so are the rates the calculator receives from 2027 (`IbsCbsRates`) and a Simples company's monthly line (`SimplesRates`), typed apart from the rules.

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
| issuer_document | `Document` (shared_kernel) | for `Issued`, the company's (CNPJ or CPF) |
| issuer_name | `String` | required |
| recipient_document | `Option<Document>` | |
| issued_on | `NaiveDate` | |
| total | `i64` | cents |
| operation | `Option<InvoiceOperation>` | the `finance` operation it belongs to: `Sale(id)`, `Purchase(id)`, `Freight(id)`, or `InputPurchase(id)`, checked with `FinanceDirectory`; required for `Issued`, always a `Sale` |
| issue | `Option<IssueData>` | present for `Issued` and absent for `Received` (see IssueData) |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove`; only for `Received` |

- An operation can have several invoices.
- Its files are in `fiscal.invoice_files`: for `Issued`, the signed XML, then the authorized one, the DANFE, and, once canceled, the cancellation event's XML (`procEventoNFe`), which the law also requires keeping; for `Received`, the uploaded XML (up to 1 MB), PDF (up to 5 MB), or both.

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
- `FiscalOperation`: `Sale` for now; the notes in the backlog add theirs. Stored as `sale`.
- `Destination`: `InState` or `OutOfState`. Stored as `in_state` / `out_of_state`.
- `SystemTaxProfile`: `RuralProducer`, `Taxpayer`, or `NonTaxpayer`. Stored as `rural_producer` / `taxpayer` / `non_taxpayer`.

## Keeping a note issued elsewhere

- The user uploads the XML, the PDF, or both, and may link it to a purchase, a sale, a freight, or an input purchase. The producer issues the note of what he sells, and not every purchase has one.
- With an NF-e or CT-e XML, the fields are read from it (`roxmltree` or `quick-xml`) and must match what the user sent, if anything; with only a PDF, the user types them.

## Choosing a note's tax rule

The user never picks a rule: the note's rule is chosen from the recipient and the operation.

1. **Operation:** `Sale`, for a sale.
2. **Recipient's profile:** the partner's `PartnerTaxProfile`, when there is one. Otherwise it is derived from the partner's data (`PartnerDirectory`): a CPF with a numeric state registration is `RuralProducer`; a CNPJ with a numeric state registration is `Taxpayer`; no state registration, or `ISENTO`, is `NonTaxpayer`. The derived profile is the company's profile with that `system_key`.
3. **Destination:** `InState` when the recipient's address is in the issuer's state, `OutOfState` otherwise.
4. **Rule:** the rule of that operation, profile, and destination with the product's NCM; without one, the rule of that scope with no NCM. With neither, `DomainError::Rule` with code `tax_rule_missing`: "Não há regra fiscal para {operação} a {perfil} {dentro do estado / fora do estado}. Cadastre-a com o seu contador.".

The note's `indIEDest` comes from the recipient's state registration, not from the profile: a numeric one is 1 (contribuinte), `ISENTO` is 2, none is 9.

## Issuing a note for a sale

`IssueInvoiceUseCase` receives a `finance` sale:

1. Checks: the profile is complete, with a valid certificate (`fiscal_profile_incomplete`); the sale exists and is `Priced` (`FinanceDirectory`); it has no issued note `Processing` or `Authorized` (`sale_already_invoiced`); the buyer has a name, a document, and an address, plus a state registration if he has one (`PartnerDirectory`, `recipient_incomplete`); the product has a `ProductTax` (`product_without_ncm`); there is a rule for it (see Choosing a note's tax rule, `tax_rule_missing`), with the IBS/CBS classification (`tax_rule_without_ibs_cbs`; see IBS and CBS calculation); and the profile's `tax_regime` isn't `Mei` (`mei_not_supported`).
2. Builds the `NfeDocument`:
   - emitter: the profile, with the company's document (CNPJ or CPF);
   - recipient: the buyer, with `indIEDest`;
   - one item per sale item: the product's name, NCM, and unit; the rule's CFOP; the quantity in kg; the unit price, the price per saca divided by 60; the item's value; the rule's taxes, with the IBS and CBS values from the calculator, called outside any transaction; a missing rate line, a refused item, or the calculator unavailable stops the note here, before a number is taken (`ibs_cbs_rates_missing`, `simples_rates_missing`, `tax_calculation_refused`, `tax_calculator_unavailable`; see IBS and CBS calculation);
   - transport: when the sale has a freight, `modFrete` by its terms (`Cif`: by the issuer, `Fob`: by the recipient), the carrier, and the ticket's plates (`TicketDirectory`); otherwise, no freight;
   - payment: the installments of the sale's receivable;
   - additional information: the rule's text plus the user's.
3. In one transaction, takes the series' next number (`UPDATE ... SET next_number = next_number + 1 RETURNING`) and saves the invoice as `Processing`, with the rule used.
4. Signs it (`sign`) and saves the signed XML and the access key; then transmits it (`transmit`), saves SEFAZ's answer in its `answers`, and sets its status: `Authorized` (also saving the authorized XML and the DANFE from `danfe`), `Rejected`, `Denied`, or still `Processing` (the answer's reference is the receipt). The SEFAZ calls are never inside a database transaction.

- A `Rejected` note can be sent again after the data is fixed, with the same number (`RetryInvoiceUseCase`), choosing its rule again and calculating its IBS and CBS again. A `Denied` note keeps its number and can't be sent again.
- Every 5 minutes, `app` runs `CheckProcessingInvoicesUseCase`, which resolves the notes `Processing` for more than 2 minutes: with a signed XML, through `query`; without one, by signing and transmitting again.
- `CancelInvoiceUseCase` cancels an `Authorized` note with a reason, through `cancel`, saving the answer and, when accepted, the `cancellation` and the event's XML. If SEFAZ refuses (e.g., past the deadline), the note stays `Authorized` with the refusal in its `answers`, and the usecase returns `DomainError::Rule` with code `cancel_rejected` and SEFAZ's message.

## Certificate expiry warning

- Every day, `app` runs `AlertExpiringCertificatesUseCase` (`System`). It reads the certificates of every company, the only read in this module not filtered by one company, and computes each one's `days_left`: the date of `expires_at` minus today, both in Brasília time.
- The thresholds are 30, 15, 7, and 1 day before, and the day itself (0). A certificate whose `days_left` is at or below a threshold it wasn't warned about yet gets one warning, with its real `days_left`, and `last_warned_days` becomes the smallest threshold at or above `days_left`. So each run sends at most one warning per certificate, a day the job didn't run is made up on the next run, and a certificate uploaded with 10 days left is warned at once, then at 7, 1, and 0.
- A warning publishes `CertificateExpiryDetected` (`company_id`, `company_name`: the profile's `trade_name`, or else its `legal_name`, `expires_at`, `days_left`) and sets `last_warned_days`, in one transaction per certificate, with one `ActionPerformed` (`fiscal.certificate.warn_expiry`, actor `System`, the company's `company_id`).
- `notification` sends it to the company's owners, by e-mail and by WhatsApp.
- After the day it expires, there are no more warnings: notes can't be issued (`fiscal_profile_incomplete`) until a new certificate is uploaded. A new certificate starts with `last_warned_days` empty.

## This module's permissions

Exported in `pub const PERMISSIONS`:

```
invoice:create  invoice:read  invoice:update  invoice:delete
tax_rule:create  tax_rule:read  tax_rule:update  tax_rule:delete
tax_profile:create  tax_profile:read  tax_profile:update  tax_profile:delete
partner_tax_profile:read  partner_tax_profile:update
product_tax:read  product_tax:update
ibs_cbs_rates:create  ibs_cbs_rates:read  ibs_cbs_rates:update
simples_rates:create  simples_rates:read  simples_rates:update
```

The fiscal profile and the certificate are owner only. The rate permissions (decided 2026-11-22, block L) are the "fiscal permission" of #26 T2 and T7, for the accountant as a `Restricted` member; there is no `delete`, since rates have no remove.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| profile get / update | owner only | `update` changes everything but `environment`, `next_number` after the first issued note, and the certificate; `ibs_cbs_regular` included |
| ibs cbs rates register / update | owner or `ibs_cbs_rates:create` / `ibs_cbs_rates:update` | see IbsCbsRates; `update` changes the rates, not `valid_from`; a repeated `valid_from` is `RepositoryError::Conflict` |
| ibs cbs rates list | owner or `ibs_cbs_rates:read` | ordered by `valid_from DESC` |
| simples rates register / update | owner or `simples_rates:create` / `simples_rates:update` | see SimplesRates; `update` changes the line, not `period`; a repeated `period` is `RepositoryError::Conflict` |
| simples rates list | owner or `simples_rates:read` | ordered by `period DESC` |
| profile set certificate | owner only | see Certificate |
| profile set environment | owner only | see Homologation first |
| product tax get / list | owner or `product_tax:read` | |
| product tax update | owner or `product_tax:update` | creates or changes it |
| tax profile register | owner or `tax_profile:create` | see CustomerTaxProfile |
| tax profile get / list | owner or `tax_profile:read` | ordered by `name, id` |
| tax profile update | owner or `tax_profile:update` | only the name |
| tax profile remove | owner or `tax_profile:delete` | not a system profile (`system_tax_profile`), and only while no rule or partner not removed uses it (`tax_profile_in_use`) |
| partner tax profile get / list | owner or `partner_tax_profile:read` | each partner's profile: the one set, or the derived one, marked as such |
| partner tax profile update | owner or `partner_tax_profile:update` | sets the partner's profile, or clears it (back to the derived one) |
| tax rule register / update | owner or `tax_rule:create` / `tax_rule:update` | see TaxRule; a rule used by a note keeps its id, and a note keeps what was issued |
| tax rule get / list | owner or `tax_rule:read` | filters: `operation`, `profile_id`, `destination`, `ncm`; the frontend shows them as a grid per operation (profiles by destination), with the empty cells |
| tax rule remove | owner or `tax_rule:delete` | |
| invoice attach | owner or `invoice:create` | `AttachInvoiceUseCase`: see Keeping a note issued elsewhere; a repeated `access_key` is `RepositoryError::Conflict` |
| invoice issue / retry | owner or `invoice:create` | see Issuing a note for a sale |
| invoice cancel | owner or `invoice:update` | see Issuing a note for a sale |
| invoice get / list | owner or `invoice:read` | an issued note with its answers and cancellation; filters: `direction`, `kind`, `status`, `operation` with `operation_id`, `document`, a period by `issued_on` |
| invoice download | owner or `invoice:read` | `GET /invoices/{id}/xml` and `GET /invoices/{id}/pdf` |
| invoice update | owner or `invoice:update` | only a `Received` one: the linked operation, and the typed fields when there is no XML |
| invoice remove | owner or `invoice:delete` | only a `Received` one |
| invoice purge | owner only | only a `Received` one; issued notes are never deleted while the company exists |
| check_processing | `System` only | `CheckProcessingInvoicesUseCase`, run every 5 minutes by `app` |
| alert_expiring_certificates | `System` only | `AlertExpiringCertificatesUseCase`, run daily by `app`; see Certificate expiry warning |

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/CLAUDE.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `FinanceDirectory` | `sales(company_id, ids)`: the sale's buyer, product, quantity, items, value, date, ticket, freight, and receivable installments; `operation_ids(company_id, kind, ids)`: which purchases, sales, input purchases, or freights exist | `finance::find_sales` and `finance::find_operation_ids` |
| `PartnerDirectory` | `details(company_id, ids)`: name, document, state registration, and address | `party::find_partner_details` |
| `CompanyDirectory` | `documents(ids)`: the companies' documents | `party::find_companies` |
| `ProductCatalog` | `find(company_id, ids)`: name, unit, and category | `inventory::find_products` |
| `TicketDirectory` | `find(company_id, ids)`: the plates | `weighing::find_tickets` |

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `export_company(company_id)` | the company's files for its data export, in `fiscal/`: `perfil_fiscal.csv` (never the certificate), `perfis_fiscais_de_clientes.csv`, `perfis_fiscais_dos_parceiros.csv`, `regras_fiscais.csv`, `aliquotas_ibs_cbs.csv`, `aliquotas_simples_nacional.csv`, `dados_fiscais_dos_produtos.csv`, `notas.csv`, `respostas_da_sefaz.csv`, in the format of `crates/data_export/CLAUDE.md`; and every note's files as stored: `notas/emitidas/<access_key>.xml` (the authorized XML), `<access_key>.pdf` (the DANFE), and `<access_key>-cancelamento.xml`, and `notas/recebidas/<access_key or id>.xml` and `.pdf`; it reads a removed company | `data_export`, through its `CompanyDataSource` port |

## Events

**Publishes**

| Event | When | Payload | Consumed by |
|---|---|---|---|
| `CertificateExpiryDetected` | `alert_expiring_certificates`, once per certificate and threshold | `company_id`, `company_name`, `expires_at`, `days_left` (see Certificate expiry warning) | `notification` (warns the owners) |

**Consumes**

| Event | Source module | What it does |
|---|---|---|
| `CompanyPurged` | `party` | purges all of the company's fiscal data, notes included: they went to the owner in the company's data export first (see `crates/data_export/CLAUDE.md`) |

## Tables

All tables live in the `fiscal` schema (see Migrations in `backend/CLAUDE.md`) and follow Table design in `backend/CLAUDE.md`.

| Table | Description |
|---|---|
| `fiscal.profiles` | one row per company; `trade_name` is the only nullable column; `ibs_cbs_regular` `BOOLEAN NOT NULL DEFAULT false` |
| `fiscal.ibs_cbs_rates` | primary key `(company_id, valid_from)` |
| `fiscal.simples_rates` | primary key `(company_id, period)` |
| `fiscal.certificates` | the certificate of each profile that has one, 1:1 (primary key `company_id`): the encrypted file and password, the owner, the expiry, and `last_warned_days` (`SMALLINT`, its only nullable column) |
| `fiscal.product_taxes` | primary key `(company_id, product_id)` |
| `fiscal.customer_tax_profiles` | the companies' customer tax profiles; unique `(company_id, name)` among those not removed, and `(company_id, system_key)` where `system_key` is set |
| `fiscal.partner_tax_profiles` | primary key `(company_id, partner_id)` |
| `fiscal.tax_rules` | unique `(company_id, name)` among those not removed; unique `(company_id, operation, profile_id, destination, ncm)` among those not removed, with `NULLS NOT DISTINCT` |
| `fiscal.invoices` | the fields every note has; unique `(company_id, access_key)` among those not removed; unique `(company_id, series, number)` for `issued` |
| `fiscal.invoice_operations` | the operation of each invoice linked to one, 1:1 (primary key `invoice_id`): `operation` and `operation_id`; index on `(operation, operation_id)` |
| `fiscal.issued_invoices` | the issue data of each issued note, 1:1 (primary key `invoice_id`): `status`, `environment`, `tax_rule_id` |
| `fiscal.sefaz_answers` | every answer SEFAZ gave about an issued note, in order; primary key `(invoice_id, answered_at)`; `reference` is the only nullable column |
| `fiscal.invoice_cancellations` | the cancellation of each canceled note, 1:1 (primary key `invoice_id`) |
| `fiscal.invoice_files` | the files of each invoice (`BYTEA`), with content type, size, and SHA-256; primary key `(invoice_id, kind)`; `kind` is `signed_xml`, `authorized_xml`, `danfe`, `cancellation_xml`, `received_xml`, or `received_pdf` |
| `fiscal.inbox` | events already processed (see Events in `backend/CLAUDE.md`) |

## Pending (do not implement until defined)

Every question for the accountant in this list (items 1 to 8, with #26 T8, #32 N14, and the accountant items of block L), and the new ones of the rules review of 2026-11-23 (warehouse notes, transfers between companies of the same owner, the presumed credit, what to do when the IBS/CBS calculation is unavailable, the Funrural of #31), are gathered in plain Portuguese in `docs/product/perguntas-para-o-contador.md` (at the repository root); the answers come back to the Product Owner, who writes them here.

1. **Tax data:** the exact fields of `TaxRule.taxes` (including CST for the normal regime and CSOSN for Simples Nacional) and their values for each profile and operation (CFOP, ICMS on corn including deferral, PIS, COFINS, and the IBS/CBS CST and `cClassTrib`), defined with the accountant during the homologation tests. IBS and CBS rates are not rule data (see IBS and CBS calculation). The rest of the tax rules is decided (see Choosing a note's tax rule).
2. **More notes:** decided: in scope. The correction letter (CC-e), voiding unused numbers (inutilização), contingency, the return of stored grain on a withdrawal, and transfers between companies of different owners are features to specify, in `docs/product/backlog.md` (at the repository root); their CFOPs and taxes depend on the accountant. For the return of stored grain, also ask the accountant (#32 N14, decided 2026-11-23 to go with T1 and T8): a producer may now withdraw more grain than he deposited (`crates/inventory/CLAUDE.md`, Stock and owners); does the excess need a note of its own at withdrawal time (a sale, or a remessa to be returned later), since it is not a return of deposited goods?
3. **Note of a sale a fixar:** the grain of a sale under a `ToBeFixed` sale contract leaves before its price is fixed, but a note is issued only for a `Priced` sale. How that note is issued (e.g., at an estimated price, then a complementary note once fixed) is defined with the accountant.
4. **Simples Nacional calculation** (`Mei`, the regular IBS/CBS option, and the month's rate line with the Fator R and the revenue inside it decided 2026-11-22, T5 to T7: see IBS and CBS calculation): still open, with the accountant: whether `SimplesExcess` goes to the Simples calculator with `impedimentoSublimite` (study §11); where the Simples activity code (`cAtivSN`, from which the calculator derives the annex) comes from (the study proposes `TaxRule.taxes`, with Pending 1); and whether a Simples company's NF-e carries IBS/CBS values already in 2026 or only from 2027 (#26 T8).
5. **Place of the operation, and the rates of other places:** which UF and municipality the calculation uses for a sale (the issuer's or the recipient's address), defined with the accountant. One `IbsCbsRates` table per company (one row per date) works only if the place is the seller's; if it is the recipient's, the rates of other states and municipalities are needed, which that table doesn't hold. (The permission to type the rates was decided 2026-11-22, block L: see This module's permissions.)
6. **When the calculation fails** (refusal, no online fallback, and the texts of `tax_calculation_refused`, `tax_calculator_unavailable`, `simples_rates_missing`, `mei_not_supported`, and `ibs_cbs_rates_missing` decided 2026-11-22, T4, T9, and block L, and the refusal of a rule without IBS/CBS classification, `tax_rule_without_ibs_cbs`: see IBS and CBS calculation): still open: the pt-BR message of `tax_rule_without_ibs_cbs` (proposed, not approved: "A regra fiscal {regra} não tem a classificação de IBS/CBS. Complete-a com o seu contador."); and whether the note stores the calculator's version and result.
7. **The producer's note for grain bought a fixar** (decided 2026-11-22, #29 F9: defined later with the accountant; doesn't block `finance`): under a purchase contract a fixar the grain is delivered (a `Pending` purchase) before it is priced by one or more fixations. When the producer issues his note (at delivery with an estimated value and a complementary note at each fixation, one note per fixation, or one at the end), whether a kept note links to the purchase or to the fixation, and what the warning of a note from another CPF/CNPJ (#28 AC-17) compares when a fixation names another establishment than the delivery. Until then a note is kept and linked as today (see Keeping a note issued elsewhere). The sale-side mirror is item 3.
8. **Service notes (#26 T1), with the accountant:** whether the companies charge storage (the withdrawal fee) with an NFS-e. If they will, IBS/CBS on services and the DANFSe generator come in (#26 slice E, with the storage fee); until then the module issues no NFS-e.
