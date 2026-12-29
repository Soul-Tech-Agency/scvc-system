# Correction letter (CC-e) for an issued NF-e

**Status:** slice 1 built, except the assistant (AC-16 to AC-18, AC-20: the operation stays closed until `mcp` has its enricher); slice 2 ready (user answers 2026-12-16: Q-1, Q-2, Q-6 (nfe) as recommended; every text approved, Q-12 (nfe)) · **Backlog:** #16 · **Modules:** `fiscal`; `app` (the 5-minute check, the assistant's class); `mcp` (the enricher); `data_export` (reads `fiscal`'s export page, no change of its own); frontend · **Company kinds:** `Farm`, `GrainMerchant`

Rules today: [fiscal, Issuing a note for a sale](../../../backend/crates/fiscal/docs/issuing.md#issuing-a-note-for-a-sale) (cancel, the lost answer of #94, the SEFAZ task), [fiscal, invoices](../../../backend/crates/fiscal/docs/invoices.md) (`IssueStatus`, files, audit personal fields), [fiscal, integration](../../../backend/crates/fiscal/docs/integration.md) (data export), [mcp-assistant](mcp-assistant.md) AC-36, AC-36a, AC-38a, Q-17; [ADR 0004](../../adr/0004-mcp-full-access.md) (`fiscal_invoice_correct`, still `PENDING`). The CC-e's own rules below are decided (2026-12-16); the developer moves them into a new section of `fiscal/docs/issuing.md` as they are built.

**No accountant dependency.** A CC-e carries no CFOP, CST, or rate: only a free text and the note's key. It can be built and tested in homologation now.

## Problem

After a note is authorized, the clerk finds a mistake that doesn't change any value: the carrier's name, a plate, the address complement, a word in the additional information, the product's description. Today the only way out is to cancel the note (within SEFAZ's deadline) and issue another one, which is slow while the truck waits and impossible after the cancellation deadline. The law allows a correction letter (Carta de Correção Eletrônica, event 110110) for these cases.

Who has it: the office clerk who issues notes (cerealista and farm), and the owner, who answers to the accountant.

## What the law allows (legal facts, not product rules)

