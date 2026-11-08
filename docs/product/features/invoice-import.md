# Invoice import (importar notas por XML ou PDF)

**Status:** ready (all business questions answered 2026-11-05) · **Backlog:** to be numbered by the Maestro · **Modules:** `fiscal` (received notes, reuses the existing "keep a note issued elsewhere"), `finance` (links to purchases, input purchases, freights, sales; titles), `party` (partner lookup by CNPJ/CPF), `shared_kernel` (file storage), `data_export`, `audit`; the assistant ([mcp-assistant](mcp-assistant.md)) · **Company kinds:** `Farm`, `GrainMerchant` (see Q-9)

Rules reused: [fiscal, Invoices](../../../backend/crates/fiscal/docs/invoices.md) ("Keeping a note issued elsewhere", `POST /invoices`, `invoice:create`, a repeated `access_key` conflicts), [fiscal, Issuing](../../../backend/crates/fiscal/docs/issuing.md), [fiscal, Integration](../../../backend/crates/fiscal/docs/integration.md), [file-storage](file-storage.md), [titles and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md), [company-data-export](company-data-export.md), [mcp-assistant](mcp-assistant.md) (NF-e issuing through the preview; attachments and XML wait for an upload link, Q-C).

## Problem

- User request (2026-11-05): "quero que seja possível eu importar as notas por XML ou PDF."
- **What exists today [fact]:** the system issues its own NF-e and can already **keep one received/issued-elsewhere note** (`Received` direction): one note per upload, XML (up to 1 MB), PDF (up to 5 MB) or both, fields read from the XML (typed by hand when only a PDF), optionally linked to a purchase, sale, freight or input purchase; a repeated access key is refused. Files sit in `fiscal.invoice_files` (database).
- **What is missing:** nothing reads many notes at once, creates the partner when the CNPJ is unknown, proposes the purchase/payable the note represents, or reads a PDF. Each note is entered one by one and linked by hand.
- The word "import" can mean three things (keep the note, create the purchase, create the payable); Q-2 settles it.

## Goals

- Send one or many NF-e XML files and have them kept with their data read automatically.
- Know which supplier/producer the note is from, and link it to the operation it represents, without retyping.
- Keep the PDF (DANFE) when there is no XML, with the data confirmed by the member.
- Nothing is created in stock or finance without a member's confirmation (default).

## User stories

- As a financial clerk, I want to drop the XML of a supplier's note and see it kept with number, issuer, date and total, so that I do not type them.
- As a clerk, I want to drop 40 XMLs (or a .zip) from the accountant at once, so that the month is loaded in minutes.
- As an owner, I want the system to say that a note was already imported, so that nothing is counted twice.
- As a clerk, I want an unknown supplier's CNPJ to offer creating the partner with the XML's data, so that I do not leave the screen.
- As a clerk, I want to link the note to a purchase, input purchase, freight or contract, or create the payable from it after reviewing, so that the payable matches the note.
- As an owner, I want the assistant to import notes for me with a preview, so that I do it by talking.

## Acceptance criteria

