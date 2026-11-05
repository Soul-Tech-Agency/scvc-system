# Document attachments on payables and receivables (anexos de documentos)

**Status:** ready for the Architect's schema proposal (the user's brief is canonical; open questions below) · **Backlog:** to be numbered by the Maestro · **Supersedes:** the first draft of this file, `payment-receipts.md` (1a231f70), whose Q-1..Q-9 are **answered by the brief** (table below) · **Modules:** `finance` (accounts, installments, settlements, the documents and their links), `shared_kernel` (file storage, reused), `fiscal` (NF-e XML parser, shared), `data_export`, `audit`, `app` (retention job); the assistant ([mcp-assistant](mcp-assistant.md)) reads metadata only · **Company kinds:** those of `finance` (`Farm`, `GrainMerchant`)

Source: the user's brief of 2026-11-05 (`inbox/specs/user-attachments-spec-2026-11-05.md`) and its decisions in `docs/delivery/decisions.md` ("2026-11-05 — Document attachments"). Rules reused: [file-storage](file-storage.md), the signed-contract attachment ([contract-and-partner-improvements, slice 6](contract-and-partner-improvements.md#6-signed-contract-attached), [finance, Signed contract attached](../../../backend/crates/finance/docs/contract-attachments.md)), [finance, Titles, installments, and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md), [company-data-export](company-data-export.md), [invoice-import](invoice-import.md).

## Problem

- A payable or receivable (conta) is paid by one or more settlements (baixas, partial payments included); the system keeps date, account and amount, but not the proof (PIX/TED slip, receipt), nor the invoice, boleto or order behind the account. They live in WhatsApp, e-mail and paper.
- The goal is **not just file storage**: each attachment carries a **type** and **structured fields**, so the data can be filtered, summed and reconciled: "which paid accounts have no receipt?", "how much did we pay supplier X with an invoice in October?", "which receipts do not match the settlement amount?".

## Goals

- Attach documents to an account (any time, before payment too) and receipts to a settlement, on payables and receivables.
- One file can serve several accounts or settlements (one PIX paying 5 accounts; one invoice covering several installments).
- Structured fields per type, with checks (access key, digitable line), and the NF-e XML filling its own fields.
- Derived indicators and list filters, never stored flags; warnings for possible duplicates.
- Reuse the existing storage, limits and patterns; no parallel mechanism.

## Principles (from the brief, binding)

- **Derive, don't store:** "sem comprovante", "sem nota fiscal" and "divergência de valor" are computed from data.
- **Append-only ledger facts:** settlements are never deleted (only reversed); attachment links and removals are events/audit entries, not silent deletes.
- **Satellite tables:** type-specific fields in one table per document type, not nullable columns on a generic table.
- **Tenant isolation** on every new table and on file access.

## What the brief answers from the first draft

| Old | Answered by the brief |
|---|---|
| Q-1 title or settlement | both: documents on the account, receipts on the settlement (AC-1, AC-2) |
| Q-2 before payment | yes for account documents; a receipt needs a settlement (AC-1, AC-2) |
| Q-3 format/size/count | PDF, JPG, PNG, HEIC, NF-e XML; 20 MB; 10 per account or settlement (AC-8) |
| Q-4 mark and filter | derived "sem comprovante", "sem nota fiscal", "divergência"; list filters; no home card (AC-20..AC-24) |
| Q-5 permissions | owner and `settlement:create` users; for account documents also whoever can edit the account (AC-26) |
| Q-6 assistant | metadata only; no content, no attach/remove (AC-29) |
| Q-7 export | all files plus a CSV with every field and link, async ZIP (AC-30) |
| Q-8 LGPD/backups | legal retention for fiscal types, "Outro" purged on removal, backups expire alone (AC-31..AC-33) |
| Q-9 reversal | receipts stay, labeled "baixa estornada" (AC-25) |

## User stories

- As a clerk, I want to attach the invoice, boleto or order to an account whenever I have it, so that the account carries its paperwork.
- As a clerk, I want to attach the bank slip to the settlement I just recorded, and if the upload fails keep the settlement and retry.
- As a clerk, I want one PIX slip linked to the 5 settlements it paid, without storing the file 5 times.
- As an owner, I want to filter the accounts without receipt, without invoice, or with an amount mismatch.
- As an owner, I want a warning when the same file, invoice or transaction is already attached in the company.
- As an owner, I want the XML of a note to fill the invoice fields by itself, and invalid keys to be refused.
- As an owner, I want everything in the company's export and the legal retention respected.