- A CC-e corrects only an **authorized** note. It **cannot** correct: the values that set a tax (base, rate, quantity, price, value of the operation or of a tax); data that changes the issuer or the recipient (who they are); the date of issue or of departure (Convênio SINIEF s/n 1970, art. 7, §1-A). The system can't read the text to check this: it shows the warning and SEFAZ registers what is sent.
- Each new CC-e of a note **replaces** the previous ones: it must carry every correction, old and new. SEFAZ accepts at most **20** per note (the event's sequence number 1 to 20).
- The text has **15 to 1,000** characters. The XML carries a fixed legal text (the "condição de uso"), put by the engine, never typed.
- SEFAZ sets the deadline; past it, SEFAZ refuses with its own message.
- The DANFE doesn't change; the event's XML (`procEventoNFe`) must be kept with the note.

## User stories

- **US-1.** As an office clerk, I want to send a correction letter for an authorized note, so that a wrong carrier, plate, or text is fixed without cancelling the note while the truck waits.
- **US-2.** As an office clerk, I want the new letter to start from the text of the letter in force, so that I don't lose an earlier correction (each letter replaces the others).
- **US-3.** As an owner, I want every letter, its text, who sent it, and SEFAZ's answer kept and audited, so that I can show the accountant what was corrected.
- **US-4.** As a member using the assistant, I want to ask it for a correction letter and see exactly what goes to SEFAZ before confirming, so that nothing is sent without my check.
- **US-5.** (slice 2, Q-2 (nfe)) As an office clerk, I want a printable PDF of the letter, so that I send it to the buyer and the carrier with the DANFE.

## States

A note's correction letter (`InvoiceCorrection`, name for the Architect) has its own state; **the note's status doesn't change**.

| Letter state | Shown as | When | Effect on the note |
|---|---|---|---|
| `Sending` | "Enviando à SEFAZ" | from the sequence number taken until SEFAZ's answer is saved; also when the answer was lost | the note stays `Authorized`; no other letter for it while this one has no answer (AC-9) |
| `Registered` | "Registrada" | SEFAZ registered the event (cStat 135 or 136) | stays `Authorized`; the note shows "Com carta de correção" and the latest registered letter as "em vigor"; the older ones are "substituídas" |
| `Rejected` | "Recusada pela SEFAZ" | SEFAZ refused it (e.g., past the deadline) | stays `Authorized`; nothing in force changes; the next letter takes the same sequence number, because SEFAZ discards a refused event (NT 2011.003, 4.8.9); only a refusal for a duplicate (cStat 573) keeps the number |

- Nothing outside `fiscal` changes: not the sale, the receivable, the stock, nor `finance`'s projection of the note (its `FiscalNoteChanged` status stays `active`; whether a letter publishes the event at all is for the Architect, with ADR 0016 Decision 6).

## Acceptance criteria

All point to [fiscal, issuing](../../../backend/crates/fiscal/docs/issuing.md) and [invoices](../../../backend/crates/fiscal/docs/invoices.md) unless noted; the rule texts move there once decided.

### Slice 1: send, keep, and audit a letter

- **AC-1** Given an `Authorized` note and a member who is an owner or has `invoice:update`, as cancel (Q-1 (nfe)), when he sends "Carta de correção" with a text of 15 to 1,000 characters, then the system takes the note's next sequence number, signs the event with the company's certificate, sends it to SEFAZ in the **note's own environment** (as cancel does), and saves the answer; on cStat 135 or 136 the letter is `Registered` with its protocol, date, and the event's XML.
- **AC-2** Given a note `Processing`, `Rejected`, `Denied`, or `Canceled`, when someone sends a letter, then 422 `invoice_not_correctable`: "Só uma nota autorizada pela SEFAZ pode receber carta de correção." and nothing is sent.
- **AC-3** Given a note marked with a cancellation sent without an answer (#94), when someone sends a letter, then 422 `invoice_not_correctable` with the same text, and nothing is sent until the mark is resolved.
- **AC-4** Given a text under 15 or over 1,000 characters after trimming, or with a control character (a line break included: the field is one line in the XML; text approved 2026-12-16), then 422 `invalid` on `text`: "A correção precisa ter de 15 a 1.000 caracteres, em uma só linha." Given a character outside SEFAZ's schema (from the space to `ÿ`), then 422 `invalid` on `text`, no number taken: "A correção tem um caractere que a SEFAZ não aceita: {caractere}. Troque ou apague." The dialog changes curly quotes, long dashes, and the ellipsis to the plain ones in the field, before the user sends.
- **AC-5** Given the dialog opens on a note with a letter in force, then the text field comes filled with that letter's text and the dialog says: "Esta carta substitui as anteriores. Mantenha no texto todas as correções que ainda valem." With no letter in force, the field is empty.
- **AC-6** The dialog always shows, before sending: "A carta de correção não pode corrigir valores, quantidades, preços, impostos e suas bases, quem é o emitente ou o destinatário, nem a data de emissão ou de saída. Para isso, cancele a nota, se ainda estiver no prazo." and the environment line of AC-36a ("Ambiente: produção. A nota tem valor fiscal." / "Ambiente de homologação: ...").
  A note of more than 30 days also shows "Esta nota tem mais de 30 dias. A SEFAZ pode recusar a carta; se recusar, o motivo aparece aqui." (**proposed**); the system never refuses it for its age.
- **AC-7** Given a note whose sequence number 20 is taken (a refused letter doesn't take one, except for cStat 573), when someone sends another, then 422 `correction_limit_reached`: "Esta nota já tem 20 cartas de correção, o limite da SEFAZ. Para outra mudança, cancele a nota, se ainda estiver no prazo." and nothing is sent.
- **AC-8** Given SEFAZ refuses the letter, then the letter is saved `Rejected` with SEFAZ's code and message, the answer is 422 `correction_rejected` with SEFAZ's message (as `cancel_rejected`), and the letter in force, if any, stays in force.
- **AC-9** Given a letter `Sending` for a note (one at a time per note: the sequence number is taken under the note's lock), when someone sends another one for the same note, then 409 `correction_pending`: "A carta de correção anterior ainda não teve resposta da SEFAZ. Tente de novo em alguns minutos." While it waits, the page says "A SEFAZ ainda não respondeu. O sistema continua consultando sozinho. Não é preciso enviar de novo."; after an hour, "A SEFAZ ainda não confirmou esta carta. O sistema continua consultando. Confira a nota no portal da SEFAZ."
- **AC-10** Given SEFAZ unavailable (cStat 108, 109, 656, 999) or no answer (timeout, the request gone), then the letter stays `Sending`, the SEFAZ call and its save run in their own task as for cancel (the request's end never loses an answer), and every 5 minutes `app`'s check (with `CheckProcessingInvoicesUseCase`) resolves each letter `Sending` for more than 3 minutes: by querying the note at SEFAZ by its key (the query lists its events) and saving the letter `Registered` with the event's XML, or by sending it again with the same sequence number and text when SEFAZ doesn't have it. The Architect confirms the query path with `fiscal-sefaz`.
- **AC-11** Given the profile without a valid certificate, then 422 `fiscal_profile_incomplete`, as for cancel.
- **AC-12** The note's detail lists its letters, newest first: sequence, state, text, who sent it, when, protocol, and SEFAZ's message when refused; `GET /invoices/{id}/corrections/{seq}/xml` downloads a registered letter's event XML (owner or `invoice:read`), named `<access_key>-cce-<seq>.xml`.
- **AC-13** The company's data export carries the letters: a `cartas_de_correcao.csv` (note id, access key, sequence, state in pt-BR "Enviando", "Registrada", "Recusada", text, protocol, dates) and each registered letter's XML at `notas/emitidas/<access_key>-cce-<seq>.xml` ([fiscal, Data export](../../../backend/crates/fiscal/docs/integration.md#data-export)). The page weight of a note changes (the 400 KB fixed weight assumed three small files): the Architect revisits it.
- **AC-14** A company's purge purges the letters with the notes (as today for every fiscal row).

### Audit

- **AC-15** Each letter writes `ActionPerformed` `fiscal.invoice.correction_send` (entity `invoice`, the note's id) when it is saved, before the send, and `fiscal.invoice.correct` with its answer, both with the sequence, the text, the environment, and the result; the text is a personal field (`/correction/text`), as `additional_info` and the cancellation reason are. Its resolution by the 5-minute check writes `fiscal.invoice.correct` with actor `System`. A refusal before sending (AC-2 to AC-4, AC-7, AC-9, AC-11) writes none, as the issue's refusals.
- **AC-16** A letter sent through the assistant carries the "via assistente" mark and the connection ([mcp-assistant](mcp-assistant.md) AC-40, AC-52).

### Assistant (MCP)

- **AC-17** `fiscal_invoice_correct` (named in ADR 0004, Decision 6) moves from `PENDING` to `write_s`: always through a preview, one letter per confirmation, never in a batch (Q-D).
- **AC-18** Its preview shows: "Empresa: {nome}"; the note (number, series, access key, recipient's name, date, total); the letter in force, if any, and the new text in full; the AC-6 warning; "Esta carta substitui as anteriores."; the environment line; and "Ao confirmar, a carta de correção é enviada à SEFAZ e não pode ser desfeita." A preview runs AC-2 to AC-4, AC-7, AC-9, AC-11 and stops at the first that fails, sending nothing.
- **AC-19** Given another letter registered, or the note cancelled, between the preview and the confirmation, then nothing is sent and 409 `correction_preview_changed`: "A nota mudou depois da prévia. Gere uma nova prévia." (the preview binds the note's status and the sequence number it expects).
- **AC-20** In **production**, a letter through the assistant always needs the member's own confirmation, even with "sempre permitir", as AC-36a does for issue, retry, and cancel (Q-6 (nfe)). In homologation, AC-36a's rule for homologation applies.

### Slice 2: the printable letter (Q-2 (nfe) (a))

- **AC-21** Given a registered letter, then "Imprimir carta" gives a one-page PDF with the note's key, number, series, date, issuer and recipient, the sequence, protocol and date of the letter, its full text, and the legal condition of use, rendered like the DANFE (`krilla`, the gateway's stroke font). Layout by `ux-ui-designer`.

## Permissions

| Action | Who | Source |
|---|---|---|
| send a letter, its preview | owner or `invoice:update` (Q-1 (nfe)) | as cancel, the other event on an authorized note |
| see letters, download the XML or the PDF | owner or `invoice:read` | as the note's files |
| the 5-minute resolution | `System` | as `check_processing` |

## Out of scope

- Checking the text against what the law forbids: the system warns (AC-6), the accountant answers for the content.
- Sending the letter to the buyer by e-mail or WhatsApp: no NF-e is sent to buyers today; a later item if asked.
- Letters for notes kept from elsewhere (`Received`): only the issuer sends a CC-e.
- Cancelling a letter: the law has no such event; a new letter replaces it.

## Open questions

None for the user (answered 2026-12-16). For the user, not blocking (moved from the accountant, user 2026-12-17): A-10 (nfe). Technical, for the Architect (not the user): where the letters' XML live (`fiscal.invoice_files` has one row per kind and note, so a table of their own), the query that finds a lost letter, the export page's weight, and whether a letter publishes `FiscalNoteChanged`.
