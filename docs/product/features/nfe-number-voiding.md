# Voiding unused NF-e numbers (inutilização)

**Status:** specified (slice 1 ready once Q-3 (nfe), Q-4 (nfe), Q-6 (nfe), and Q-12 (nfe) are answered; the numbers used by homologation tests wait for Q-5 (nfe) and the accountant's A-8 (nfe); slice 2 after slice 1) · **Backlog:** #17 · **Modules:** `fiscal`; `app` (the 5-minute check, the assistant's class); `mcp` (the enricher); frontend · **Company kinds:** `Farm`, `GrainMerchant`

Rules today: [fiscal, Issuing a note for a sale](../../../backend/crates/fiscal/docs/issuing.md#issuing-a-note-for-a-sale) (the numbering, a rejected note keeps its number, a denied one too), [fiscal, invoices](../../../backend/crates/fiscal/docs/invoices.md) (`IssueStatus`, unique `(company_id, series, number)` for issued notes), [fiscal, FiscalProfile](../../../backend/crates/fiscal/docs/profile-and-certificate.md#fiscalprofile) (one `series`, one `next_number`, shared by homologation and production), [mcp-assistant](mcp-assistant.md) AC-36a, AC-38a. The rules below are proposals until the user answers; then they go to `fiscal/docs/issuing.md`.

**No accountant dependency** for the voiding itself: it carries no CFOP or tax, only the series, the range, and a reason.

## Problem

Every NF-e number of a series must end authorized, denied, or voided at SEFAZ. A number the system took and never got authorized is a gap the accountant has to explain, and the law asks the issuer to void it (inutilização). Gaps appear here when:

- a note is **rejected** and never sent again: the clerk fixes the sale and issues a **new** note (the partial unique index blocks only `Processing` and `Authorized` notes), or the sale is cancelled; the rejected note keeps a number SEFAZ never authorized;
- the `next_number` was set by hand in the profile before the first note, skipping numbers;
- the profile's numbering is shared by homologation and production: the numbers used by tests in homologation never exist in production (Q-5 (nfe), A-8 (nfe)).

Who has it: the office clerk who issues notes, and the owner, who answers to the accountant.

## What the law sets (legal facts, not product rules)

- A voiding names the issuer, the model (55), the series, the first and last number of a range, the year, and a reason of **15 to 255** characters; SEFAZ answers with a protocol (cStat 102) and the XML must be kept.
- A number already authorized or denied at SEFAZ can't be voided; SEFAZ refuses it.
- A voiding can't be undone: the numbers are never used again.
- The deadline to void a month's gaps is set by law; the system doesn't enforce it (A-9 (nfe)).

## User stories

- **US-1.** As an office clerk, I want to void the number of a rejected note I will not send again, so that the series has no gap.
- **US-2.** As an office clerk, I want to void a range of numbers the system skipped, so that the accountant sees every number explained.
- **US-3.** (slice 2) As an owner, I want the system to list the numbers waiting to be voided, so that I don't find them only at the accountant's closing.
- **US-4.** As a member using the assistant, I want to ask it to void numbers and see exactly what goes to SEFAZ before confirming.

## States

A voiding request (`NumberVoiding`, name for the Architect) has its own state. A rejected note inside a registered range gets a new note status.

| Voiding state | Shown as | When |
|---|---|---|
| `Sending` | "Enviando à SEFAZ" | from the save until SEFAZ's answer is saved; also when the answer was lost |
| `Registered` | "Registrada" | cStat 102, with the protocol and the XML |
| `Rejected` | "Recusada pela SEFAZ" | SEFAZ refused it, with its code and message |

| Note status before | After a registered voiding of its number | Effect |
|---|---|---|
| `Rejected` | new `IssueStatus::Voided`, shown "Inutilizada" (stored `voided`) | can never be sent again (`invoice_not_rejected` on retry); stays in the list with its number; the sale may get a new note as today; `FiscalNoteChanged` keeps `inactive` |
| `Processing`, `Authorized`, `Denied`, `Canceled` | can't be in a range (AC-3) | — |

- Nothing outside `fiscal` changes: not the sale, its receivable, or the stock.

## Acceptance criteria

All point to [fiscal, issuing](../../../backend/crates/fiscal/docs/issuing.md) and [invoices](../../../backend/crates/fiscal/docs/invoices.md) unless noted.

### Slice 1: void a range or a rejected note's number

- **AC-1** Given a member with the permission of Q-3 (nfe) (proposed: owner or `invoice:update`), when he asks "Inutilizar números" with a first and a last number of the profile's current series and a reason of 15 to 255 characters, then the system saves the request `Sending`, signs it with the company's certificate, sends it to SEFAZ in the **profile's current environment**, and saves the answer; on cStat 102 it is `Registered` with the protocol, date, and XML.
- **AC-2** Given a `Rejected` note, then its page offers "Inutilizar este número", a range of one number with the same flow; on success the note becomes `Voided` ("Inutilizada").
- **AC-3** Given a range holding a note of the **same environment** in `Processing`, `Authorized`, `Denied`, or `Canceled`, then 422 `numbers_in_use`: "O número {n} já é de uma nota {situação}. Só números sem nota autorizada, denegada ou em processamento podem ser inutilizados." and nothing is sent. (A note of the other environment doesn't hold the number in this one: see Q-5 (nfe).)
- **AC-4** Given a range at or above the profile's `next_number`, then 422 `numbers_not_skipped`: "Só é possível inutilizar números que o sistema já passou. O próximo número da série é {n}." (Q-4 (nfe), option (a); with option (b), `next_number` jumps past the range instead.)
- **AC-5** Given a range overlapping a voiding already `Registered` or `Sending` in the same series and environment, then 422 `numbers_already_voided`: "Os números {de} a {até} já foram inutilizados ou estão sendo inutilizados." and nothing is sent.
- **AC-6** Given a first number above the last, a number below 1 or above 999,999,999, a reason under 15 or over 255 characters after trimming, or with a control character, then 422 `invalid` on the field.
- **AC-7** Given SEFAZ refuses it, then the request is `Rejected` with SEFAZ's code and message, the answer is 422 `voiding_rejected` with SEFAZ's message, and the notes in the range stay as they were.
- **AC-8** Given SEFAZ unavailable or no answer, then the request stays `Sending`, the call and its save run in their own task (as cancel), and the 5-minute check resolves each request `Sending` for more than 3 minutes. SEFAZ has no status query for a voiding: how a lost answer is resolved (sending the same request again and reading a duplicate answer) is for the Architect, who must never mark it `Registered` without SEFAZ's protocol.
- **AC-9** The dialog shows before sending: the series, the range, how many numbers, the rejected notes inside it (number, sale, recipient), the environment line of AC-36a, and "A inutilização é enviada à SEFAZ e não pode ser desfeita. Estes números não poderão mais ser usados."
- **AC-10** The notes list gets a tab "Inutilizações": each request with series, range, count, state, reason, who, when, protocol, and SEFAZ's message; `GET /number-voidings/{id}/xml` downloads a registered one's XML (owner or `invoice:read`).
- **AC-11** The company's data export carries them: `inutilizacoes.csv` (series, first, last, environment, state "Enviando", "Registrada", "Recusada", reason, protocol, dates) and each registered XML at `notas/inutilizacoes/<serie>-<de>-<ate>.xml`; `Voided` is exported as "Inutilizada" in `notas.csv` ([fiscal, Data export](../../../backend/crates/fiscal/docs/integration.md#data-export)). The company's purge purges them.

### Audit

- **AC-12** Each request writes one `ActionPerformed` `fiscal.number_voiding.register` (entity `number_voiding`) with the series, range, environment, reason, and result; the reason is a personal field (`/reason`), as the cancellation reason. A note turned `Voided` writes `fiscal.invoice.void` (before and after the status) in the same transaction. The check's resolution writes them with actor `System`. A refusal before sending writes none. Through the assistant, the "via assistente" mark and the connection ([mcp-assistant](mcp-assistant.md) AC-40).

### Assistant (MCP)

- **AC-13** A new operation (`fiscal_number_void`, name for the Architect) is `write_s`: always previewed, one per confirmation, never batched; its preview shows "Empresa: {nome}" and everything of AC-9, and runs AC-3 to AC-6 first.
- **AC-14** Given a note of the range authorized, or another voiding registered, between the preview and the confirmation, then nothing is sent and 409 `voiding_preview_changed`: "Os números mudaram depois da prévia. Gere uma nova prévia."
- **AC-15** In production, always the member's own confirmation, as AC-36a (Q-6 (nfe), recommended yes).

### Slice 2: the numbers waiting to be voided

- **AC-16** The tab "Inutilizações" lists "Números a inutilizar" of the current series and environment: each number below `next_number` with no note of that environment, or with a `Rejected` note whose sale already has an authorized note or is cancelled, and not in a registered voiding; each with "Inutilizar" (AC-1 prefilled). A rejected note whose sale has no other note is shown apart ("Nota rejeitada ainda pode ser reenviada").
- **AC-17** Whether the owners get a reminder before the legal deadline waits for A-9 (nfe); not built until then.

## Permissions

| Action | Who |
|---|---|
| void, its preview | owner or `invoice:update` (proposed, Q-3 (nfe)) |
| see voidings, download the XML, the list of slice 2 | owner or `invoice:read` |
| the 5-minute resolution | `System` |

## Out of scope

- Voiding numbers of a series other than the profile's current one (a later item, if a series is ever changed with gaps).
- Choosing the numbers automatically and voiding without a person: always someone's decision, with a reason.
- Reusing a voided number.

## Open questions

For the user: Q-3, Q-4, Q-5, Q-6, Q-12 (nfe). For the accountant: A-8 and A-9 (nfe). Technical, for the Architect: the lost answer (AC-8), the new status value (`voided`, an added value in a `CHECK`), the tables, and the export's page weight.