- **AC-1.** Given a member who may create invoices (`invoice:create`, or the owner), then the "Importar notas" screen takes NF-e (model 55) XML files; each is read, and the result per file is one of: imported, already imported, refused with the reason. One file's failure never stops the others.
- **AC-2.** Given a valid XML, then the note is kept as the existing received/issued-elsewhere note, with access key, number, series, issuer and recipient (name, CNPJ/CPF), issue date, total, and the original XML stored; the fields come from the XML and are not editable (the existing rule `invoice_read_from_xml`).
- **AC-3.** Given an XML whose recipient or issuer is not the active company's document, then the file is refused ("Esta nota não é desta empresa.") unless the member confirms keeping it as a note of a third party **[Q-1]**; another company's data is never created in this company silently.
- **AC-4.** Given the same access key already kept in the company (even removed notes: shown as "removida", restorable only by importing again after the member confirms **[assumption]**), then the file answers "Já importada" with a link to the existing note and creates nothing; the same file twice in one batch counts once.
- **AC-5.** Given the XML's limits and safety, then the existing checks apply (size 1 MB, nesting 64, no document type declaration); a file that is not an NF-e/CT-e XML is refused as `invalid` on `file` without being stored.
- **AC-6.** Given the XML's issuer document matches a partner of the company, then the note shows that partner; given none, then the review offers "Cadastrar parceiro" pre-filled with the XML's name, document and address, created only after the member confirms (a CPF or CNPJ is validated; nothing is created from a refused or unconfirmed file). **[Q-5]**
- **AC-7.** Given an imported note, then the member may link it to one purchase, input purchase, freight or sale (the existing link), suggested by the system when exactly one open operation of the same partner and same total exists; the suggestion is never applied without confirmation. **[Q-4]**
- **AC-8.** Given an imported incoming note, then, by default, **nothing else is created**: no stock movement, no contract, no payable. The note shows "Sem operação" until linked, and a list filter shows these. **[Q-2]**
- **AC-9.** Given a PDF (DANFE) alone, then the system tries to read the 44-digit access key from it; with a key, the note is kept with the PDF and the data typed or confirmed by the member (the existing PDF-only path), and marked "Sem XML"; with no key found, the PDF is kept as an attachment and the member types the fields. The system **never** presents data guessed from a PDF as read from the XML. **[Q-3]**
- **AC-10.** Given a PDF limit, then it is accepted up to 5 MB (existing) and an image-only/scanned PDF is accepted as an attachment; no OCR in this slice.
- **AC-11.** Given the XML's electronic signature and authorization, then the import records whether the XML carries a protocol of authorization (`protNFe`, status 100) and shows "Com protocolo" or "Sem protocolo (não verificada)"; the signature's cryptographic validity and a live SEFAZ status query are **not** done in the first slice. **[Q-6]**
- **AC-12.** Given a bulk import, then up to 100 files per batch (and a .zip of the same, up to 50 MB uncompressed, with nesting and file-count limits against zip bombs), each processed independently with a final summary (imported, already imported, refused) the member can download; files are processed as a batch job and the screen shows progress. **[Q-7]**
- **AC-13.** Given a member without `invoice:create`, then the screen is not offered and the routes answer 403; another company's notes never appear; without a session 401. Notes imported are readable to `invoice:read` only.
- **AC-14.** Given an imported note, then the audit records who imported, when, the access key, the files' SHA-256 and the result, never the file content; an import by the assistant adds the "via assistente" mark (mcp-assistant AC-40).
- **AC-15.** Given the assistant, then it may import notes only through a preview and a confirmation, and only with an upload link (files do not pass through the chat; mcp-assistant Q-C); the preview lists, per file, the note's number, issuer, total and result ("nova", "já importada", "recusada"), and one confirmation covers the batch up to the assistant's batch limits. It reads the imported notes' data (no file content). **[Q-8]**
- **AC-16.** Given the company's export, then the imported files are in the .zip as the existing received-note files; given the company purge, they are deleted with it. Removing an imported note deletes its files for good (existing `invoice remove`), and the audit keeps who removed it. **[answered, AC-22]**
- **AC-17.** Given an incoming note of services or inputs (not grain), then it is kept the same way; only linking differs: input purchases and freights exist as operations to link; other expense notes stay "Sem operação" until a later spec. **[Q-4]**
- **AC-18.** Given the import, then amounts and dates already in the books never change: importing or linking a note changes no title, stock, or account balance (unless the member confirms creating a payable, Q-2 option b).
- **AC-19.** (answered by the user, 2026-11-05, with [document-attachments](document-attachments.md) AC-46) **One record per access key:** given a Nota fiscal attached to an account whose access key already exists among the imported notes, then the attachment **links to the existing imported note**, and importing a note whose key is already attached as a Nota fiscal links to that attachment's record instead of creating another. The duplicity warning stays only for cases not identifiable by key (same file hash, same transaction ID).
- **AC-20.** (answered, document-attachments AC-47) An imported note linked to an account counts for that account's derived "Sem nota fiscal" (derived from all sources: NF-e issued by the system, an imported note linked to the account, or an attached Nota fiscal). Nothing is stored for it.
- **AC-21.** (answered, document-attachments AC-48) Imported notes and documents on accounts of the **payroll category** (guides, payslips) follow the "Folha" permission of [payroll](payroll.md): without it they are hidden from the account screen, filters, counts, the export of non-owners and the assistant's metadata; the owner always sees them.
- **AC-22.** (answered, document-attachments AC-43) **Retention is 5 years** from the note's issue date (from the upload date when undated), configurable and flagged for the accountant's confirmation; removal hides and unlinks the note, and the physical purge runs after the period; the company export and purge follow the storage rules. This replaces "deleted on removal" in AC-16 for imported notes.

## Out of scope

