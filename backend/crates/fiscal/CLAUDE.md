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
| Certificado digital A1 | the profile's certificate |
| Homologação / produção | `NfeEnvironment::Homologation` / `Production` |
| Nota rejeitada / denegada | `IssueStatus::Rejected` / `Denied` |

## Issuing engine

- The usecases build an `NfeDocument`, this module's own struct (emitter, recipient, items, taxes, transport, payment, and additional information), and hand it to the `NfeGateway` trait (see Gateways in `backend/CLAUDE.md`). No type of the `fiscal` crate appears outside `infra/gateways/`.
- `NfeGateway`:
  - `validate(document)`: whether the engine can build the note, checked before a number is taken (`nfe_data_pending` while the accountant's data is pending, `nfe_not_buildable` otherwise). It also refuses any text over its NF-e limit, never cutting legal data: the names and address fields of the emitter, the recipient, and the carrier (and the carrier's `xEnder`, street and number), and the natureza da operação, 60 characters; the product's name (`xProd`) 120; its unit 6; the additional information (`infCpl`, the rule's text plus the user's) 5,000. The message says which text and its limit (e.g., "O nome do cliente passa de 60 caracteres, o limite da NF-e. Corrija antes de emitir a nota."). Any other failure of the engine answers "Não foi possível montar a nota com estes dados.", and the engine's detail goes only to the log, without values (only the kind of error and, when there is one, the tag's name);
  - `sign(certificate, environment, document)`: the signed XML and its access key;
  - `transmit(certificate, environment, signed_xml)`: `Authorized` (protocol and the authorized XML, `nfeProc`), `Rejected` (code and message), `Denied` (code and message), or `Processing` (receipt);
  - `query(certificate, environment, access_key, signed_xml)`: the same results, for a note left processing, or "unknown" when SEFAZ doesn't have the note (cStat 217), which is then transmitted again;
  - `cancel(certificate, environment, issuer_document, access_key, protocol, reason)`: `Canceled` (protocol and the event's XML) or `Rejected`;
  - `danfe(authorized_xml)`: the DANFE in PDF.
- SEFAZ answers that mean the service is unavailable (cStat 108, 109, 656, 999) are gateway failures, never a rejection: the note stays `Processing`.
- An authorization (cStat 100 or 150) without its protocol (`nProt`), or whose authorized XML (`nfeProc`) can't be assembled, is never taken as `Authorized`: it is treated as not answered yet, so the note stays `Processing` and the check queries it again.
- The implementation, built by `app`, is `FiscalCrateGateway`, with the fiscal-rs crates, a Rust port of sped-nfe: `fiscal-core` builds the XML (with IBS and CBS), `fiscal-crypto` opens the A1 certificate and signs the XML, and `fiscal-sefaz` gives SEFAZ's URLs, request builders, and response parsers. The `fiscal` package that re-exports them can't be used: its name is this crate's, and depending on it makes `cargo ... -p fiscal` ambiguous.
- The SEFAZ client is this gateway's own: `reqwest` (rustls with ring), with the company's A1 certificate as the client identity and SEFAZ's server verified against the ICP-Brasil root certificates, never accepting an invalid certificate. An answer over 10 MB, or not in UTF-8, is a gateway failure: it is read in chunks and dropped past the limit. `fiscal-sefaz`'s own client (its `client` feature, turned off) accepts any server certificate, which would let a man in the middle read the notes and fake SEFAZ's answers. Its SOAP envelope builder is private, so this gateway builds the envelope itself.
- The ICP-Brasil certificates the client trusts are the PEM files in `certs/icp-brasil/`, embedded at build time; no system or webpki root is used, and the gateway refuses to start without them. How to add or update them is in that folder's `README.md`.
- It doesn't make the DANFE, so this gateway renders it with `krilla`, following the official DANFE layout (portrait, with the barcode of the access key in Code 128-C), with a stroke font of its own (capitals, accents folded), so no font file is needed. There is no other engine.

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
| address | `Address` (shared_kernel) | required |
| environment | `NfeEnvironment` | starts as `Homologation` |
| series | `i32` | default 1 |
| next_number | `i64` | the next note's number in the series; starts at 1, or after the last note issued elsewhere |
| certificate | `Option<Certificate>` | the A1 certificate, once uploaded: the `.pfx` file and its password, encrypted, the `owner` (the name in it), `expires_at`, and `last_warned_days` (see Certificate and Certificate expiry warning) |
| updated_at | `DateTime<Utc>` | |

### Certificate

- Uploaded as a `.pfx` file with its password (`multipart/form-data`, axum's `Multipart`). It must open with the password, belong to the root of the company's document (the kernel's `Document::root()`: the whole CPF, or the first 8 characters of the CNPJ), and not be expired (`DomainError::Invalid` otherwise).
- The password has at most 256 characters: a longer one is refused before the file is opened (`invalid` on `password`, "A senha do certificado pode ter no máximo 256 caracteres."), since every key derivation hashes the whole password.
- The file and the password are stored encrypted with AES-256-GCM, with the key in `CERTIFICATE_KEY` (see `app/CLAUDE.md`): the only credential kept in the database. They are decrypted only to call the gateway, and never go to a response, a log, an audit record, an event, or the company's data export (which carries only the certificate's owner and expiry).
- Each sealed value is a format version byte (2), a key id byte (1, the current `CERTIFICATE_KEY`; it lets a later key rotation tell the keys apart), the 12-byte nonce, and the ciphertext. Its associated data binds it to the company's id and to its field (`pfx` or `password`), so a value moved to another company or swapped with the other field doesn't open.
- The upload's `file` part is read only up to 64 KB plus one byte, and the route takes a body of at most 128 KB, so a large upload is never buffered.
- Every opening of a `.pfx` (the upload, signing a note or an event, and the SEFAZ client's identity) first reads its PKCS#12 iteration counts, before deriving any key, following the path fiscal-crypto's parser takes through the file: the MAC's (`MacData`), each encrypted section's (PBE with SHA-1 and RC2-40 or 3DES, or PBES2 with PBKDF2), and each shrouded key bag's. A count above 1,000,000, a count wider than four bytes, or counts adding up to more than 3,000,000 refuse the file (`invalid` on `file`, "O arquivo não traz um certificado digital válido."; a gateway failure when signing or calling SEFAZ). The limits also hold for a certificate already stored: one over them stops signing until a new certificate is uploaded; none is expected. Real A1 certificates use about 2,048 to 10,000, sometimes up to 600,000.
- What a derivation costs is its count times the blocks of output it makes, so every output length is bounded too. The MAC derives as many bytes as its digest has, so its algorithm must be SHA-1 with a 20-byte digest or SHA-256 with a 32-byte one; any other algorithm or length refuses the file the same way (`invalid` on `file`). The other lengths are fixed by the scheme, never read from the file: PBE's key (5 bytes for RC2-40, 24 for 3DES) and 8-byte IV, and PBES2's key (32 bytes for AES-256-CBC, 16 otherwise; the `keyLength` in the file is ignored, as fiscal-crypto does).
- A key bag inside an encrypted section is reached only by decrypting that section, whose count was checked first, with the algorithms and crates fiscal-crypto uses (`pkcs12`'s KDF, and `pbkdf2` with SHA-1 or SHA-256). Certificate bags are read along the same path fiscal-crypto takes. A structure this reading doesn't follow is refused as a file that doesn't open (`invalid` on `password`, "Não foi possível abrir o certificado. Confira o arquivo (.pfx) e a senha."), never handed to fiscal-crypto unchecked. So is a MAC count the `pkcs12` parser can't hold (2^31 or more, or wider than four bytes): the file doesn't parse, like any malformed file, and nothing is derived.
- fiscal-crypto's parser can panic on some malformed files (e.g., a length of nine bytes, which overflows). Opening catches the panic and answers as for a file that doesn't open (`invalid` on `password` at upload; a gateway failure when signing or calling SEFAZ), logging only that fiscal-crypto panicked.
- Uploads and the other openings take their turns from separate pools, so uploads never hold up signing or SEFAZ: in the whole process, at most 1 upload opens at a time, and at most 2 other openings (signing a note or an event, and the SEFAZ client's identity) run at once, each off the runtime. An upload that finds another upload opening doesn't wait: it is refused at once, never opens, and doesn't blame the file (`invalid` on `file`, "O sistema está ocupado agora. Tente enviar o certificado de novo em alguns instantes."). An upload that gets its turn opens within a 10-second limit; an opening that passes it refuses the upload (`invalid` on `file`, "O certificado demorou demais para abrir. Exporte o arquivo (.pfx) de novo e envie-o.") and finishes on its own, keeping the upload turn until then. Signing a note or an event and the SEFAZ client wait, without holding a blocking thread, at most 30 seconds for one of their 2 turns, which uploads never take; past it, the call is a gateway failure (502 `gateway_error`), logged as the certificate openings being busy, never blamed on the certificate, and the opening doesn't run.
- In memory, the uploaded or decrypted file and password and the private key's PEM are held in `zeroize::Zeroizing`, so they are wiped when dropped: the upload's file and password in the handler (the file read into a buffer allocated once at 64 KB plus one byte, so it never moves and leaves no copy behind; both wiped on every early error), in `SetCertificateUseCase`, and in the reader; `CertificateSecret`; the plaintext the cipher seals; the sections and keys the iteration check decrypts; the opened key; and the PEM given to the SEFAZ client's identity. The copies the libraries make can't be wiped from this module: fiscal-crypto's while opening (the decrypted PKCS#8 key and its base64 text) and inside `sign_xml` and `sign_event_xml` (the PEM decoded again; the `rsa` key itself wipes on drop), reqwest's `Identity` and rustls's client configuration (for the client's lifetime), and, of the upload, only axum's, hyper's, and multer's (axum's multipart parser) own buffers of the request body.
- `rsa` 0.9 (through fiscal-crypto) has the advisory RUSTSEC-2023-0071 (Marvin: the timing of private-key operations can leak the key), with no fixed release. Accepted as known: the key only signs XML inside the process, and measuring that timing remotely is impractical behind SEFAZ's latency and the `invoice:create` permission.
- The profile's `get` shows only the certificate's `owner` and `expires_at`.
- The owners are warned before it expires (see Certificate expiry warning).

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
| taxes | `serde_json::Value` (`JSONB`) | the CST or CSOSN and the rates of ICMS (including deferral), PIS, COFINS, IBS, and CBS, and the IBS/CBS classification; its exact shape is set with the accountant (see Pending) |
| additional_info | `Option<String>` | the legal text the note must carry; up to 5,000 characters, the NF-e's limit for `infCpl` |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove` |

- One rule per scope (`operation`, `profile_id`, `destination`, `ncm`) among the rules not removed; another one is `RepositoryError::Conflict`.
- Tax values are always data from the accountant: never invent a CFOP, a CST, or a rate in code, and never create a rule with values on the company's behalf.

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
- Its audit records mark as personal fields the issuer's document and name, the recipient's document, and, as free text that can hold personal data, the user's `additional_info` (`/issue/additional_info`) and the cancellation reason (`/issue/cancellation/reason`).

### IssueData

What only an issued note has. Exists only inside an `Invoice`.

| Field | Type | Rules |
|---|---|---|
| status | `IssueStatus` | the current status |
| environment | `NfeEnvironment` | where it was sent; a retry and the 5-minute check build the note again in this environment, with the recipient's name of this environment (see Homologation first), whatever the profile's environment is now |
| tax_rule_id | `Uuid` | the rule used |
| processing_since | `DateTime<Utc>` | when it last became `Processing` (issued or sent again), for the 5-minute check |
| answers | `Vec<SefazAnswer>` | every answer SEFAZ gave, in order: the `step` (`Transmission`, `Query`, or `Cancellation`), the `result` (an `IssueStatus`), the `code` (cStat) and the `message` (xMotivo), the `reference` it gave, if any (the authorization or cancellation protocol, or the receipt of a note still processing), and `answered_at`. The latest one holds the current protocol, receipt, or rejection |
| cancellation | `Option<Cancellation>` | once canceled: the `reason` (15 to 255 characters), the `protocol`, and `canceled_at` |
| additional_info | `Option<String>` | the user's text (up to 5,000 characters), kept so a note signed again carries it: the check uses it, and a retry uses it unless the request brings a new text, which replaces it |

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
- Before any parse, the XML's nesting is measured with a linear scan of its bytes: deeper than 64 levels (an NF-e or a CT-e is about 20 deep), a document type declaration, or markup left open is refused as `invalid` on `xml`, because a deep XML would overflow the parser's stack and abort the whole process. The DANFE checks the stored authorized XML the same way before reading it.

## Choosing a note's tax rule

The user never picks a rule: the note's rule is chosen from the recipient and the operation.

1. **Operation:** `Sale`, for a sale.
2. **Recipient's profile:** the partner's `PartnerTaxProfile`, when there is one. Otherwise it is derived from the partner's data (`PartnerDirectory`): a CPF with a numeric state registration is `RuralProducer`; a CNPJ with a numeric state registration is `Taxpayer`; no state registration, or `ISENTO`, is `NonTaxpayer`. The derived profile is the company's profile with that `system_key`.
3. **Destination:** `InState` when the recipient's address is in the issuer's state, `OutOfState` otherwise.
4. **Rule:** the rule of that operation, profile, and destination with the product's NCM; without one, the rule of that scope with no NCM. With neither, `DomainError::Rule` with code `tax_rule_missing`: "Não há regra fiscal para {operação} a {perfil} {dentro do estado / fora do estado}. Cadastre-a com o seu contador.".

The note's `indIEDest` comes from the recipient's state registration, not from the profile: a numeric one is 1 (contribuinte), `ISENTO` is 2, none is 9.

## Issuing a note for a sale

`IssueInvoiceUseCase` receives a `finance` sale:

1. Checks: the profile is complete, with a valid certificate (`fiscal_profile_incomplete`); the sale exists and is `Priced` (`FinanceDirectory`); it has no issued note `Processing` or `Authorized` (`sale_already_invoiced`); the buyer has a name, a document, and an address, plus a state registration if he has one (`PartnerDirectory`, `recipient_incomplete`); the product has a `ProductTax` (`product_without_ncm`); and there is a rule for it (see Choosing a note's tax rule, `tax_rule_missing`).
2. Builds the `NfeDocument`:
   - emitter: the profile, with the company's document (CNPJ or CPF);
   - recipient: the buyer, with `indIEDest`;
   - one item per sale item: the product's name, NCM, and unit; the rule's CFOP; the quantity in kg; the unit price, the price per saca divided by 60; the item's value; the rule's taxes;
   - transport: when the sale has a freight, `modFrete` by its terms (`Cif`: by the issuer, `Fob`: by the recipient) and the carrier; otherwise, no freight. The ticket's plates (`TicketDirectory`) are read but left out of the XML for now (see Pending);
   - payment: the installments of the sale's receivable;
   - additional information: the rule's text plus the user's (each up to 5,000 characters, and together within the NF-e's 5,000).
3. In one transaction, takes the series' next number (`UPDATE ... SET next_number = next_number + 1 WHERE next_number = <the number read>`, tried again up to 3 times when another note took it) and saves the invoice as `Processing`, with the rule used, the environment the note was built for, and the user's text. Right after the numbering `UPDATE`, which serializes a company's notes, it checks again that the sale has no note `Processing` or `Authorized` (`sale_already_invoiced`, with the number given back); a partial unique index on the sale of the notes `Processing` or `Authorized` guards the same rule in the database, also for a retry.
4. Signs it (`sign`) and saves the signed XML and the access key; then transmits it (`transmit`), saves SEFAZ's answer in its `answers`, and sets its status: `Authorized` (also saving the authorized XML and the DANFE from `danfe`), `Rejected`, `Denied`, or still `Processing` (the answer's reference is the receipt). The SEFAZ calls are never inside a database transaction.

- A `Rejected` note can be sent again after the data is fixed, with the same number (`RetryInvoiceUseCase`), choosing its rule again. A `Denied` note keeps its number and can't be sent again.
- Every 5 minutes, `app` runs `CheckProcessingInvoicesUseCase`, which resolves the notes `Processing` for more than 3 minutes: with a signed XML, through `query`; without one, by signing and transmitting again. The wait is longer than a request's SEFAZ task usually runs (about 150 seconds, see below); a task that outlives it anyway is protected by the save's check of the status (see the last point of this section): of the task and the check, the one that saves second gets a conflict and writes nothing.
- `CancelInvoiceUseCase` cancels an `Authorized` note with a reason, through `cancel`, saving the answer and, when accepted, the `cancellation` and the event's XML. If SEFAZ refuses (e.g., past the deadline), the note stays `Authorized` with the refusal in its `answers`, and the usecase returns `DomainError::Rule` with code `cancel_rejected` and SEFAZ's message.
- The SEFAZ calls of a request and the saves of their answers run in a task of their own (`tokio::spawn`), which the request awaits: when the request ends first (`app`'s timeout, or the client going away), the task goes on, so what SEFAZ answered is saved even if the request has ended, with its files and its audit record, and the note shows it on the next read. Cancel runs `cancel` and its save this way; issue and retry run everything from signing on (sign, save the signed XML, transmit, and save the answer), which can take about 150 seconds. The issue's numbering and first save, and the retry's first save, happen before the task, in the request: a request that ends between that save and the task leaves the note `Processing` without a signed XML, which the check resolves by signing and sending it. A panic in the task, or the runtime shutting down while it runs, answers 500 `internal`.
- Saving an invoice compares its stored status with the one the change was made from: the save locks the invoice's row, then reads that status from `fiscal.issued_invoices` with a lock of its own, so a save that waited for another one sees the status that one left. When they differ, it answers `RepositoryError::Conflict` and writes nothing. So two retries at once send the note to SEFAZ once, and a refused cancellation (e.g., the second of two at once) never writes `authorized` over a note already `canceled`.

## Certificate expiry warning

- Every day, `app` runs `AlertExpiringCertificatesUseCase` (`System`). It reads the certificates of every company, the only read in this module not filtered by one company, and computes each one's `days_left`: the date of `expires_at` minus today, both in Brasília time. It reads only what it needs (the company, its name, `expires_at`, and `last_warned_days`), never the sealed file or password.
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

## Routes

- Profile (owner only): `GET /fiscal-profile` (404 until the first save), `PATCH /fiscal-profile` (the first save creates it with every required field), `POST /fiscal-profile/certificate` (`multipart/form-data`: `file`, the `.pfx` up to 64 KB, and `password`), `POST /fiscal-profile/environment` `{ environment }`. The profile carries the company's `document` and `document_kind` (`cnpj` or `cpf`), and of the certificate only `owner` and `expires_at`.
- `GET /product-taxes`, `GET /product-taxes/{product_id}`, and `PATCH /product-taxes/{product_id}` (creates or changes `ncm` and `unit`), each with `product_name`, `category`, and `subcategory` from `inventory`. The list has only the products with fiscal data, ordered by product id.
- The standard routes for `/tax-profiles` and `/tax-rules`, without purge. A rule carries its `profile_name`.
- `GET /partner-tax-profiles` (the partners with a profile set, ordered by partner id; filter `profile_id`), `GET /partner-tax-profiles/{partner_id}` (the set or the derived profile, with `source` `set` or `derived`), and `PATCH /partner-tax-profiles/{partner_id}` `{ profile_id }` (`null` goes back to the derived one). Each carries `partner_name`, `partner_document`, `state_registration`, `profile_name`, and the `derived_profile_id` and `derived_profile_name`.
- Invoices: `POST /invoices` (attach, `multipart/form-data`: `xml`, `pdf`, and the typed fields `kind`, `access_key`, `number`, `series`, `issuer_name`, `issuer_document`, `recipient_document`, `issued_on`, `total`, `operation`, `operation_id`), `POST /invoices/issue` `{ sale_id, additional_info }` (201, synchronous: signed and sent in the request), `POST /invoices/{id}/retry` (optional `{ additional_info }`), `POST /invoices/{id}/cancel` `{ reason }`, `GET /invoices/{id}/xml` and `/pdf` (the file named after the access key; a DANFE missing is rendered from the authorized XML), and the standard get, list (newest first; `from` and `to` on `issued_on`), update, remove, and purge. A note carries the `recipient_name` (the buyer, for an issued note), `issue.tax_rule_name`, and its `files` (kind, content type, size).
- `PATCH` bodies carry only the fields that change; an unknown field answers 400 `bad_request`. Names are trimmed and refused with a control character or past 200 characters; the names on the note (`legal_name`, `trade_name`, `nature`) have the NF-e's 60, and `additional_info` (the rule's and the user's) the NF-e's 5,000.
- The retry's body is read with `ApiJson` like the other routes; an empty body is a retry without a new text.
- An unknown multipart part, or a body that is not multipart, answers 400 `bad_request`.
- The multipart routes check who is calling before reading any of the body: `POST /invoices` needs `invoice:create`, and `POST /fiscal-profile/certificate` the owner. A caller without it gets 403 `forbidden` at once, so an upload never holds a request open for a caller who can't send it.
- `app` limits `POST /fiscal-profile/certificate` to 5 per user in 10 minutes, since opening each file costs CPU: above that, 429 `too_many_requests` ("Muitas tentativas. Tente novamente mais tarde.").

## Errors

The codes this module answers besides the kernel's (see Errors in `backend/CLAUDE.md`):

| Code | Status | Message | When |
|---|---|---|---|
| `fiscal_profile_incomplete` | 422 | Para emitir notas, complete o perfil fiscal e envie um certificado digital válido. | issue, retry, or cancel without a profile or a valid certificate; production without a valid certificate |
| `next_number_locked` | 422 | O próximo número é controlado pelo sistema depois da primeira nota emitida. | profile `update` changing `next_number` after the first issued note |
| `series_exhausted` | 422 | A série chegou ao último número. Mude a série no perfil fiscal. | issue when the series is at 999999999 |
| `tax_profile_name_in_use` | 409 | Já existe um perfil fiscal com este nome nesta companhia. | tax profile `register` or `update` |
| `system_tax_profile` | 422 | Este perfil é do sistema: pode ser renomeado, mas não removido. | tax profile `remove` of a system profile |
| `tax_profile_in_use` | 422 | Este perfil é usado por uma regra fiscal ou por um parceiro e não pode ser removido. | tax profile `remove` |
| `tax_rule_name_in_use` | 409 | Já existe uma regra fiscal com este nome nesta companhia. | tax rule `register` or `update` |
| `tax_rule_scope_in_use` | 409 | Já existe uma regra fiscal para esta operação, perfil, destino e NCM. Altere a que existe. | tax rule `register` or `update` onto the scope of another rule |
| `tax_rule_missing` | 422 | see Choosing a note's tax rule | issue or retry |
| `sale_not_priced` | 422 | A nota só é emitida para uma venda com todo o preço definido. Esta venda está {sem preço / cancelada / estornada / com preço parcial}. | issue or retry of a sale not `priced` or not fully priced |
| `sale_already_invoiced` | 422 | Esta venda já tem uma nota emitida em processamento ou autorizada. | issue, or retry while another note of the sale is processing or authorized |
| `recipient_incomplete` | 422 | O cadastro do cliente está incompleto: {o que falta}. Complete-o antes de emitir a nota. | no buyer, no address, or a state registration neither numeric nor ISENTO |
| `product_without_ncm` | 422 | O produto da venda não tem NCM. Informe os dados fiscais do produto. | issue or retry |
| `nfe_data_pending` | 422 | Os impostos da regra fiscal (...) e o meio de pagamento das parcelas ainda não foram definidos com o contador. A nota não pode ser montada. | issue or retry while Pending 1 is open; no number is taken |
| `nfe_not_buildable` | 422 | a text over its NF-e limit: which one and the limit (see Issuing engine); the MEI regime: O motor de NF-e ainda não emite pelo regime MEI (CRT 4).; anything else the engine can't build: Não foi possível montar a nota com estes dados. | issue or retry |
| `invoice_not_rejected` | 422 | Só uma nota rejeitada pela SEFAZ pode ser enviada de novo. Uma nota denegada mantém o número e não é reenviada. | retry |
| `invoice_not_authorized` | 422 | Só uma nota autorizada pela SEFAZ pode ser cancelada. | cancel |
| `cancel_rejected` | 422 | SEFAZ's message | cancel refused by SEFAZ |
| `invoice_issued` | 422 | Uma nota emitida não muda nem é removida. Para desfazê-la, cancele-a. | update, remove, or purge of an issued note |
| `invoice_read_from_xml` | 422 | Os dados desta nota vieram do XML e não mudam. Para trocar, remova a nota e anexe de novo. | update of the typed fields of a note with an XML |

A sale, product, partner, profile, rule, operation, or note that doesn't exist in the company answers 404 `not_found`. A repeated access key on attach answers the kernel's 409 `conflict`.

## Ports

Reads this module needs from other modules (see Queries between modules in `backend/CLAUDE.md`).

| Port | Methods | `app` implements it with |
|---|---|---|
| `FinanceDirectory` | `sales(company_id, ids)`: the sale's buyer, product, quantity, items, value, date, ticket, freight, receivable installments, `status` (as `finance` stores it: `pending`, `priced`, `canceled`, or `reverted`), and `fully_priced`; a note is issued only for a sale `priced` and fully priced (`sale_not_priced`); `operation_ids(company_id, kind, ids)`: which purchases, sales, input purchases, or freights exist | `finance::find_sales` and `finance::find_operation_ids` |
| `PartnerDirectory` | `details(company_id, ids)`: name, document, state registration, and address | `party::find_partner_details` |
| `CompanyDirectory` | `documents(ids)`: the companies' documents | `party::find_companies` |
| `ProductCatalog` | `find(company_id, ids)`: name, unit, and category | `inventory::find_products` |
| `TicketDirectory` | `find(company_id, ids)`: the plates | `weighing::find_tickets` |

## Public queries

| Query | Returns | Used by |
|---|---|---|
| `export_company_page(company_id, page)` | one page of the company's files for its data export, in `fiscal/`, and whether more pages follow (see Data export): `perfil_fiscal.csv` (of the certificate only its owner and expiry, never the file or the password), `perfis_fiscais_de_clientes.csv`, `perfis_fiscais_dos_parceiros.csv`, `regras_fiscais.csv`, `dados_fiscais_dos_produtos.csv`, `notas.csv`, `respostas_da_sefaz.csv`, in the format of `crates/data_export/CLAUDE.md`; and every note's files as stored: `notas/emitidas/<access_key>.xml` (the authorized XML), `<access_key>.pdf` (the DANFE, rendered when it was never stored), and `<access_key>-cancelamento.xml`, and `notas/recebidas/<access_key or id>.xml` and `.pdf`; it reads a removed company | `data_export`, through its `CompanyDataSource` port |

### Data export

- **Pages.** Page 1 holds the seven CSV files, read in one `REPEATABLE READ` snapshot, and says more follow when the company has any note. Each page after it holds the files of the next notes, in the order of `created_at, id`, read in a snapshot of its own; the last page says no more follow, and a page past the end is empty. Page 0 doesn't exist (`RepositoryError::Unexpected`).
- **Size of a page.** Each note weighs the size of its received files (XML and PDF), and at least 400 KB; an issued note always weighs 400 KB, whatever its files, because they are added after it is issued and they are small (the XML, the DANFE, and the cancellation). A note goes to the page of the notes' weight before it, divided by 20 MB. So a page holds at most 50 notes, and the received files of a page add up to at most 20 MB plus one note's files (at most 6 MiB: a 1 MiB XML and a 5 MiB PDF); a company's notes never sit in memory at once.
- **The edge between pages.** A note's page depends only on the notes before it, and their weights never change once they exist: a received note's files are kept as attached, and an issued note's weight is fixed. So a note authorized or canceled between two pages moves no edge: its files appear if its page was not read yet, and not otherwise (`notas.csv`, on page 1, has the state of page 1's snapshot). A note added during the export goes to the end, and appears if the last page was not read yet. Only two things move an edge: purging a received note during the export (the notes after it may move to the page already read, and are then left out), and a note whose `created_at` is earlier than a note already exported but which is saved after it (a request that takes long); both need someone acting on the company while it is exported. A file repeated by such a move fails the build, which `data_export` tries again from page 1.
- **File names.** An issued note's files go by its access key. A received note's files go by its access key, or by its id when it has none or when it was removed, because a note removed and attached again keeps the same key and their files would share a name. The signed XML is not exported. Files go as stored, except the DANFE: a note with an authorized XML whose DANFE was never stored gets it rendered from that XML for the export (off the runtime, as the download does), so every authorized note has its PDF; it counts in the note's fixed weight. An authorized XML the renderer can't read gives no PDF and the export goes on; the log gets only the note's id and a fixed error kind (`danfe_render_failed`), never the renderer's message, which can quote the XML.
- **The CSV files.** Each row keeps its id and the ids it points to; removed records are exported with their `Removido em` or `Removida em`; enum values in pt-BR as the screens show them (`Emitida`, `Recebida`; `NF-e (modelo 55)`, `CT-e`, `Outra`; `Processando`, `Autorizada`, `Rejeitada`, `Denegada`, `Cancelada`; `Homologação`, `Produção`; `Envio`, `Consulta`, `Cancelamento`; `Venda`, `Compra de grão`, `Compra de insumos`, `Frete`; `Dentro do estado`, `Fora do estado`; `Simples Nacional`, `Simples Nacional, excesso de sublimite`, `Regime normal`, `MEI`; the three system profiles by their names). A rule's taxes go as their JSON text. `perfil_fiscal.csv` has, of the certificate, only its owner (`Titular do certificado`) and expiry (`Certificado vence em`), empty without one; never the file or the password.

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
| `fiscal.profiles` | one row per company, with the address in its columns; `trade_name` and the address's `complement` are its only nullable columns |
| `fiscal.certificates` | the certificate of each profile that has one, 1:1 (primary key `company_id`): the encrypted file and password, the owner, the expiry, and `last_warned_days` (`SMALLINT`, its only nullable column) |
| `fiscal.product_taxes` | primary key `(company_id, product_id)` |
| `fiscal.customer_tax_profiles` | the companies' customer tax profiles; unique `(company_id, name)` among those not removed, and `(company_id, system_key)` where `system_key` is set |
| `fiscal.partner_tax_profiles` | primary key `(company_id, partner_id)` |
| `fiscal.tax_rules` | unique `(company_id, name)` among those not removed; unique `(company_id, operation, profile_id, destination, ncm)` among those not removed, with `NULLS NOT DISTINCT` |
| `fiscal.invoices` | the fields every note has; unique `(company_id, access_key)` among those not removed; unique `(company_id, series, number)` for `issued` |
| `fiscal.invoice_operations` | the operation of each invoice linked to one, 1:1 (primary key `invoice_id`): `operation` and `operation_id`; index on `(operation, operation_id)` |
| `fiscal.issued_invoices` | the issue data of each issued note, 1:1 (primary key `invoice_id`): `sale_id` (the note's sale, also in `invoice_operations`, kept here for the index below), `status`, `environment`, `tax_rule_id`, `processing_since`, and `additional_info` (the user's text, its only nullable column); unique `sale_id` among the notes `processing` or `authorized` |
| `fiscal.sefaz_answers` | every answer SEFAZ gave about an issued note, in order; primary key `(invoice_id, answered_at)`; `reference` is the only nullable column |
| `fiscal.invoice_cancellations` | the cancellation of each canceled note, 1:1 (primary key `invoice_id`) |
| `fiscal.invoice_files` | the files of each invoice (`BYTEA`), with content type, size, and SHA-256; primary key `(invoice_id, kind)`; `kind` is `signed_xml`, `authorized_xml`, `danfe`, `cancellation_xml`, `received_xml`, or `received_pdf` |
| `fiscal.inbox` | events already processed (see Events in `backend/CLAUDE.md`) |

## Pending (do not implement until defined)

1. **Tax data:** the exact fields of `TaxRule.taxes` (including CST for the normal regime and CSOSN for Simples Nacional) and their values for each profile and operation (CFOP, ICMS on corn including deferral, PIS, COFINS, IBS, and CBS), defined with the accountant during the homologation tests. The rest of the tax rules is decided (see Choosing a note's tax rule).
2. **More notes:** decided: in scope. The correction letter (CC-e), voiding unused numbers (inutilização), contingency, the return of stored grain on a withdrawal, and transfers between companies of different owners are features to specify, in `docs/product/backlog.md` (at the repository root); their CFOPs and taxes depend on the accountant.
3. **Note of a sale a fixar:** the grain of a sale under a `ToBeFixed` sale contract leaves before its price is fixed, but a note is issued only for a `Priced` sale. How that note is issued (e.g., at an estimated price, then a complementary note once fixed) is defined with the accountant.
4. **Plates on the note:** the ticket's plates go on the note's transport (`veicTransp`, with the vehicle's UF) only once the source of the vehicle's UF is defined with the user; until then they are left out of the XML.
5. **A cancellation whose answer was lost:** when SEFAZ accepts a cancellation but its answer never reaches the gateway (the SEFAZ client's own 90-second timeout fires after SEFAZ accepted it), the note stays `Authorized`, without the event's XML (`procEventoNFe`) or an audit record, and a new cancellation gets SEFAZ's duplicate-event refusal. Follow-up: reconcile a cancellation whose answer was lost, through the protocol query (consulta), from a "cancellation requested" mark.