## Acceptance criteria

Requirements are numbered in the order of the brief; the brief's own acceptance criteria are AC-34 to AC-42.

**1. Two targets**
- **AC-1.** Given a payable or receivable account, then a permitted member attaches **account documents** at any time, including before any payment; types: Nota fiscal, Boleto, Notinha/cupom, Contrato, Pedido, Outro.
- **AC-2.** Given a settlement, then a permitted member attaches **settlement receipts** from the settlement screen; types: Comprovante de pagamento, Recibo, Outro.
- **AC-3.** Given the file upload fails when registering a settlement, then the settlement stays saved and the user retries the upload from the settlement ("Reenviar"); a file is never partly attached.
- **AC-4.** Given an account, then its screen shows all its documents, its own plus those of its settlements, grouped by type.
- **AC-5.** Given both payable and receivable accounts, then everything here applies to both, generated accounts (from a purchase, sale, freight, etc.) and manual ones alike.

**2. Many-to-many**
- **AC-6.** Given one document, then it can be linked to several accounts and/or settlements; the file is stored once and the links are separate records.
- **AC-7.** Given a link removed from one target, then the other links and the file stay untouched; the file is removed from the UI only when its last link is gone **[Q-3]**.

**3. Files**
- **AC-8.** Accepted: PDF, JPG, PNG, HEIC, and NF-e XML; up to 20 MB per file; up to 10 files per account and per settlement (same limits as the signed contract; the 11th answers 422 on `file`).
- **AC-9.** The real type is validated by the file's bytes (magic bytes), never by the extension or the sent content type.
- **AC-10.** A SHA-256 is computed for every file.
- **AC-11.** Files are in private storage, opened only through the session or short-lived signed URLs; never public. Without permission 403, another company 404, without a session 401.

**4. Structured fields (all optional in phase 1, typed by hand, except the auto-extraction of AC-16)**
- **AC-12.** Nota fiscal: access key (44 digits, mod-11 check digit validated), number, series, issuer CNPJ/CPF, recipient CNPJ/CPF, issue date, total amount.
- **AC-13.** Boleto: digitable line (47 or 48 digits, validated), due date, amount, beneficiary; the due date and amount are **derived from the digitable line** when present.
- **AC-14.** Comprovante de pagamento / Recibo: payment date, amount, bank, transaction ID (e.g. the PIX end-to-end ID).
- **AC-15.** Notinha/cupom: date, amount, establishment name, CNPJ if present, NFC-e access key if present.
- **AC-16.** Given an NF-e XML is uploaded, then it is parsed and the access key, number, series, issuer, recipient, issue date and total are filled automatically, for notes received and for notes issued by SCVC; an invalid access key is rejected (422 on the field). The parser is the **same one** as [invoice-import](invoice-import.md) (one NF-e XML parser, with the existing safety checks).
- **AC-17.** Phase 2 (designed for, **not built**): OCR/extraction from PDFs and photos, including the NFC-e QR code, where the user only reviews. Phase 1 keeps field storage such that extracted values can be added later with a "confirmed by" step.