- OCR or AI reading of a PDF to fill the fields (Q-3 option b, a later slice if chosen).
- Fetching the XML from SEFAZ by access key (needs the company's certificate and the "download de NF-e" web service; a later slice).
- The cryptographic validation of the XML signature; manifestation of the recipient (ciência/confirmação da operação).
- Importing the company's own notes issued elsewhere as sales (see Q-1) and CT-e/NFS-e other than keeping the file.
- Creating contracts, tickets, stock entries or tax withholdings from a note.
- Tax rules/accounting classification of the note's items.

## Open questions

None open for the business. Q-1..Q-9 were **answered by the user on 2026-11-05** (1a 2a 3a 4a 5a 6b 7a 8a 9a, with notes) and are in AC-23 to AC-33 below; the earlier answers are AC-19 to AC-22.

**For the Architect (technical, not blocking):** imported files stay in the database (`invoice_files`) or move to the shared bucket (recommended: the bucket); one NF-e XML parser and one record per access key shared with [document-attachments](document-attachments.md); a **documentation gap**: the "migration's naming rules" for partners (AC-28) are not written in any document of the repository, see AC-28.

## Answered questions (user, 2026-11-05)

- **AC-23 (Q-1a, which notes).** Both kinds are kept: notes **received** by the company and the company's **own notes issued elsewhere** (another system, the SEFAZ portal). A note of neither (issuer and recipient are both other companies) is refused, as AC-3 says. Rejected: only incoming; any note of any company.
- **AC-24 (Q-2a, what it creates).** An import creates **only the note record**, linked later (AC-7, AC-8). Nothing in stock, contracts or finance is created by the import itself.
- **AC-25 (Q-2a note, "Criar conta a pagar a partir das duplicatas").** Given an imported note whose XML has duplicatas (installments with due date and amount), then the note shows the action **"Criar conta a pagar a partir das duplicatas"**. It opens a **preview** (partner, one line per installment with due date and amount, the total, the category to pick, and a warning when the total differs from the note's) and creates **nothing until the member confirms**; it is never automatic and never part of the import. It needs the permission to create titles (`title:create`) besides `invoice:create`; on confirmation it creates one payable with those installments linked to the note, once (a second confirmation for the same note answers with the existing payable, not a duplicate); for an issued-elsewhere note (the company is the issuer) it creates a receivable instead. A note without duplicatas does not show the action. The assistant may do the same with its preview and confirmation (AC-31). Amends AC-8 and AC-18 for this one action.
- **AC-26 (Q-3a, PDF).** A PDF is kept, the 44-digit access key is read from it, and the member **checks or types the data**. OCR or AI extraction comes later (phase 2 of document-attachments). Confirms AC-9.
- **AC-27 (Q-4a, linking).** Manual link, with a **suggestion only when exactly one operation or account matches partner and amount**; never applied without confirmation. Confirms AC-7.
- **AC-28 (Q-5a, unknown CNPJ/CPF).** The review offers a **pre-filled partner** that the member confirms (nothing is created unconfirmed, AC-6), **following the same naming rules as the migration**: the name in **mixed case with accents** (never all capitals, even if the XML sends capitals), and **each CNPJ is its own partner** (a branch is a different partner from its head office; a partner is unique by document within the company, `partner_document_in_use`). Sources found in the repository: [party, Partner](../../../backend/crates/party/docs/partners.md) (name, `normalized_name` for search, `document` unique within the company) and the CNPJ lookup rules of [contract-and-partner-improvements](contract-and-partner-improvements.md#2-partner-lookup-by-cnpj) (AC-8/AC-9: suggests only, nothing saved by the lookup). **Gap:** no repository document spells out the migration's case rule ("mixed case with accents"); it is quoted from the user's decision of 2026-11-05 and the Architect/Database Architect should write the exact rule (how capitals, "LTDA", "S/A", prepositions are handled) once, to be shared by this import and the CNPJ lookup.
- **AC-29 (Q-6b, signature).** The import **verifies the XML's digital signature** (XML-DSig of the NF-e: integrity of the signed block and the signature's validity), needing **no SEFAZ call and no company certificate**. A file whose signature does not verify (tampered, or signature missing) is **not kept silently**: it is refused with "A assinatura digital desta nota não confere." unless the member confirms keeping it marked "Assinatura não verificada"; the protocol found in the XML is shown as before (AC-11). The **SEFAZ lookup by access key comes later**, when the certificate is configured. Replaces AC-11. Rejected: showing the protocol only.
- **AC-30 (Q-7a, bulk).** Several XMLs or a .zip, up to 100 files per batch (AC-12).
- **AC-31 (Q-8a, assistant).** The assistant may import notes **with a preview and a confirmation**, through an upload link (files do not pass through the chat); it reads the notes' data, never the file contents (AC-15).
- **AC-32 (Q-9a, company kinds).** Farm and grain merchant.
- **AC-33 (same record).** Importing a note whose access key already exists as an **attachment of type Nota fiscal** on an account uses **that same record** (no second one), as AC-19 and [document-attachments](document-attachments.md) AC-46 say; the result row shows "Já cadastrada como anexo da conta X" with a link.
- **AC-34.** (user rule, 2026-11-05) **Importing a note, or linking it to a purchase, a freight, an input purchase, a sale or an account, never moves stock** (no entry, exit or adjustment, and no change to stock balances). Stock changes only through its own flows: receiving (ticket), pickup (withdrawal) and transfer. So an old note imported as history never creates a grain entry, not even twice, and linking it to a purchase later changes nothing in stock. The "Criar conta a pagar a partir das duplicatas" action (AC-25) creates a payable only, never a stock movement. A stock test covers it: import, link, unlink and re-import leave `inventory` untouched.

## For the team

- Software Architect: the import route (a batch job with per-file results), reuse of the attach usecase, the zip limits, the access-key scan of a PDF, the files' storage (Q-11), the suggestion query, and the assistant's upload link.
- Product Designer: the import screen, per-file result list, the partner creation and linking review, the "Sem operação" mark and filter.
- QA: isolation by company, duplicates (same batch and past), malformed or hostile XML/zip, partial failures, permissions, audit, export/purge, assistant preview.
