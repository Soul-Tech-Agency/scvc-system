# fiscal: invoices, issued and received

## Invoice

Aggregate: the fields every note has, issued or received, plus the operation it belongs to and, for an issued note, its issue data.

| Field | Type | Rules |
|---|---|---|
| id | `Uuid` | generated in `new` |
| company_id | `Uuid` | |
| direction | `InvoiceDirection` | `Issued` or `Received` |
| kind | `InvoiceKind` | `Nfe` (modelo 55, the producer's included), `Cte` (freight), or `Other` (paper notes and others); only `Nfe` is issued |
| access_key | `Option<String>` | the chave de acesso: 44 characters, `[0-9]{6}[0-9A-Z]{12}[0-9]{26}` (positions 7 to 20 may hold an alphanumeric CNPJ, NT Conjunta 2025.001; lowercase is read as uppercase), the last one a check digit (modulo 11 of the first 43, each valued at its ASCII code minus 48, weights 2 to 9 from the right, repeating; remainder 0 or 1 gives 0, otherwise 11 minus the remainder); a key with letters must hold a valid CNPJ; the value object is the kernel's `shared_kernel::nfe::AccessKey`; required for `Nfe` and `Cte` (for `Issued`, once signed); unique within the company among invoices not removed |
| number | `String` | required |
| series | `Option<String>` | required for `Issued` |
| issuer_document | `Document` (shared_kernel) | for `Issued`, the company's (CNPJ or CPF) |
| issuer_name | `String` | required |
| recipient_document | `Option<Document>` | |
| issued_on | `NaiveDate` | |
| total | `i64` | cents; a typed total (attach without the XML, or update) is capped at R$ 100 bilhões (see Money in `backend/docs/http.md`); the total read from an NF-e XML is not |
| operation | `Option<InvoiceOperation>` | the `finance` operation it belongs to: `Sale(id)`, `Purchase(id)`, `Freight(id)`, or `InputPurchase(id)`, checked with `FinanceDirectory`; required for `Issued`, always a `Sale` |
| issue | `Option<IssueData>` | present for `Issued` and absent for `Received` (see IssueData) |
| created_at | `DateTime<Utc>` | set in `new` |
| deleted_at | `Option<DateTime<Utc>>` | set by `remove`; only for `Received` |

- An operation can have several invoices.
- Its files are in `fiscal.invoice_files`: for `Issued`, the signed XML, then the authorized one, the DANFE, and, once canceled, the cancellation event's XML (`procEventoNFe`), which the law also requires keeping; for `Received`, the uploaded XML (up to 1 MB), PDF (up to 5 MB), or both.
- Its audit records mark as personal fields the issuer's document and name, the recipient's document, and, as free text that can hold personal data, the user's `additional_info` (`/issue/additional_info`) and the cancellation reason (`/issue/cancellation/reason`).

## IssueData

What only an issued note has. Exists only inside an `Invoice`.

| Field | Type | Rules |
|---|---|---|
| status | `IssueStatus` | the current status |
| environment | `NfeEnvironment` | where it was sent; a retry and the 5-minute check build the note again in this environment, with the recipient's name of this environment (see Homologation first in `docs/profile-and-certificate.md`), whatever the profile's environment is now |
| tax_rule_id | `Uuid` | the rule used |
| processing_since | `DateTime<Utc>` | when it last became `Processing` (issued or sent again), for the 5-minute check |
| answers | `Vec<SefazAnswer>` | every answer SEFAZ gave, in order: the `step` (`Transmission`, `Query`, or `Cancellation`), the `result` (an `IssueStatus`), the `code` (cStat) and the `message` (xMotivo), the `reference` it gave, if any (the authorization or cancellation protocol, or the receipt of a note still processing), and `answered_at`. The latest one holds the current protocol, receipt, or rejection |
| cancellation | `Option<Cancellation>` | once canceled: the `reason` (15 to 255 characters), the `protocol`, and `canceled_at` |
| additional_info | `Option<String>` | the user's text (up to 5,000 characters), kept so a note signed again carries it: the check uses it, and a retry uses it unless the request brings a new text, which replaces it |

## Value objects

- `InvoiceDirection`: `Issued` or `Received`. Stored as `issued` / `received`.
- `InvoiceKind`: `Nfe`, `Cte`, or `Other`. Stored as `nfe` / `cte` / `other`.
- `IssueStatus`: `Processing`, `Authorized`, `Rejected`, `Denied`, `Canceled`, or `Voided` (a rejected note whose number was voided at SEFAZ, final). Stored as `processing` / `authorized` / `rejected` / `denied` / `canceled` / `voided`.
- `SefazStep`: `Transmission`, `Query`, or `Cancellation`. Stored as `transmission` / `query` / `cancellation`.
- `InvoiceOperation`: `Sale(id)`, `Purchase(id)`, `Freight(id)`, or `InputPurchase(id)`. Stored as `operation` (`sale` / `purchase` / `freight` / `input_purchase`) and `operation_id`.

## Keeping a note issued elsewhere

- The user uploads the XML, the PDF, or both, and may link it to a purchase, a sale, a freight, or an input purchase. The producer issues the note of what he sells, and not every purchase has one.
- With an NF-e or CT-e XML, the fields are read from it by the kernel reader `shared_kernel::nfe::read` (see `crates/shared_kernel/docs/nfe.md`) and must match what the user sent, if anything; with only a PDF, the user types them. The reader takes exactly one `infNFe` (or `infCte`) at its fixed path in its namespace and reads `mod`, `tpAmb` and `tpNF` too, so an XML missing them, or holding a second note, is refused as `invalid` on `xml`; so is a CT-e OS (model 67, root `CTeOS`), which the old reader took (listed for the PO), a repeated `dest`, `cobr` or address, and a field split by a comment. The read runs on `spawn_blocking`, off the async runtime.
- Before any parse, the XML's nesting is measured with a linear scan of its bytes: deeper than 64 levels (an NF-e or a CT-e is about 20 deep), an element with more than 64 attributes, a document type declaration, or markup left open is refused as `invalid` on `xml`, because a deep XML would overflow the parser's stack and abort the whole process. The DANFE checks the stored authorized XML the same way before reading it.

## Linking a note

- A note tied to a payroll bill answers as not found to who can't read payroll (`payroll:read`), and the list leaves it out.
- `PATCH /invoices/{id}` links, changes, or undoes the link in one transaction, with or without typed fields: the note's month, the lock that a bill or a purchase made from the note also takes (`crates/finance/docs/titles-from-fiscal-notes.md`), the questions to `finance` (422 `invoice_has_purchase` while the purchase registered from the note holds it, and 422 `invoice_has_title` while that bill lives), and then the note's row. Attaching, importing, and restoring a note with a link take them in this order too: in another one, two writes of the same note would wait for each other. Removing the note waits for the same lock, so a purchase or a bill being saved from it ends first, and one asked for later finds it removed (404). An edit of typed fields alone never writes the link, so it can't undo one made meanwhile.
- `expected_operation_id` is the operation the person saw, `null` for none. When the note has another one by then, nothing is saved (409 `conflict`). Without it, the last one to save wins. Sending the link the note already has keeps it, without asking `finance` about it again (its purchase may have been undone since), and answers 200.
- An operation may have several notes: a purchase delivered in loads has one for each, and a note that replaces another is linked to the same purchase. So a second note is never refused, only warned about: the suggestion leaves out an operation that has a note (`docs/import.md`), and `GET /invoices` with `operation` and `operation_id` tells the screen which notes it has. A wrong link is corrected in "Editar".

## The purchase registered from a note

- `PurchaseRegistered` names the note a purchase was registered from (`fiscal_invoice_id`), and the note is then linked to it, in the place of a link to another purchase (#154, AC-17 and AC-43). `InputPurchaseOpenedFromNote` does the same for a purchase of supplies (#184, AC-9), and each takes the place of a link to a purchase of either kind. A link to a bill, a sale, or a freight stays: the log says so, and the note's page still shows the purchase. The link moves no stock, and no month is asked: the purchase was accepted before (AC-35). Nothing changes when the note was removed, already has this link, or the purchase was canceled before its message arrived, so a late message never takes the place of the next purchase.
- Until it is `canceled`, that purchase holds the note, also while its link is on the way: the note can only be linked to it, and not unlinked (422 `invoice_has_purchase`). One left `reverted`, with a payment still on its bill, keeps its note. A purchase linked by hand holds the note only against opening another one: its link is still changed or undone in "Editar" (*proposed*). Removing the note is never refused. All of it holds for a purchase of supplies too (#184, AC-15 and AC-16), and a note has one purchase in force at a time, of grain or of supplies.
- A removed note keeps the link to its purchase and no other. It counts nowhere meanwhile: not in the lists, not among the notes of that purchase, not in the month of its Funrural; the data export shows the link beside the date of the removal. Imported or attached again, it comes back linked to its purchase, the one registered from it or the one it was linked to by hand, unless that one was canceled meanwhile (AC-47). So a note never opens a second purchase by leaving and coming back. One removed by an earlier version lost its link and comes back without it. Of a purchase of supplies only the one registered from the note comes back (#184, AC-17), which `finance` tells: a link to another, made by hand, is lost.
- The get shows `purchase { id, purchased_on, status, opened_from_note }`: the purchase registered from the note, or the one it is linked to, also a canceled one; `null` without one. Who has no `purchase:read` gets `{ hidden: true }`, and `null` once it is canceled. `input_purchase` is the same for a purchase of supplies, with `input_purchase:read`.
- The get shows `is_entry`, by the rule that refuses the drafts below (`fiscal_note_is_entry`): `true` for the entry its issuer issued (`tpNF` 0), which opens no purchase, and `false` for an exit. It is read from the kept XML at each get, so an old note answers like a new one. It is `null` for a note without an XML, or whose file is gone, altered, unreadable or slow to come (the page opens anyway), and for a note issued here: the page doesn't know, and the draft is who answers.

## The note's scale ticket

- A received note may be tied to one inbound ticket of the scale, and a ticket to one note (#154, AC-21 to AC-24, AC-27 and AC-28). A person ties them; nothing is suggested. The tie changes no stock, purchase, bill, or tax, and no other module is told.
- `PUT /invoices/{id}/ticket` `{ ticket_id }` ties the note, in the place of the ticket it had (sending the one it has changes nothing), and `DELETE` unties it. Only grain merchants have them: `invoice_tickets_router` is mounted with `INVOICE_TICKET_COMPANY_KINDS`, so a farm gets 404.
- Refused: a CT-e, a note issued here, or one whose issuer is the company (422 `invalid`); an outbound ticket (422 `invalid`, field `ticket_id`); a ticket that another note not removed has (422 `ticket_has_invoice`); a note whose purchase of supplies, opened from it or linked to it by hand, already puts the goods in the stock (422 `invoice_has_purchase`; #184, AC-12); a note of a closed month (422 `period_closed`). A ticket removed at the scale and one of another company are both 404: `weighing` answers them the same way.
- The reverse too (#184, AC-12): `PATCH /invoices/{id}` refuses a new link to a purchase of supplies while the note's ticket puts the load in the stock (422 `invoice_has_ticket`). Neither way refuses when one of the two puts nothing there: a purchase undone (`canceled` or `reverted`), or a ticket corrected to an exit, undone in the stock (`reverted`), or that never goes to it (`skipped`). A ticket still waiting, or refused by the stock, may enter later, so it counts; so does one `weighing` doesn't answer, as one removed, until the note is untied from it. A note that already has both keeps them, and either can be undone; while the purchase is `registered`, `weighing` keeps the ticket from entering the stock again (`crates/weighing/docs/stock.md`). Opening a purchase from the note is stricter: any ticket refuses it.
- It is one transaction, in this order: the note's month, the lock that a bill or a purchase made from the note also takes and the lock of the ticket (`invoice-ticket:<ticket_id>`), both only to tie, with the questions to `weighing` (does the ticket put its load in the stock?) and to `finance` (the note's purchase), the note's row, and the write. `PATCH /invoices/{id}` takes the two in the same order when the note it links has a ticket, and `weighing` takes the ticket's when it sends an entry to the stock, so of a ticket sent there and a note tied or linked at once, the second finds what the first saved (`crates/weighing/docs/stock.md`). Who waits for the ticket's lock holds nothing that its holder waits for. Of two notes tied to a ticket at once, the second is refused; a tie changed after it was read is a 409 `conflict`.
- The get shows `ticket { id, code, day, weight_kg, inbound, removed }` as the scale has it now, corrections included: the day of the second weighing and the final weight. A ticket corrected to an exit after the tie keeps it, with `inbound: false`. It is `null` without a tie, and for who has no `ticket:read`. A ticket removed at the scale keeps its tie, with `removed: true`, the code it had when it was tied, and no day, weight nor `inbound`.
- Removing the note ends its tie; a note restored or imported again comes without a ticket. The version before this one doesn't know the table: a note it removes leaves its row there, which holds no ticket and goes when the note comes back.

## The purchase a note fills

- `GET /invoices/{id}/purchase-draft` says what a received note fills in "Registrar compra" (#154, AC-7 to AC-16). It writes nothing, and a field the note leaves in doubt is empty, for the person to fill. Only grain merchants have it: `purchase_draft_router` is mounted with `PURCHASE_DRAFT_COMPANY_KINDS`, so a farm gets 404.
- The producer is the partner, not removed, with the issuer's document. The hour, the natureza da operação, and the items come from the stored XML, read again: `items_state` is `none` without an XML, and `unreadable` when the file is gone or altered or an item is odd. None of these refuses the note; an outage of the storage is 502.
- With only one item: the product is the only one of category `grain` with its NCM; the quantity (grams) and the price of a sack of 60 kg (cents, rounded half up) come from an item in KG, in TON, or in SC when the note's own kilograms say 60 to a sack, within a hundredth of a sack (a note gives its sacks with two decimals). Any other unit leaves both empty.
- `ticket_id` is the note's ticket, for who has `ticket:read`; one removed at the scale, or corrected to an exit, is left out. `late` marks a note recorded after its month was closed: the purchase opens with today.
- Refused, in this order: a CT-e, a note issued here, or one whose issuer is the company (422 `invalid`, field `fiscal_invoice_id`); a note already used: with a purchase not canceled, of grain or of supplies, registered from it or linked by hand (`invoice_has_purchase`), with a bill made from it (`invoice_has_title`; 404 when it is a payroll bill and the caller has no `payroll:read`), linked to a bill (`invoice_linked_to_title`) or to a sale or a freight (`invoice_operation_has_title`); a closed month (`period_closed`: the one a late note was recorded in, or the note's own); and an entry note of another company (`fiscal_note_is_entry`).

## The purchase of supplies a note fills

- `GET /invoices/{id}/input-purchase-draft` says what a supplier's note fills in "Compra de insumos" (#184, AC-1, AC-3 to AC-5 and AC-8), on a farm and at a grain merchant. It writes nothing, and a field the note leaves in doubt is empty. The supplier, the note, `items_state`, `late` and the month are as in the draft of grain.
- **Product**: the only one outside grain with the item's NCM; with none, or several, it is empty. A product is never looked for by its name. `is_grain` marks an item whose NCM is only of grain products of the company.
- **Quantity**: `quantities` has one for each unit a product is kept in, for the form to take the one of the product chosen. Kilograms (in grams) come from an item in KG, in TON, or in any unit whose kilograms the note brings; liters (in milliliters) from one in L; units from a whole number of UN. Any other is `null`: a bag of supplies never counts as 60 kg.
- **Cost** (cents): the item's quantity times its price, rounded half up. **Installments**: the note's duplicatas; without a readable XML, the ones kept with the note.
- Refused, in this order: what the draft of grain refuses for the kind of note; a purchase in force, of grain or of supplies (`invoice_has_purchase`); a bill, or a link to another operation, with the codes of the draft of grain; a note tied to a scale ticket (`invoice_has_ticket`), whose number the text gives only to who has `ticket:read`; a closed month; an entry note of another company; and a trip note whose sale's note, in the company, is in a purchase in force (`invoice_sale_has_purchase`). A trip whose sale's note the company doesn't have opens.
- **`trips_in_purchases`**, for the note of the whole value of a sale: the notes of the same issuer that name it and are in a purchase in force, with the purchase's kind and date, and its id only for who reads that kind. It doesn't refuse: the register asks. They are looked for in the XML of the last 100 NF-e of that issuer since the sale's date, removed ones included, since a purchase outlives its note. All are read within 10 s, or the answer is 502 `gateway_error`, as when the file storage is down: never fewer trips. A trip that names no note, or whose own XML is gone or altered, can't be known.
- `POST /input-purchases` with the note refuses the ticket and the trip with these codes and texts: `finance` asks `refuse_supplies` (`docs/integration.md`).

## Usecases

| Usecase | Who can | Rules |
|---|---|---|
| invoice attach | owner or `invoice:create` | `AttachInvoiceUseCase`: see Keeping a note issued elsewhere; a repeated `access_key` is `RepositoryError::Conflict` |
| invoice get / list | owner or `invoice:read` | an issued note with its answers and cancellation, and, in the get, its correction letters (`corrections`, newest first, with `in_force` and `late`); filters: `direction`, `kind`, `status`, `operation` with `operation_id`, `document`, `ticket_id`, a period by `issued_on` |
| invoice download | owner or `invoice:read` | `GET /invoices/{id}/xml` and `GET /invoices/{id}/pdf` |
| invoice update | owner or `invoice:update` | only a `Received` one: the linked operation (see Linking a note), and the typed fields when there is no XML |
| invoice tie ticket / untie ticket | owner, or `invoice:update` with `ticket:read` | only a `Received` one: see The note's scale ticket |
| invoice purchase draft | owner, or `purchase:create` with `invoice:read` | only a `Received` one of another issuer: see The purchase a note fills |
| invoice input purchase draft | owner, or `input_purchase:create` with `invoice:read` | only a `Received` one of another issuer: see The purchase of supplies a note fills |
| invoice future delivery | owner or `invoice:read` | see The notes of a sale for future delivery in `docs/import.md` |
| invoice link purchase | the system, on `PurchaseRegistered` and `InputPurchaseOpenedFromNote` | see The purchase registered from a note |
| invoice remove | owner or `invoice:delete` | only a `Received` one; of its links, only the one to its purchase stays |
| invoice purge | owner only | only a `Received` one; issued notes are never deleted while the company exists |

## Routes

- The answers that carry the note (attach, issue, update, remove, retry, and cancel) show it as `GET /invoices/{id}` does, with its files, its signature and the buyer's name, for who has `invoice:read`. That is read after the save: when it can't be, the note is saved and its answer comes without them.
- Invoices: `POST /invoices` (attach, `multipart/form-data`: `xml`, `pdf`, and the typed fields `kind`, `access_key`, `number`, `series`, `issuer_name`, `issuer_document`, `recipient_document`, `issued_on`, `total`, `operation`, `operation_id`), `POST /invoices/issue` `{ sale_id, recipient_document_id?, additional_info, document_sha256?, confirm_second_note? }` (201, synchronous: signed and sent in the request), `GET /invoices/issue/recipients?sale_id=` (the buyer's CNPJs to choose from, see Which of the buyer's CNPJs in `docs/issuing.md`), `POST /invoices/issue/preview` `{ sale_id, recipient_document_id?, additional_info, confirm_second_note? }` and `POST /invoices/{id}/retry/preview` (optional `{ additional_info, confirm_second_note? }`) (200, read-only, see The preview of a note in `docs/issuing.md`), `POST /invoices/{id}/retry` (optional `{ additional_info, document_sha256, confirm_second_note? }`), `POST /invoices/{id}/cancel` `{ reason }`, `POST /invoices/{id}/corrections` `{ text, expected_sequence? }` (201) and `POST /invoices/{id}/corrections/preview` `{ text }` (200), `POST /number-voidings` `{ first_number, last_number, reason, preview_sha256? }` (201), `POST /number-voidings/preview` `{ first_number, last_number, reason }` (200), `GET /number-voidings` (newest first), and `GET /number-voidings/{id}/xml` (`inutilizacao-<series>-<first>-<last>.xml`, with `-homologacao` for one of homologation; 404 for one not registered; see Voiding unused numbers in `docs/issuing.md`), `GET /invoices/{id}/corrections/{sequence}/xml` (`<access_key>-cce-<sequence>.xml`, 404 for a letter not registered; see The correction letter in `docs/issuing.md`), `GET /invoices/{id}/xml` and `/pdf` (the file named after the access key; a DANFE missing is rendered from the authorized XML; a file with a `storage_key` is read from the bucket, preferred over `content`, and served only when its size and SHA-256 match the row, otherwise the request fails and the log carries the note's id and a fixed code; a key outside the note's company folder is never read), `PUT` and `DELETE /invoices/{id}/ticket` (see The note's scale ticket), `GET /invoices/{id}/purchase-draft` (see The purchase a note fills), `GET /invoices/{id}/input-purchase-draft` (see The purchase of supplies a note fills), `GET /invoices/{id}/future-delivery` (see The notes of a sale for future delivery in `docs/import.md`), and the standard get, list (newest first; `from` and `to` on `issued_on`), update, remove, and purge. A note carries the `recipient_id` and `recipient_name` (the buyer, for an issued note), `recipient_unit_name` (the branch of the sale's buyer with the note's CNPJ, also of a received note linked to a sale, and of a branch removed since; `null` when it has no name, and for who has no `partner:read`), `issue.tax_rule_name`, and its `files` (kind, content type, size).

## Errors

| Code | Status | Message | When |
|---|---|---|---|
| `invoice_issued` | 422 | Uma nota emitida não muda nem é removida. Para desfazê-la, cancele-a. | update, remove, or purge of an issued note |
| `invoice_read_from_xml` | 422 | Os dados desta nota vieram do XML e não mudam. Se é a nota errada, remova-a e anexe a certa. | update of the typed fields of a note with an XML |
| `conflict` | 409 | Esta nota já foi ligada. Atualize para ver. / A ligação desta nota foi desfeita. Atualize para ver. | update whose `expected_operation_id` is no longer the note's operation |
| `ticket_has_invoice` | 422 | Este ticket já está ligado à nota 4820. | tying a ticket that another note has |
| `invoice_has_purchase` | 422 | Esta nota já tem uma compra. Para usar a nota de novo, estorne a compra. | opening a purchase from a note that has one not canceled; linking a note elsewhere, or unlinking it, while the purchase registered from it holds it; attaching a removed note again with another operation than its purchase; tying a ticket to a note whose purchase of supplies puts the goods in the stock ("Esta nota já tem uma compra de insumos, que dá entrada no estoque."); `purchase_id`, or `input_purchase_id` of supplies, is that purchase, only for who has `purchase:read` or `input_purchase:read` |
| `fiscal_note_is_entry` | 422 | Esta é uma nota de entrada de outra empresa e não abre uma compra. Se ela comprou de você, registre a venda. | opening a purchase from an entry note of another company |
| `invoice_has_ticket` | 422 | Esta nota está ligada ao ticket 48250, que já dá entrada da carga no estoque. Para registrar a compra, tire o ticket do estoque (na página dele, “Desfazer lançamento”) e desligue a nota dele (na página da nota, “Mais ações” e “Desligar do ticket”). | opening a purchase of supplies from a note tied to a scale ticket; linking the note by hand to one, with "Para ligar a nota à compra de insumos" instead of "Para registrar a compra"; "a um ticket da balança" for who has no `ticket:read`; `ticket_id` is that ticket, only for who has it. For a removed ticket, without `ticket_id`: "Esta nota está ligada ao ticket 48250, que foi excluído. Para registrar a compra, desligue a nota dele (na página da nota, “Mais ações” e “Desligar do ticket”)." |
| `invoice_sale_has_purchase` | 422 | O valor desta nota já está na compra da nota 1234. Ligue esta nota à mesma compra. | opening a purchase of supplies from a trip note whose sale's note is in a purchase in force |

## Tables

| Table | Description |
|---|---|
| `fiscal.invoices` | the fields every note has; unique `(company_id, access_key)` among those not removed; unique `(company_id, environment, series, number)` for `issued` (`invoices_environment_number_key`, ADR 0050 D3.3, N2: the same series and number may exist once in homologation and once in production; notes already issued keep their numbers); `environment` is set exactly on issued notes (`invoices_issued_environment` check); `version BIGINT NOT NULL DEFAULT 0` (ADR 0016/0018: bumped on every write that publishes `FiscalNoteChanged`, including the startup snapshot job `publish_fiscal_note_snapshots`, whose events carry `replay: true`; ADR 0028 D6) |
| `fiscal.invoice_operations` | the operation of each invoice linked to one, 1:1 (primary key `invoice_id`): `operation` and `operation_id`; index on `(operation, operation_id)`; a removed note keeps its row only for a purchase, so a query that counts notes also asks for `deleted_at IS NULL` |
| `fiscal.invoice_tickets` | the scale ticket of a received note: `ticket_id` and `ticket_code`, for when the ticket is removed at the scale; primary key `(invoice_id, ticket_id)`, index on `(company_id, ticket_id)`; one to one is kept by the write, not by the table; deleted with the note |
| `fiscal.issued_invoices` | the issue data of each issued note, 1:1 (primary key `invoice_id`): `sale_id` (the note's sale, also in `invoice_operations`, kept here for the index below), `status`, `environment`, `tax_rule_id`, `processing_since`, and `additional_info` (the user's text, its only nullable column); unique `sale_id` among the notes `processing` or `authorized` |
| `fiscal.sefaz_answers` | every answer SEFAZ gave about an issued note, in order; primary key `(invoice_id, answered_at)`; `reference` is the only nullable column |
| `fiscal.invoice_cancellations` | the cancellation of each canceled note, 1:1 (primary key `invoice_id`) |
| `fiscal.invoice_corrections` | the correction letters of each issued note; `sequence` 1 to 20, unique in the note among the letters not `rejected`; `status` `sending`, `registered`, or `rejected`; `code` and `message` exactly when answered; `protocol`, `registered_at`, and `event_xml` exactly when registered; `failed_queries` and `queried_at` pace the 5-minute check; unique `invoice_id` among the letters `sending`; deleted with the note |
| `fiscal.number_voidings` | the voided ranges of a series and environment, with the reason and the year; `status` `sending`, `registered`, or `rejected`; `code` and `message` exactly when answered; `protocol`, `registered_at`, and `xml` exactly when registered; `failed_queries` and `queried_at` pace the 5-minute check |
| `fiscal.invoice_files` | the files of each invoice, with content type, size, and SHA-256; primary key `(invoice_id, kind)`; `kind` is `signed_xml`, `authorized_xml`, `danfe`, `cancellation_xml`, `received_xml`, `received_pdf`, or `received_xml_superseded`. A file is in `content` (`BYTEA`), in the bucket at `storage_key` (`fiscal/<company_id>/<file_id>`, unique, received kinds only), or in both while moving (ADR 0018 Decision 8, expand step E1: `CHECK` at least one place); `original_name` (1..255) is the sender's name, kept only through `OriginalName` |