**5. Derived indicators and filters**
- **AC-18.** "Sem comprovante": the account has settlements and at least one **active** (non-reversed) settlement has no receipt linked.
- **AC-19.** "Sem nota fiscal": the account has no linked document of type Nota fiscal **[Q-5 for accounts that already have a fiscal note]**.
- **AC-20.** "Divergência de valor": for a receipt, its amount differs from the sum of the active settlements it is linked to (one receipt linked to 3 settlements compares against their sum) **[Q-2]**.
- **AC-21.** "Possível duplicidade": the same file hash, the same NF access key, or the same transaction ID is already linked elsewhere in the same company; a **warning, not a block**. Across features, an access key already kept by [invoice-import](invoice-import.md) (or by the company's own issued notes) counts as already present **[Q-4]**.
- **AC-22.** Filters on the accounts list: Com/Sem comprovante, Com/Sem nota fiscal, Com divergência, combined with the other filters. No flag is stored.
- **AC-23.** No home-screen card for now.
- **AC-24.** Derived values follow the data at once (attach, unlink, reversal, field edit change them with no job).

**7. Reversal**
- **AC-25.** Given a settlement is reversed, then its receipts stay linked and are shown with the label "baixa estornada"; they are excluded from the "sem comprovante" and "divergência" calculations; the settlement itself is never deleted.

**6. Permissions and audit**
- **AC-26.** Attach, edit fields and remove: the company owner and members who can register settlements (`settlement:create`); for account documents, members who can edit the account (`title:update`) may also attach. Without permission the controls are not shown and the routes answer 403. Viewing follows reading the account/settlement **[Q-6]**.
- **AC-27.** Every attach, field edit, replace, link, unlink and removal is recorded in the audit with user and timestamp (file hash, type, size, system name; never the content).
- **AC-28.** "Replace" keeps the previous file as a **prior version**, visible only to the owner.

**8. Assistant**
- **AC-29.** The assistant reads attachment metadata only: type, file name, structured fields, link targets and derived indicators; it cannot open contents and cannot attach, replace or remove (consistent with mcp-assistant Q-C).

**9. Export**
- **AC-30.** The company export includes all files and a CSV/spreadsheet with every structured field and link, generated asynchronously as a ZIP, with a notification when ready ([company-data-export](company-data-export.md)).

**10. Retention / LGPD**
- **AC-31.** Fiscal types (Nota fiscal, Boleto, Notinha/cupom, Comprovante, Recibo, Contrato) are **retained for the legal period** even after removal from the UI: a configurable constant, default 5 years from the document date, **flagged for the accountant's confirmation**. Removal hides the file, unlinks it and logs it; the physical purge runs after the period in a scheduled job **[Q-1]**.
- **AC-32.** Type "Outro" (and Pedido, if the Architect/accountant treat it as non-fiscal **[Q-1]**) is physically purged on removal.
- **AC-33.** Company deletion makes the full export available before the purge; backups expire on their own schedule, with no manual backup scrubbing.

**Brief acceptance criteria**
- **AC-34.** Attaching an NF-e XML fills all its fields automatically, and an invalid access key is rejected.
- **AC-35.** One receipt linked to 3 settlements compares its amount against their sum.
- **AC-36.** A reversed settlement keeps its receipts, labeled, and does not trigger "sem comprovante".
- **AC-37.** Uploading the same file twice in a company shows a duplicity warning.
- **AC-38.** A failed upload does not roll back the settlement.
- **AC-39.** A user without settlement permission cannot attach a receipt.
- **AC-40.** A file of another company is never accessible, by UI, API or signed URL.
- **AC-41.** The export ZIP contains the files plus a CSV with all fields and links.
- **AC-42.** Tests cover: access key and digitable line validation, XML parsing, derived indicators, permissions and tenant isolation.

## Overlap with invoice-import (c0cc6887)

- **One NF-e XML parser** serves both features (AC-16 here; AC-1/AC-2 there); the Architect owns it in `fiscal` or the kernel.
- **Same access key = possible duplicate across both:** a note imported by invoice-import and the same key attached here as a Nota fiscal (or the reverse) raises the AC-21 warning and the import's "Já importada" answer. Q-4 settles whether they become one record.
- Phase 1 keeps the two features' scopes: invoice-import keeps the fiscal record (and creates nothing else); this spec attaches documents to accounts.

## Out of scope

- OCR/extraction from PDFs and images, the NFC-e QR code (phase 2).
- Linking an NF-e to grain contracts.
- Home-screen dashboard cards.
- Manual scrubbing of backups; sending documents to partners; a mandatory attachment blocking a baixa.

## Open questions (only what the brief leaves open)

Each has a recommended default (first option); until answered the spec uses it. Technical conflicts with the code are raised separately by the Architect.

- **Q-1. Retention clock and "Pedido".** (a) The 5 years count from the document date, or from the upload date when there is no date; "Pedido" is treated as fiscal (kept) [recommended]; (b) always from the upload date; "Pedido" purged like "Outro".
- **Q-2. What a receipt is compared with.** (a) The money that actually moved in the settlement (amount + interest - discount), exact to the cent [recommended]; (b) only the settlement's amount; (c) with a tolerance of a few cents.
- **Q-3. Removing a shared file.** (a) Removing from one account only unlinks it; the file disappears (and enters retention) when its last link is removed [recommended]; (b) removing deletes it from every link after a warning.
- **Q-4. Same invoice in invoice-import and here.** (a) One record: the imported note and the Nota fiscal document are the same note, and the document links to it [recommended]; (b) two records, with the duplicity warning only.
- **Q-5. "Sem nota fiscal" on accounts that already have a fiscal note.** (a) An account generated from a sale whose NF-e the system issued, or linked to an imported note, counts as having a nota fiscal [recommended]; (b) only attached documents of the type count.
- **Q-6. Who sees the documents.** (a) Whoever can read the account/settlement (`title:read` / `settlement:read`) [recommended]; (b) only who can attach.
