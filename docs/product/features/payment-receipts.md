# Payment receipts (comprovante de pagamento) on payables and receivables

**Status:** proposed (open questions below, each with a recommended default) · **Backlog:** to be numbered by the Maestro · **Modules:** `finance` (titles and settlements; the receipts' records), `shared_kernel` (file storage, reused), `data_export` (export), `audit`, `app` (route limits); the assistant ([mcp-assistant](mcp-assistant.md)) reads the mark only · **Company kinds:** those of `finance` (`Farm`, `GrainMerchant`)

Rules reused: [file-storage](file-storage.md) and [kernel, File storage](../../../backend/crates/shared_kernel/docs/file-storage.md); the signed-contract attachment, [contract-and-partner-improvements, slice 6](contract-and-partner-improvements.md#6-signed-contract-attached) (AC-37 to AC-45) and [finance, Signed contract attached](../../../backend/crates/finance/docs/contract-attachments.md); [finance, Titles, installments, and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md); [company-data-export](company-data-export.md); user decisions of 2026-10-30 in `docs/delivery/decisions.md`.

## Problem

- User request (2026-11-05): "quero que seja possível eu adicionar o comprovante de pagamento no contas a pagar ou contas a receber."
- Today a payable or receivable (title) is paid by one or more **settlements** (baixas); the system records the date, account and amount, but not the proof (the bank's PIX/TED slip, a deposit slip, a photo of a receipt). The proof lives in WhatsApp, e-mail or paper, and is hard to find at the accountant's request or in a dispute.
- A partial payment makes several settlements on one installment, each with its own proof.

## Goals

- Attach the proof of a payment (or of a receipt of money) to the settlement it proves, and open it from the title.
- See at a glance which paid titles have no proof.
- Reuse the storage, limits, access and removal rules already decided for the signed contract, with no new file rule.

## Decisions proposed (recommended defaults, to confirm)

| # | Topic | Recommended default |
|---|---|---|
| Q-1 | Where the receipt attaches | to each **settlement** (baixa); the title shows all of its settlements' receipts together |
| Q-2 | Before the payment is recorded | not allowed: a receipt needs a settlement; the settlement form takes the file in the same screen (saved right after the baixa) |
| Q-3 | Formats, size, count | as the signed contract: PDF or photo (JPEG, PNG, WebP) up to 20 MB (photo 10 MB as in the kernel), up to 10 files per settlement; no video |
| Q-4 | Mark and filter | "Com comprovante" / "Sem comprovante" on each settlement and on the title; a filter on the titles list; no home count |
| Q-5 | Permissions | attach and remove: owner or `settlement:create`; view: owner or `settlement:read` |
| Q-6 | The assistant (MCP) | reads the mark and the file's system name, type and size; never opens or attaches a file |
| Q-7 | Export | every receipt not removed goes in the company's .zip |
| Q-8 | LGPD, purge and backups | deleted with the settlement or the company; copies in the backups end with the backup rotation |
| Q-9 | Reversal (estorno) of a settlement | the receipts are deleted with it |

## User stories

- As a financial clerk, I want to attach the bank's proof when I record a payment, so that the proof stays with the payment.
- As an owner, I want to see which paid payables have no proof, so that I chase them before the accountant asks.
- As a clerk of a partially paid installment, I want one proof per partial payment, so that each amount has its slip.
- As an owner, I want to open a proof from the title without leaving the system, logged in only.
- As an owner leaving the platform, I want the proofs in my export, and as the company, I want a wrongly attached file removable for good.

## Acceptance criteria

- **AC-1.** Given a settlement of a payable or a receivable, then a member who may attach (Q-5) sends a receipt as a PDF or a photo (JPEG, PNG, WebP), up to 10 files per settlement; the 11th answers 422 on `file` ("A baixa aceita no máximo 10 comprovantes."). Videos are refused with the kernel's message for the type.
- **AC-2.** Given the file's type is read from its bytes (a text file named `x.pdf` is refused, 422 `invalid` on `file`), a PDF above 20 MB or a photo above 10 MB answers 422 on `file` ("O arquivo passa de 20 MB." / "A foto passa de 10 MB.") without reading past the limit, and nothing is stored. Photos are reduced on the device and lose GPS/phone data as in the kernel rules.
- **AC-3.** Given a title with a settlement, then the title shows, per settlement, its receipts with the system's name `comprovante-<n>-<settlement date>.<ext>` **[assumption; the Architect confirms the rule: the original file name is never stored, as the contract's D-1]**, type, size, who attached it and when; a member who may view opens or downloads it. No URL opens it without the session; without permission 403; another company 404; without a session 401.
- **AC-4.** Given a settlement without a receipt, then it shows "Sem comprovante"; with at least one, "Com comprovante". A title shows "Sem comprovante" when **any** of its settlements has none, "Com comprovante" when it has settlements and all have one, and neither mark when it has no settlements. The titles list has a filter "sem comprovante" / "com comprovante", combined with its other filters (kind, partner, status, period). **[Q-4]**
- **AC-5.** Given a settlement with no money movement (the barter offset, "Compensado na troca"), then it takes no receipt and shows no mark.
- **AC-6.** Given a member without the permission to attach, then the attach and remove controls are not shown and the routes answer 403; the settlement and its receipts stay readable to whoever has `settlement:read`.
- **AC-7.** Given a member who may attach removes a receipt, then the file is deleted for good (no trash), the settlement shows "Comprovante removido por {nome} em {data}", and the audit records who, system name, type, size and SHA-256, never the content or an original name.
- **AC-8.** Given the reversal (estorno) of a settlement, then its receipts are deleted for good in the same operation and the audit keeps the record as in AC-7 **[Q-9]**; given a removed title, its receipts go with it.
- **AC-9.** Given a title that is paid (all installments settled), then receipts can still be added, viewed and removed (the slip often arrives late). Given a **generated** title (from a purchase, sale, freight, etc.), receipts work exactly as for a manual one.
- **AC-10.** Given an upload cut by a drop of the connection, then nothing is stored, the settlement and its other receipts stay, and "Reenviar" is offered; a file is never partly attached. The same bytes sent twice to one settlement answer with the existing receipt, not a duplicate (safe "Reenviar").
- **AC-11.** Given the settlement form, then the user may pick the file(s) in the form; the settlement is saved first, then each file uploads on its own with its progress; if a file fails, the settlement stays saved and "Reenviar" appears on it (the baixa is never lost for a file). **[Q-2]**
- **AC-12.** Given the company's export, then every receipt not removed is in the .zip, organized by title and settlement, streamed as the stored files of the other modules ([company-data-export](company-data-export.md)); given the company purge, the receipts' objects are deleted with the company's prefix, as the storage rules say.
- **AC-13.** Given the assistant (MCP), then a read of titles and settlements returns for each settlement `receipt_count` and the receipts' system name, type and size (no content, no link); the assistant cannot attach, replace or remove a receipt (files go through the screens, as Q-C of the assistant's spec); the removal or reversal previews of AC-34/AC-35 say "os comprovantes anexados serão apagados" when there are receipts.
- **AC-14.** Given a reader of the list without `settlement:read`, then the mark is not shown (no information about settlements leaks); another company's titles never count.
- **AC-15.** Given a closed period or an account reconciliation, nothing in them changes: attaching a receipt never changes amounts, dates, status or the account's balance.

## Out of scope

- Reading the receipt (OCR) to fill or check the amount, date or bank; matching it to the bank statement.
- Sending the receipt to the partner by e-mail or WhatsApp; a public or pre-signed link.
- A receipt for a title with no settlement ("pagamento futuro"/scheduled slip) — see Q-2.
- A typed receipt date or number; the upload date is enough.
- A mandatory receipt (blocking the baixa without one) and a home-screen count — see Q-4.
- Videos; attaching in bulk to many settlements at once.
- Digital certificate or signature validation of the receipt.

## Open questions

Each has a recommended default (the first option); until answered, the spec uses it.

- **Q-1. Title or settlement.** (a) per settlement, with the title showing all [recommended: partial payments each get their proof]; (b) per title only; (c) both.
- **Q-2. Before the payment is recorded.** (a) no; the settlement form takes the file with the baixa [recommended]; (b) yes, on the title, then linked to the baixa later.
- **Q-3. Format, size, count.** (a) as the contract: PDF or photo, 20 MB, 10 per settlement [recommended]; (b) smaller (5 files).
- **Q-4. Mark, filter, count.** (a) mark and filter on the titles list, no home count [recommended]; (b) also a "Resumo" card for paid titles without proof as for contracts; (c) only the mark.
- **Q-5. Who attaches.** (a) owner or `settlement:create` [recommended]; (b) also whoever has `title:update`; (c) anyone who reads.
- **Q-6. Assistant.** (a) sees the mark and names only [recommended]; (b) sees nothing; (c) attaches too through an upload link (later).
- **Q-7. Export.** (a) in the .zip [recommended]; (b) listed in the .zip index but the files not included.
- **Q-8. LGPD and backups.** (a) delete on removal/purge; backup copies end with the rotation, written in the privacy notice [recommended]; (b) also purge the backups by hand on request.
- **Q-9. Reversal.** (a) receipts deleted with the settlement [recommended]; (b) kept on the title as "baixa estornada" evidence.

## For the team

- Software Architect: where the records live (`finance`), the key `finance/<company_id>/<id>`, the file-name rule, the `signed`-like mark query (`receipt=true|false` on `GET /titles`), the route limits (as the contract's: 21 MB body, 10 min, slow-body stop), the audit shape, and the reversal/removal cascade.
- Product Designer: the attach control in the settlement form and on the title, the marks, the filter and the empty states.
- QA: isolation by company, permission 403/404/401, limits, cut upload, duplicate bytes, cascade on reversal and title removal, export and purge, assistant read without content.
