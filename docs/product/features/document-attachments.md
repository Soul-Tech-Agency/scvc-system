# Document attachments on payables and receivables (anexos de documentos)

**Status:** ready for the Architect's schema proposal (the user's brief is canonical; Q-1..Q-6 answered 2026-11-05) · **Backlog:** to be numbered by the Maestro · **Supersedes:** the first draft of this file, `payment-receipts.md` (1a231f70), whose Q-1..Q-9 are **answered by the brief** (table below) · **Modules:** `finance` (accounts, installments, settlements, the documents and their links), `shared_kernel` (file storage, reused), `fiscal` (NF-e XML parser, shared), `data_export`, `audit`, `app` (retention job); the assistant ([mcp-assistant](mcp-assistant.md)) reads metadata only · **Company kinds:** those of `finance` (`Farm`, `GrainMerchant`)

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
- **AC-7.** Given a link removed from one target, then the other links and the file stay untouched; the file is removed from the UI only when its last link is gone **[AC-45]**.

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
- **AC-19.** "Sem nota fiscal": the account has no linked document of type Nota fiscal **[AC-47]**.
- **AC-20.** "Divergência de valor": for a receipt, its amount differs from the sum of the active settlements it is linked to (one receipt linked to 3 settlements compares against their sum) **[AC-44]**.
- **AC-21.** "Possível duplicidade": the same file hash, the same NF access key, or the same transaction ID is already linked elsewhere in the same company; a **warning, not a block**. Across features, an access key already kept by [invoice-import](invoice-import.md) (or by the company's own issued notes) counts as already present **[AC-46]**.
- **AC-22.** Filters on the accounts list: Com/Sem comprovante, Com/Sem nota fiscal, Com divergência, combined with the other filters. No flag is stored.
- **AC-23.** No home-screen card for now.
- **AC-24.** Derived values follow the data at once (attach, unlink, reversal, field edit change them with no job).

**7. Reversal**
- **AC-25.** Given a settlement is reversed, then its receipts stay linked and are shown with the label "baixa estornada"; they are excluded from the "sem comprovante" and "divergência" calculations; the settlement itself is never deleted.

**6. Permissions and audit**
- **AC-26.** Attach, edit fields and remove: the company owner and members who can register settlements (`settlement:create`); for account documents, members who can edit the account (`title:update`) may also attach, **and only attach**: replacing, editing fields, unlinking and linking an existing document stay with the owner and `settlement:create` (confirmed by the PO, 2026-11-06, closing ADR 0016 Decision 8's open point; the code already works this way). Without permission the controls are not shown and the routes answer 403. Viewing follows reading the account/settlement **[AC-48]**.
- **AC-27.** Every attach, field edit, replace, link, unlink and removal is recorded in the audit with user and timestamp (file hash, type, size, system name; never the content).
- **AC-28.** "Replace" keeps the previous file as a **prior version**, visible only to the owner.

**8. Assistant**
- **AC-29.** The assistant reads attachment metadata only: type, file name, structured fields, link targets and derived indicators; it cannot open contents and cannot attach, replace or remove (consistent with mcp-assistant Q-C).

**9. Export**
- **AC-30.** The company export includes all files and a CSV/spreadsheet with every structured field and link, generated asynchronously as a ZIP, with a notification when ready ([company-data-export](company-data-export.md)).

**10. Retention / LGPD**
- **AC-31.** Fiscal types (Nota fiscal, Boleto, Notinha/cupom, Comprovante, Recibo, Contrato) are **retained for the legal period** even after removal from the UI: a configurable constant, default 5 years from the document date, **flagged for the accountant's confirmation**. Removal hides the file, unlinks it and logs it; the physical purge runs after the period in a scheduled job **[AC-43]**.
- **AC-32.** Type "Outro" (Pedido is retained, AC-43) is physically purged on removal.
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
- **Same access key = possible duplicate across both:** a note imported by invoice-import and the same key attached here as a Nota fiscal (or the reverse) raises the AC-21 warning and the import's "Já importada" answer. AC-46 makes them one record.
- Phase 1 keeps the two features' scopes: invoice-import keeps the fiscal record (and creates nothing else); this spec attaches documents to accounts.

## Out of scope

- OCR/extraction from PDFs and images, the NFC-e QR code (phase 2).
- Linking an NF-e to grain contracts.
- Home-screen dashboard cards.
- Manual scrubbing of backups; sending documents to partners; a mandatory attachment blocking a baixa.

## Open questions

None open. Q-1..Q-6 of the earlier version were **answered by the user on 2026-11-05** (all option (a), with refinements) and are now AC-43 to AC-48 and the amendments below. Technical conflicts with the code are raised separately by the Architect.

## Answered questions (user, 2026-11-05)

- **AC-43 (was Q-1, retention).** The legal retention counts 5 years from the document date, or from the upload date when the document has no date. **"Pedido" is retained too** (proof of the commercial agreement); only "Outro" is purged on removal. Amends AC-31 and AC-32. Rejected: always from upload; purging Pedido on removal.
- **AC-44 (was Q-2, divergence).** "Divergencia de valor" compares the receipt's amount with the amount **effectively paid** (value + "juros e multa" - desconto; a settlement has a single "juros e multa" field) of the settlement, to the cent, as a warning only; a receipt linked to several settlements compares with the **sum of their effective amounts**. Amends AC-20 and AC-35. Rejected: settlement value only; a tolerance.
- **AC-45 (was Q-3, shared file).** Removing a document from one target only unlinks it; the file enters legal retention when its **last** link is removed. Confirms AC-7. Rejected: removing from all links.
- **AC-46 (was Q-4, one invoice record).** Attaching an NF whose access key already exists in "Importar notas" ([invoice-import](invoice-import.md)) **links the attachment to the existing record** (one record). The duplicity warning (AC-21) stays for cases not identifiable by key (same file hash, same transaction ID). Rejected: two records with a warning.
- **AC-47 (was Q-5, "Sem nota fiscal").** The indicator is derived from **all sources**: an NF-e issued by the system, an imported note linked to the account, or an attachment of type Nota fiscal. Amends AC-19. Rejected: attachments only.
- **AC-48 (was Q-6, who sees documents, and the payroll exception).** Whoever can see the account or settlement sees its documents, **except** accounts of the **payroll category** (guides, payslips): their documents, receipts and fields follow the **"Folha" permission** of [payroll](payroll.md), so individual salaries are not exposed through attachments; the owner always sees. Without Folha such documents are hidden from the account screen, the list filters and counts, the export of non-owners, and the assistant's metadata (AC-29); the account itself stays visible as any payable. Amends AC-26 (viewing). Rejected: only who can attach.

## Product decisions from the design review (PO defaults, 2026-11-05; confirmed by the user, decisions D:322 with the indicators condition and D:327, as recorded in the Phase 0 review, row P-063)

Raised by the Product Designer (`inbox/reports/design-attachments.md`); decided by the PO as defaults, none contradicts a user decision. Flagged for the user at the end.

- **AC-49 ("Com comprovante").** "Com comprovante" means the account has settlements and **every** active (non-reversed) settlement has at least one receipt; it is the exact complement of "Sem comprovante" among accounts with settlements (AC-18). An account with no settlements is in neither; an account whose only settlements are reversed is in neither; a barter compensation does not count (ADR 0016 D-1).
- **AC-50 ("Sem nota fiscal" is not a row marker).** "Sem nota fiscal" is a **list filter and an indicator on the account page** (AC-19, AC-22), not a marker drawn on every list row; "Sem comprovante" and "Divergencia" may show as row markers.
- **AC-51 (payroll documents without Folha).** For an account of the payroll category, a member without the Folha permission sees the account as any payable but **no documents section, no line and no count** that reveals documents exist (silent); the owner and Folha holders see them (AC-48). **Condition (user, 2026-11-05):** the indicators and filters ("sem comprovante", "sem nota fiscal", "divergencia") are **always computed over all documents, including the ones restricted to Folha**; payroll-category accounts are not left out of them (AC-58).
- **AC-52 (receivable and payable together).** One document may be linked to a payable and a receivable at once (e.g. a boleto, a receipt covering both sides); each link is its own record and unlinking one leaves the other (AC-7). Permission is checked per target. **A new document sent to several targets** needs the attach right on each one, not the link right: the member supplies the file, so nothing already in the company is opened to them (ADR 0016 Decision 8). **An existing document** follows AC-60, also when the upload names several targets.
- **AC-53 ("Descricao").** Types Contrato, Pedido and Outro have an optional free **"Descricao"** field (up to 200 characters), treated as personal free text like the original file name: shown to who sees the document, searchable, exported in the CSV (AC-30), never written in log lines.
- **AC-54 (original file name, user decision 2026-11-05, ADR 0016 D-4).** Every attached file keeps the **original file name** as visible and searchable information beside the standardized download name; it is personal free text (audit, export, no log lines). For signed-contract attachments see [contract-and-partner-improvements](contract-and-partner-improvements.md) AC-47a.
- **AC-55 (company deletion, ADR 0016 D-2 and Amendment 1).** The retained documents leave with the full export; the company stays blocked until the .zip is downloaded and the download is recorded, and only then are the documents purged ([company-data-export](company-data-export.md) AC-17 to AC-21). Refines AC-33.
- **AC-56 (barter, ADR 0016 D-1).** A settlement that is a barter compensation does not count as "sem comprovante"; the compensated account shows the link to the barter record as its proof.

**Was flagged for the user:** AC-51 (silent vs a visible "restricted" line for payroll documents); the user confirmed the defaults (D:322, with the indicators condition, and D:327; recorded as confirmed in the Phase 0 review of 2026-11-27, row P-063).

## Stock rule (user, 2026-11-05)

- **AC-57.** Attaching a document, a Nota fiscal included (by hand or by its XML), linking it to an account, settlement, purchase or freight, unlinking or replacing it, **never moves stock** (no entry, exit or adjustment, no change to stock balances). Stock changes only through its own flows: receiving (ticket), pickup and transfer. The same rule binds [invoice-import](invoice-import.md) AC-34, so an old note kept as history never creates a grain entry, even if linked to a purchase later. A stock test covers attach, link, unlink and replace leaving `inventory` untouched.
- **AC-58.** Given a payroll-category account with documents restricted to Folha, then a member **without** Folha sees the **correct** indicators and filter results for it (e.g. it is not "Sem nota fiscal" or "Sem comprovante" when a restricted document covers it, and "Com divergencia" shows when a restricted receipt differs), while seeing no document, name, field, count or link; the owner and Folha holders see the same indicators plus the documents. The indicators are derived (AC-24) over every document of the account regardless of the viewer's permission. A test covers a member without Folha: indicators correct, no restricted content in the UI, API, export or assistant.
- **AC-59 (accepted risk, Folha and duplicates).** Given a member without Folha attaches a Nota fiscal whose access key is held by a document in a Folha-restricted (payroll-category) account, then the answer is **"nota ja registrada em conta restrita"** and nothing is linked or shown beyond that. It reveals only that such a note exists in the company, no account, partner, amount or document. This is an **accepted risk** of AC-46 (one record per access key) combined with AC-48; recorded for the Architect and QA [Security], who confirm the wording leaks nothing else.

## Linking an existing note by its key (PO decision, 2026-11-06, ADR 0016 Erratum 1, option 1)

- **AC-60.** Given a Nota fiscal whose access key is already held by a document of the company, then what the member may do depends on the proof they hold. Rejected: letting the attach right link on the key alone, because anyone who reads a key on a DANFE could then open a document whose other links they cannot see; linking and hiding the document from the caller. Refines AC-46 for a member without the link right: there is still one record per key, and the link waits for someone who has the right. The member who only attaches may need to ask for help to put a paper DANFE of an attached note on a second account. **The user is informed and may override this default.**
  - **The same content** (same signed digest or same bytes): the attach right is enough; the document links to the account (AC-26, AC-46).
  - **No proof** (a typed key, or a photo or PDF of the DANFE), or **a different XML**: linking needs the link right (the owner or `settlement:create`).
  - **Without the link right, no proof:** nothing is kept or linked, and the answer is "Esta nota já está anexada em outro registro. Nada foi guardado. Peça ao dono da empresa ou a quem registra baixas para ligá-la a esta conta." It names no account, partner, amount or document.
  - **Without the link right, a different XML:** nothing is kept or linked, there is no offer to link, and the answer is "O conteúdo deste XML é diferente da nota já cadastrada com esta chave. Nada foi guardado. Se a nota é a mesma, peça ao dono da empresa ou a quem registra baixas para ligá-la a esta conta."
  - **With the link right:** nothing changes, including the offer to link on a different XML.
  - **A key held in a restricted account:** AC-59 comes first, for every member without Folha.
  - **The account's indicators:** an account refused here stays "Sem nota fiscal" until someone links the note (AC-47).
