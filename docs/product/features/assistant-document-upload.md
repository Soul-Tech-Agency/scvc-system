# Assistant document upload

**Status:** S1 ready · S2 ready · S3 (link an existing document) blocked by Q-5 · **Modules:** the assistant (`mcp`: a new link tool), `frontend` (an attach page behind the login), `finance` (account documents, settlement receipts, signed contract copies; existing routes), `audit` · **Company kinds:** every kind that has `finance` · **Backlog:** to be numbered by the Maestro · **Target file:** `docs/product/features/assistant-document-upload.md`

Rules reused (not repeated here): [document-attachments](document-attachments.md) (account documents and settlement receipts: types, sizes, 10 per target, fields, indicators, duplicates, permissions AC-26, payroll AC-48/AC-51, retention, a reversed settlement), [finance, Signed contract attached](../../../backend/crates/finance/docs/contract-attachments.md), [mcp-assistant](mcp-assistant.md) (P-6 preview before every write, P-7 content is data, AC-40 "via assistente", AC-42 limits, the employee-partner rule), [ADR 0016](../../adr/0016-document-attachments.md) Decision 11, [ADR 0018](../../adr/0018-invoice-import.md) Decision 11 (the import's upload link, the pattern reused), [ADR 0001](../../adr/0001-mcp-server.md). Technical study: Architect's feasibility report (`inbox/reports/prancheta-assistant-upload-feasibility.md`, 2026-11-09), option C1 (and C2 for S3).

## Problem

"Expor no conector MCP uma operação de upload de documento/comprovante (título, baixa e via assinada de contrato), para os anexos poderem ser feitos sem a tela" (user, 2026-11-09).

Today [fact]: the assistant reads attachment metadata only and cannot attach (document-attachments AC-29; ADR 0016 Decision 11 keeps every upload route `closed` to it); files never pass through the chat (mcp-assistant Q-C).

Technical limit [fact, Architect 2026-11-09]: the MCP connector has no file channel (JSON arguments, a stateless server, a 1 MiB cap), and the model doesn't hold the original bytes of a file attached to the conversation (it gets text and images), so it can't send a receipt faithfully. Sending a local file straight from Claude on the member's PC is not possible through the connector today.

## Decisions (user, 2026-11-09, "todas ★")

| # | Decision | How it is built | Status |
|---|---|---|---|
| Q-1 (a) | The file goes outside the conversation | **A link to an attach page behind the member's login, on every client** (claude.ai, Desktop, Code, phone), as the invoice import. Sending the local file directly is a **future evolution, only if the MCP gains a file channel** (then re-studied; Architect option A) | confirmed; mechanism by the Architect's study |
| Q-2 (a) | One confirmation for a batch, not one per file | The confirmation is the member's "Anexar" on the page: one tap for all the files chosen there | confirmed |
| Q-3 (a) | Only attaching a new file (type and fields); replace, unlink, link an existing document, edit fields, and remove stay on the screens | the link tool and the page attach only | confirmed |
| Q-4 (a) | Targets: account, settlement, purchase/sale contract signed copy. Tasks and sócio contracts: not now | | confirmed |

Q-3 (a) explicitly kept "link an existing document" on the screens, so the Architect's C2 (the assistant linking a document already in the system to other accounts or settlements) is **not** included: it is Q-5 below.

## Users and outcome

The member tells the assistant "anexe o comprovante do PIX na baixa da parcela 2 da conta da RK" or "anexe a via assinada do contrato 004/2026"; the assistant finds the target, answers a link, and the member, on the page it opens (already pointing at that target), picks the file(s) and taps "Anexar". No navigation through the account, settlement, or contract screens.

## Targets

| Target | Types | Files | Who may attach |
|---|---|---|---|
| Account (payable or receivable, manual or generated: document-attachments AC-5) | Nota fiscal, Boleto, Notinha/cupom, Contrato, Pedido, Outro | as the screen (ADR 0016: PDF 20 MB, JPEG/PNG 10 MB, NF-e XML 1 MB); 10 per account | owner, `settlement:create`, or `title:update` (attach only) — AC-26 |
| Settlement (baixa) | Comprovante de pagamento, Recibo, Outro | same; 10 per settlement; not on a reversed settlement | owner or `settlement:create` |
| Purchase or sale contract | the signed copy | PDF 20 MB; photo JPEG/PNG/WebP 10 MB; 10 per contract | owner or `contract:update` |

## Slices

| Slice | What | Depends on | Status |
|---|---|---|---|
| S1 | The link and the attach page for accounts and settlements (AC-1 to AC-13) | the production upload incident closed before release (AC-13) | ready |
| S2 | The same for the signed contract copy (AC-14) | S1's page and tool | ready |
| S3 | The assistant links an existing document to other targets (C2) | Q-5 | blocked |

## Acceptance criteria

Example: receivable "Venda soja RK" (partner RK), installment 2, settled with R$ 50.000,00 on 03/10/2026 on "Sicredi PJ"; a file `pix-rk-0310.pdf` (180 KB) on the member's phone.

### S1 — Accounts and settlements

- **AC-1** Given a member on a connection with full access, when they ask the assistant to attach a file to an account or a settlement, then the assistant finds the target in the active company and answers a link with: "Abra o link, escolha o arquivo e toque em Anexar. O arquivo não passa pelo chat." [wording: proposal; final by the Product Designer]. Creating the link stores nothing and changes nothing.
- **AC-2** When the request matches more than one target ("o comprovante da RK" with several settlements), the assistant lists the candidates (partner, title, installment, amount, date) and asks; it never picks one by itself and never makes a link for a target the member didn't name or confirm.
- **AC-3** One link points at one kind of target (accounts or settlements) and at 1 to 50 targets of the company, e.g. the 5 settlements one PIX receipt covers; it may suggest the document type (e.g. Comprovante de pagamento), which the member can change on the page.
- **AC-4** The assistant refuses to make the link, with the system's message and no link, when: the target doesn't exist, is removed, or belongs to another company (as not found); the member lacks the attach right on it (403's meaning, e.g. "Você não tem permissão para anexar arquivos nesta baixa."); the settlement is reversed (the screen's `settlement_reversed` message); the target is an employee's account or settlement and the assistant's employee rule applies (as in its other writes); the account is in the payroll category and the member lacks "Folha" (and then the assistant doesn't reveal that documents exist, AC-51).
- **AC-5** The link carries no secret: it opens only behind the member's login; anyone else, or the member without the right, sees nothing of the target (403/404 as the screens). It shows the company it belongs to ("Empresa: {nome}") and works in that company even if the member's screen was on another.
- **AC-6** The page shows, before "Anexar", each target in words (e.g. "Baixa de R$ 50.000,00 de 03/10/2026 · parcela 2 · Venda soja RK · RK"; "Conta a pagar Energia · Copel"), the document type, the structured fields of the type (document-attachments AC-12 to AC-16; an NF-e XML fills its own), and, per chosen file, its name, type, and size. This is the preview; "Anexar" is the single confirmation for every file chosen there (Q-2).
- **AC-7** Everything after "Anexar" is the screen's attach, unchanged: types and sizes read from the bytes, the 10-per-target limit, the duplicate warning and its choices, "Divergência de valor", the standardized name with the original name kept (AC-54), indicators ("Sem comprovante" stops counting that settlement), retention, export, purge; a failed or cut upload stores nothing and the page offers "Tentar de novo" (document-attachments AC-3).
- **AC-8** The page attaches only new files (Q-3): it doesn't replace, unlink, link an existing document, edit fields of an existing one, or remove.
- **AC-9** After the member says it is done, the assistant confirms by reading the target's documents (metadata only, as today) and says which files are there; it never claims a file was attached without that read.
- **AC-10** The assistant still cannot open, download, or read the content of stored files (document-attachments AC-29 stays for reading).
- **AC-11** Audit: the attach is the member's, recorded as any screen attach (user, time, file hash, type, size, system name; never the content) [proposal, following the Architect: no "via assistente" mark, since the member uploads on the page]; the link tool's use is in the assistant's logs (tool, connection, result, never the arguments).
- **AC-12** Limits: making a link counts in the assistant's 60 calls per minute and not as a write (it writes nothing).
- **AC-13** Release: S1 and S2 ship only after the production upload incident (503 on uploads, SRE) is closed; while uploads fail, the page shows the screen's error and "Tentar de novo", and the assistant never says it worked.

### S2 — Signed contract copy

- **AC-14** Given a purchase or sale contract of the company (open or closed), when the member asks the assistant to attach its signed copy, then AC-1, AC-2, AC-4 to AC-13 apply with one contract per link, the contract named on the page ("Contrato de venda 004/2026 · Agro Comércio"), the contract's rules (owner or `contract:update`; PDF 20 MB, photo JPEG/PNG/WebP 10 MB; 10 per contract; the same bytes twice keep one copy), and the contract's existing "signed" mark and home count updating as on the screen. Sócio contracts are not included (Q-4).

### S3 — Link an existing document (blocked by Q-5)

Criteria after the answer.

## Open questions for the user

**Q-5 — May the assistant link a document already in the system to other accounts or settlements?** Example: the PIX receipt is already on one baixa and covers 5 baixas; the member asks the assistant to link it to the other 4. It needs no file (nothing is copied; the same file is linked), so it works with no page at all, and even while uploads are failing. Q-3 (a) left it on the screens.
- (a) ★ Yes, link only, with the assistant's preview (the document: type, name, date; each target: partner, installment, amount, date; "O mesmo arquivo fica ligado a N contas/baixas; nada é copiado.") and confirmation, marked "via assistente" in the audit; unlink stays on the screen. Same permission as the screen's link (owner or `settlement:create`, document-attachments AC-60).
- (b) Yes, link and unlink.
- (c) No, keep Q-3 (a) as is.
Recommendation: (a). It is the truly screen-free part, covers the common "one receipt, several baixas" case, and adds no file risk.

## Future evolution (not in scope)

- Sending a local file directly from Claude on the member's PC, with no page: only if the MCP connector gains a channel for files (re-study the Architect's option A then).
- Tasks' and sócio contracts' attachments through the same link (Q-4).
- An antivirus on uploads is a platform decision for the screens and the assistant alike, not part of this spec.

## Next owners

Software Architect (ADR delta to 0016 Decision 11 and 0018 Decision 11: the link tool, the page's parameters), Product Designer (the attach page and its states: no company access, no permission, reversed settlement, duplicate, limit, upload failure; the wording), frontend and `mcp` developers, QA (isolation, permissions, the employee and payroll rules, link without session), SRE (the upload incident before release).
