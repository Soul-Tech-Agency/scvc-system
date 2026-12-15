# fiscal: issuing an NF-e

## Issuing engine

- The usecases build an `NfeDocument`, this module's own struct (emitter, recipient, items, taxes, transport, payment, and additional information), and hand it to the `NfeGateway` trait (see Gateways in `backend/docs/gateways-and-audit.md`). No type of the `fiscal` crate appears outside `infra/gateways/`.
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

## Issuing a note for a sale

> Proposed, not built: the recipient chosen among the sale contract's buyers (`recipient_partner_id`), and the `SaleInvoiceChanged` event that moves the receivable to it: `docs/adr/0012-sale-contract-several-buyers.md` (at the repository root).

> Decided, not built (#121, 2026-12-01; `docs/adr/0037-sale-allocations.md` and `docs/product/features/sale-allocations.md` at the repository root): a sale split across several sale contracts still makes **one note per ticket** (revisitable after the accountant), with one item per price and the duplicatas of every receivable of the sale; the recipient must be a buyer of every contract the sale is allocated to.

> Decided, not built (#139, user 2026-12-14 (evening); `docs/product/features/contract-reconciliation.md` Part 3 at the repository root): the recipient is one of the buyer's **fiscal documents** (CPF/CNPJ, IE, address), **required** and chosen by the user; no document is a default. With exactly one, it is shown filled in the issue dialog and the assistant preview, for the user to see before confirming; with two or more nothing is filled and the issue is refused until one is chosen ("Escolha o CNPJ do comprador para esta nota."; the assistant asks the member). A document suggested by the ticket's alias is shown as a suggestion, never applied silently. On a split sale the document must be allowed on every contract of the sale. The recipient data (`indIEDest`, in or out of state) come from that document. A tax profile set by hand lives on the document when it depends on the establishment (IE, UF, contribuinte), on the partner otherwise; an existing one goes to the partner's single document created at the release. Imported notes match the counterpart to a document by full CNPJ (or CPF + IE); a CNPJ not registered with a known root is proposed as a new document of that partner, never a new partner. The note per part ("por sacas" / "por ticket", ADR 0041 A3) covers notes issued by the system only, for now. The system never issues an NF-e by itself: every note is a confirmed action of a user, or of a member through the assistant's preview (user, 2026-12-15, U-10). Until built, the rules below apply.

`IssueInvoiceUseCase` receives a `finance` sale:

1. Checks: the profile is complete, with a valid certificate (`fiscal_profile_incomplete`); the sale exists and is `Priced` (`FinanceDirectory`); it has no issued note `Processing` or `Authorized` (`sale_already_invoiced`); the buyer exists and has a CPF/CNPJ, then the freight's carrier, when the partner exists, has a CPF/CNPJ (see The CPF/CNPJ guardrail below); the buyer has an address, plus a state registration if he has one (`PartnerDirectory`, `recipient_incomplete`); the product has a `ProductTax` (`product_without_ncm`); and there is a rule for it (see Choosing a note's tax rule in `docs/tax-rules.md`, `tax_rule_missing`).
2. Builds the `NfeDocument`:
   - emitter: the profile, with the company's document (CNPJ or CPF);
   - recipient: the buyer, with `indIEDest`;
   - one item per sale item: the product's name, NCM, and unit; the rule's CFOP; the quantity in kg; the unit price, the price per saca divided by 60; the item's value; the rule's taxes;
   - transport: when the sale has a freight, `modFrete` by its terms (`Cif`: by the issuer, `Fob`: by the recipient) and the carrier; otherwise, no freight. The ticket's plates (`TicketDirectory`) are read but left out of the XML for now. **To change (user, 2026-11-27, not built, backlog #104):** the plates go in `veicTransp` with the vehicle's UF, which the user types when issuing; for each plate the system suggests the last UF used with that plate on a note of the company. A registry of vehicles may come later if typing becomes a burden. A plate left without a UF refuses the issue until it is filled (user, 2026-11-27, Phase 0 review, N-104 (a); rejected: leaving that plate out of the note); the refusal's text is for the spec to follow;
   - payment: the installments of the sale's receivable;
   - additional information: the rule's text plus the user's (each up to 5,000 characters, and together within the NF-e's 5,000).
3. In one transaction, takes the series' next number (`UPDATE ... SET next_number = next_number + 1 WHERE next_number = <the number read>`, tried again up to 3 times when another note took it) and saves the invoice as `Processing`, with the rule used, the environment the note was built for, and the user's text. Right after the numbering `UPDATE`, which serializes a company's notes, it checks again that the sale has no note `Processing` or `Authorized` (`sale_already_invoiced`, with the number given back); a partial unique index on the sale of the notes `Processing` or `Authorized` guards the same rule in the database, also for a retry.
4. Signs it (`sign`) and saves the signed XML and the access key; then transmits it (`transmit`), saves SEFAZ's answer in its `answers`, and sets its status: `Authorized` (also saving the authorized XML and the DANFE from `danfe`), `Rejected`, `Denied`, or still `Processing` (the answer's reference is the receipt). The SEFAZ calls are never inside a database transaction.

- A `Rejected` note can be sent again after the data is fixed, with the same number (`RetryInvoiceUseCase`), choosing its rule again. A `Denied` note keeps its number and can't be sent again.
- Every 5 minutes, `app` runs `CheckProcessingInvoicesUseCase`, which resolves the notes `Processing` for more than 3 minutes: with a signed XML, through `query`; without one, by signing and transmitting again. The wait is longer than a request's SEFAZ task usually runs (about 150 seconds, see below); a task that outlives it anyway is protected by the save's check of the status (see the last point of this section): of the task and the check, the one that saves second gets a conflict and writes nothing.
- `CancelInvoiceUseCase` cancels an `Authorized` note with a reason, through `cancel`, saving the answer and, when accepted, the `cancellation` and the event's XML. If SEFAZ refuses (e.g., past the deadline), the note stays `Authorized` with the refusal in its `answers`, and the usecase returns `DomainError::Rule` with code `cancel_rejected` and SEFAZ's message.
- **A cancellation whose answer was lost (user, 2026-11-27; not built, backlog #94; it was fiscal Pending 5):** SEFAZ may accept a cancellation whose answer never reaches the gateway (a gateway failure, such as the SEFAZ client's 90-second timeout firing after SEFAZ accepted it). Then the note keeps a mark that a cancellation was sent without an answer, and stays `Authorized`. Before any new cancellation of a note with that mark, the usecase queries the note's status at SEFAZ by its access key and protocol (consulta), and only then decides:
  - SEFAZ shows the cancellation registered: the note is saved `Canceled` with the cancellation's protocol and the event's XML (`procEventoNFe`) from the query, its audit record is written, the mark is cleared, and no cancellation is sent again;
  - SEFAZ shows the note authorized without a cancellation: the mark is cleared and the new cancellation is sent as usual;
  - the query fails (SEFAZ unavailable): nothing is sent and the note stays as it was, with the mark; the usecase answers `cancel_status_unknown`.
  - Every 5 minutes, `app`'s check (with `CheckProcessingInvoicesUseCase`) also queries each note with that mark, as above, and saves it `Canceled` or clears the mark without anyone asking, so the screen doesn't keep showing an authorized note that SEFAZ canceled.
- The SEFAZ calls of a request and the saves of their answers run in a task of their own (`tokio::spawn`), which the request awaits: when the request ends first (`app`'s timeout, or the client going away), the task goes on, so what SEFAZ answered is saved even if the request has ended, with its files and its audit record, and the note shows it on the next read. Cancel runs `cancel` and its save this way; issue and retry run everything from signing on (sign, save the signed XML, transmit, and save the answer), which can take about 150 seconds. The issue's numbering and first save, and the retry's first save, happen before the task, in the request: a request that ends between that save and the task leaves the note `Processing` without a signed XML, which the check resolves by signing and sending it. A panic in the task, or the runtime shutting down while it runs, answers 500 `internal`.
- Saving an invoice compares its stored status with the one the change was made from: the save locks the invoice's row, then reads that status from `fiscal.issued_invoices` with a lock of its own, so a save that waited for another one sees the status that one left. When they differ, it answers `RepositoryError::Conflict` and writes nothing. So two retries at once send the note to SEFAZ once, and a refused cancellation (e.g., the second of two at once) never writes `authorized` over a note already `canceled`.

## The preview of a note

`PreviewInvoiceUseCase` (ADR 0004, Amendment 2) shows the note an issue or a retry would send, for the assistant, without changing anything.

- `POST /invoices/issue/preview` `{ sale_id, additional_info? }` and `POST /invoices/{id}/retry/preview` (optional `{ additional_info? }`, an empty body as on the retry), owner or `invoice:create`, both `deny_unknown_fields`.
- It runs the issue's checks (or the retry's, with the note's own number, series, environment, and kept text), in the same order and with the same codes and messages, plus `validate`, and stops at the first that fails. It never takes a number, saves, opens the certificate, signs, transmits, renders a DANFE, nor writes audit. `prepare` runs in `Preview` mode: it skips `ensure_defaults` (which writes the system tax profiles), and a missing system profile answers `tax_rule_missing`, as the issue would once the profiles exist.
- The answer: `operation` (`issue` or `retry`), `sale_id`, `invoice_id` (the retry's note), `environment`, `series`, `expected_number` (informative: the number is taken only at the issue; a retry's is its own), `buyer_name` (the real name; in homologation the document carries the test recipient's), `tax_rule { id, name }`, `document` (the `NfeDocument` without `number` and `issued_at`, amounts in cents and quantities in grams), `notes` (the plates note when the sale has a ticket, then the rule note, the issue dialog's texts), and `document_sha256`.
- `document_sha256`: SHA-256 (lowercase hex) of the canonical JSON (keys sorted at every level, no spaces) of `{ company_id, operation, sale_id, invoice_id, tax_rule_id, document }`, where `document` is built by the same serializer (`preview_document`) at the preview and at the issue. It changes with anything sent to SEFAZ (the sale, the partner, the rule, the product tax, the profile, the environment) and ignores the number and the emission time.
- The issue and the retry take an optional `document_sha256` (64 lowercase hex characters, otherwise 422 `invalid` with `field: document_sha256`). When present, they compute the fingerprint of the note they built, after `validate` and before taking the number (issue) or changing the note (retry); on a mismatch they answer 409 `invoice_preview_changed` and nothing is numbered, saved, or sent. When absent, nothing changes: the screens and the integration keys issue as before. The assistant must send it: `app`'s gate refuses an assistant issue or retry without a valid one (403 "Gere a prévia da nota antes de emitir.").

- `fiscal::assistant_write_environment(pool, company_id, operation_id, invoice_id)` (public read for `app`'s confirmation gate, ADR 0004, Amendment 2, erratum 2): the environment an assistant's NF-e write goes to, the profile's for `fiscal_invoice_issue`, the note's own for `fiscal_invoice_retry` and `fiscal_invoice_cancel`; `None` when there is no profile or no note. `app` asks the member's approval on the screen for anything but homologation.

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| invoice issue / retry | owner or `invoice:create` | see Issuing a note for a sale |
| invoice issue / retry preview | owner or `invoice:create` | see The preview of a note |
| invoice cancel | owner or `invoice:update` | see Issuing a note for a sale |
| check_processing | `System` only | `CheckProcessingInvoicesUseCase`, run every 5 minutes by `app` |

## Routes

- The retry's body is read with `ApiJson` like the other routes; an empty body is a retry without a new text. The retry's preview reads its body the same way.

## The CPF/CNPJ guardrail (ADR 0026, D5)

A partner may be registered without a CPF/CNPJ (`PartnerInfo.document` is `None`). An NF-e needs the document of its recipient and of its carrier, so `prepare()` refuses it:

- right after loading the buyer and the carrier, before the address check, the tax profile derived from the document, the reservation of a number, and any call to the SEFAZ. A refusal takes no number and writes no note, no audit, and no tax profile;
- the recipient first (`recipient_incomplete`), then the carrier (`carrier_incomplete`), so with both missing the recipient is named. `{nome}` is the partner's registered name, also in homologation;
- a carrier that is not found keeps the note without the `transporta` identity, as before;
- issue, preview, retry, and the processing check all pass through it. A retry of a rejected note, or a processing check of a note never signed, refuses the same way and leaves the note as it was (the check counts it as failed and tries it again on its next run). A note that has a signed XML is never rebuilt from the partner's current data, nor is an authorized one (get, download, DANFE, cancel read the stored note and files).

**Every future issuer** of a fiscal document (entry or producer note, other models) reuses `recipient_without_document` and `carrier_without_document` from `issuing.rs`, with these codes and messages. Nothing else in `fiscal` blocks on a missing document: invoice labels, partner tax profiles (`partner_document` is `null`), and `derived_key` (no derived profile without a document) tolerate it. A missing phone never blocks.

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `series_exhausted` | 422 | A série chegou ao último número. Mude a série no perfil fiscal. | issue when the series is at 999999999 |
| `sale_not_priced` | 422 | A nota só é emitida para uma venda com todo o preço definido. Esta venda está {sem preço / cancelada / estornada / com preço parcial}. | issue or retry of a sale not `priced` or not fully priced |
| `sale_already_invoiced` | 422 | Esta venda já tem uma nota emitida em processamento ou autorizada. | issue, or retry while another note of the sale is processing or authorized |
| `recipient_incomplete` | 422 | O cadastro do cliente está incompleto: {o que falta}. Complete-o antes de emitir a nota. | no buyer, no address, or a state registration neither numeric nor ISENTO |
| `recipient_incomplete` | 422 | Não é possível emitir NF-e: o destinatário {nome} está sem CPF/CNPJ. | issue, preview, retry, or the processing check, when the buyer has no CPF/CNPJ; no number is taken |
| `carrier_incomplete` | 422 | Não é possível emitir NF-e: o transportador {nome} está sem CPF/CNPJ. | the same, when the freight's carrier exists and has no CPF/CNPJ (the buyer is checked first) |
| `product_without_ncm` | 422 | O produto da venda não tem NCM. Informe os dados fiscais do produto. | issue or retry |
| `nfe_data_pending` | 422 | Os impostos da regra fiscal (...) e o meio de pagamento das parcelas ainda não foram definidos com o contador. A nota não pode ser montada. | issue or retry while Pending 1 (`docs/pending.md`) is open; no number is taken |
| `nfe_not_buildable` | 422 | a text over its NF-e limit: which one and the limit (see Issuing engine); the MEI regime: O motor de NF-e ainda não emite pelo regime MEI (CRT 4).; anything else the engine can't build: Não foi possível montar a nota com estes dados. | issue or retry |
| `invoice_not_rejected` | 422 | Só uma nota rejeitada pela SEFAZ pode ser enviada de novo. Uma nota denegada mantém o número e não é reenviada. | retry |
| `invoice_preview_changed` | 409 | A nota mudou depois da prévia. Gere uma nova prévia. | issue or retry with a `document_sha256` that is no longer the note's; no number is taken |
| `invoice_not_authorized` | 422 | Só uma nota autorizada pela SEFAZ pode ser cancelada. | cancel |
| `cancel_rejected` | 422 | SEFAZ's message | cancel refused by SEFAZ |
| `cancel_status_unknown` | 502 | Não foi possível confirmar com a SEFAZ se o cancelamento anterior foi registrado. Tente de novo em alguns minutos. | cancel of a note whose earlier cancellation got no answer, when the status query fails (text approved by the user, 2026-11-27; not built, #94) |
