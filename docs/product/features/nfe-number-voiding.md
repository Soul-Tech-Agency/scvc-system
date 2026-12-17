# Voiding unused NF-e numbers (inutilização)

**Status:** ready (user answers 2026-12-16: Q-3, Q-4, Q-6 (nfe) as recommended; Q-5 (nfe) corrected by the user to one counter per environment, slice 0; texts approved; 2026-12-17: Q-25 (nfe) (b), the series and last number start empty, AC-24 to AC-30, texts proposed, Q-26 and Q-27 (nfe) open). Slice 0 is **a prerequisite of production issuing**; slice 1 after it; slice 2 after slice 1 · **Backlog:** #17 · **Modules:** `fiscal`; `app` (the 5-minute check, the assistant's class); `mcp` (the enricher); frontend · **Company kinds:** `Farm`, `GrainMerchant`

Rules today: [fiscal, Issuing a note for a sale](../../../backend/crates/fiscal/docs/issuing.md#issuing-a-note-for-a-sale) (the numbering, a rejected note keeps its number, a denied one too), [fiscal, invoices](../../../backend/crates/fiscal/docs/invoices.md) (`IssueStatus`, unique `(company_id, series, number)` for issued notes), [fiscal, FiscalProfile](../../../backend/crates/fiscal/docs/profile-and-certificate.md#fiscalprofile) (one `series`, one `next_number`, today shared by homologation and production), [mcp-assistant](mcp-assistant.md) AC-36a, AC-38a. The rules below are decided (2026-12-16); the developer moves them into `fiscal/docs/issuing.md` and `profile-and-certificate.md` as they are built.

**No accountant dependency** for the voiding itself: it carries no CFOP or tax, only the series, the range, and a reason.

## Problem

Every NF-e number of a series must end authorized, denied, or voided at SEFAZ. A number the system took and never got authorized is a gap the accountant has to explain, and the law asks the issuer to void it (inutilização). Gaps appear here when:

- a note is **rejected** and never sent again: the clerk fixes the sale and issues a **new** note (the partial unique index blocks only `Processing` and `Authorized` notes), or the sale is cancelled; the rejected note keeps a number SEFAZ never authorized;
- the `next_number` was set by hand in the profile before the first note, skipping numbers.

The numbers used by tests in homologation are **not** gaps: at SEFAZ, homologation and production number independently (user, 2026-12-16, Q-5 (nfe)). Today the system has one counter for both, so production would start after the test numbers; slice 0 gives each environment its own counter, and nothing is voided for the tests.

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

### Slice 0: one next-number counter per environment (a prerequisite of production issuing)

Decided by the user 2026-12-16 (Q-5 (nfe)): at SEFAZ, homologation and production number independently; nothing is voided for the tests.

- **AC-18** The fiscal profile keeps **one next number per environment** of its series: homologation and production. An issue takes the number from the counter of the environment the note is built for; a retry and the 5-minute check keep the note's own number, as today.
- **AC-19** Given a note number 1 of series 1 in homologation, then a note number 1 of series 1 in production can exist: an issued note's number is unique per company, **environment**, series, and number.
- **AC-20** Each counter can be set by the owner until the first note of **its** environment is issued; after that it is controlled by the system (`next_number_locked`, per environment). So the owner sets the production counter before the first production note, with the series and last number the company uses today elsewhere (a setting, no longer asked of the accountant as A-8 (nfe); user, 2026-12-17; typed as in AC-25), whatever the tests used.
- **AC-21** The switch to production (owner only, as today) shows the production next number before confirming ("A próxima nota em produção será a nº {n}.", proposed), so a company that already issues elsewhere doesn't start over by mistake. Given the production counter empty, then the dialog shows the AC-26 sentence instead; whether the switch is then refused is Q-27 (nfe).
- **AC-22** At release, the current `next_number` becomes the homologation counter (every note issued so far was built for the environment stored on it; the read-only check of production data confirms no production note exists yet), and the production counter starts **empty** on every profile (AC-24, AC-28; it is a new value, so nothing stored changes). If the check finds production notes, the release stops and the Maestro brings it to the user.

#### Series and last number start empty (Q-25 (nfe) (b), user 2026-12-17)

Rule: [fiscal, Series and last number start empty](../../../backend/crates/fiscal/docs/profile-and-certificate.md#series-and-last-number-start-empty). Replaces the earlier "series 1, next number 1" defaults. Texts below are **proposed, not approved**.

- **AC-24** Given a company with no fiscal profile, when the owner saves the profile the first time without a series or a last number, then the profile is saved with the series and both counters **empty**: no default 1, nothing suggested, nothing copied from another company.
- **AC-25** Given the owner on "Perfil fiscal", then he types "Série" (whole number, 1 to 999, as today; Q-26 (nfe) on 0) and, per environment, "Número da última nota emitida nesta série" (whole number, 0 to 999.999.998; 0 = "nenhuma nota emitida ainda nesta série", proposed, Q-26 (nfe)). When he types L, then the screen shows under the field "A próxima nota será a nº {L + 1}." (proposed), and on save the system stores L + 1 as that environment's next number. So the previous system's sequence goes on without repeating or skipping a number. Out of range or not a whole number: 422 `invalid` on the field, "Informe um número de 0 a 999.999.998." (proposed).
- **AC-26** Given the profile without a series, or without the counter of the environment the note is built for, when a note is issued or previewed, then 422 `nfe_data_pending`, no number is taken, and after the sentences of [accountant-tax-rules](accountant-tax-rules.md) AC-2b (rules, then the payment means) come, each on its own line:
  | Missing | Message (pt-BR) | Status |
  |---|---|---|
  | the profile's series | "Falta preencher a série da nota fiscal. Preencha no Perfil fiscal." | proposed |
  | the counter of the note's environment | "Falta preencher o número da última nota emitida em {produção / homologação}. Preencha no Perfil fiscal." | proposed |

  Given the production counter empty and the profile in homologation, then homologation notes issue normally (only the note's own environment counts). A retry keeps its note's series and number and is never refused for this. Rule: [fiscal, issuing, Errors](../../../backend/crates/fiscal/docs/issuing.md#errors).
- **AC-27** Given a member who is not the owner, when he tries to set the series or a last number, then 403, whatever permissions he holds (Q-21 (nfe) (a), [accountant-tax-rules](accountant-tax-rules.md) AC-7). Given the first note of an environment issued, then that environment's field is read-only and shows the next number ("Próximo número: {n}", proposed); a change answers `next_number_locked` (AC-20).
- **AC-28** Given a profile saved **before** this rule (in production), then its series and `next_number` stay exactly as stored, even a 1 filled by the old default: the release never blanks, recomputes, or changes them (`backend/docs/production-data.md`). Its production counter (new, AC-22) starts empty, so the owner types the last production number before the first production note.
- **AC-29** The profile's screen shows an empty series or counter as empty, never as 1; the accountant with `fiscal_profile:read` sees it empty too.
- **AC-30** An empty series or counter is `null` in the audit's before and after (`fiscal.profile.update`) and an empty cell in `perfil_fiscal.csv` ("Série", "Próximo número (homologação)", "Próximo número (produção)", AC-23).
- **AC-23** The voiding (slice 1), the list of slice 2, and the checks of AC-3 and AC-4 use the counter and notes of their own environment. The profile's audit (`fiscal.profile.update`) shows both counters before and after; `perfil_fiscal.csv` in the data export carries both ("Próximo número (homologação)", "Próximo número (produção)").

**For the Architect and the DBA (schema):** today the profile has one `next_number` column (`fiscal.profiles`), and `fiscal.invoices` has the unique `(company_id, series, number)` for issued notes, while the environment lives in `fiscal.issued_invoices`. Slice 0 needs a counter per environment (an added column or table: additive) and the unique number per environment (the current unique index replaced: a constraint change, which needs the user's **explicit approval** under `backend/docs/production-data.md`; the user approved the tax rules' index swap of #143, not this one). The Maestro asks for it with the DBA's migration plan.

### Slice 1: void a range or a rejected note's number

- **AC-1** Given a member who is an owner or has `invoice:update` (Q-3 (nfe)), when he asks "Inutilizar números" with a first and a last number of the profile's current series and a reason of 15 to 255 characters, then the system saves the request `Sending`, signs it with the company's certificate, sends it to SEFAZ in the **profile's current environment**, and saves the answer; on cStat 102 it is `Registered` with the protocol, date, and XML.
- **AC-2** Given a `Rejected` note, then its page offers "Inutilizar este número", a range of one number with the same flow; on success the note becomes `Voided` ("Inutilizada").
- **AC-3** Given a range holding a note of the **same environment** in `Processing`, `Authorized`, `Denied`, or `Canceled`, then 422 `numbers_in_use`: "O número {n} já é de uma nota {situação}. Só números sem nota autorizada, denegada ou em processamento podem ser inutilizados." and nothing is sent. A note of the other environment doesn't hold the number in this one (slice 0).
- **AC-4** Given a range at or above the next number of the environment (slice 0), then 422 `numbers_not_skipped`: "Só é possível inutilizar números que o sistema já passou. O próximo número da série é {n}." (Q-4 (nfe) (a).)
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
- **AC-15** In production, always the member's own confirmation, even with "sempre permitir", as AC-36a (Q-6 (nfe)).

### Slice 2: the numbers waiting to be voided

- **AC-16** The tab "Inutilizações" lists "Números a inutilizar" of the current series and environment: each number below that environment's next number with no note of that environment, or with a `Rejected` note whose sale already has an authorized note or is cancelled, and not in a registered voiding; each with "Inutilizar" (AC-1 prefilled). A rejected note whose sale has no other note is shown apart ("Nota rejeitada ainda pode ser reenviada").
- **AC-17** Whether the owners get a reminder before the legal deadline waits for A-9 (nfe); not built until then.

## Permissions

| Action | Who |
|---|---|
| void, its preview | owner or `invoice:update` (Q-3 (nfe)) |
| see voidings, download the XML, the list of slice 2 | owner or `invoice:read` |
| the 5-minute resolution | `System` |
| set the series or a counter from the last number issued (slice 0), switch to production | owner only, as the profile today (Q-21 (nfe) (a)) |

## Out of scope

- Voiding numbers of a series other than the profile's current one (a later item, if a series is ever changed with gaps).
- Choosing the numbers automatically and voiding without a person: always someone's decision, with a reason.
- Reusing a voided number.

## Open questions

Resolved 2026-12-17: Q-25 (nfe) (b) → AC-21, AC-22, AC-24 to AC-30 (series and last number start empty; the note is refused until filled; the owner types the last number issued).

For the user (in pt-BR, asked by the Maestro):
- **Q-26 (nfe).** Limites dos campos: (a) "Número da última nota emitida" aceita 0 para "nenhuma nota emitida ainda nesta série", e a série aceita de 0 a 999 (a série 0 é válida na NF-e e um sistema anterior pode usá-la); (b) número de 1 em diante e série de 1 a 999, como hoje (uma empresa sem notas não teria como dizer "nenhuma"). Recomendação: (a).
- **Q-27 (nfe).** Passar para produção com o número de produção vazio: (a) permite, avisa no diálogo e as notas são recusadas até preencher; (b) recusa a troca até preencher. Recomendação: (b), para a empresa não ficar em produção sem conseguir emitir.
- The texts of AC-21, AC-25 to AC-27 (proposed).

Also for the user: the explicit approval of slice 0's unique index change (asked by the Maestro with the DBA's plan). A-8 (nfe) is no longer asked (user, 2026-12-17): the production counter is a setting the owner fills before the first production note (AC-20). For the user (moved from the accountant): A-9 (nfe) (the reminder before the deadline, AC-17). Technical, for the Architect: slice 0's schema, the lost answer (AC-8), the new status value (`voided`, an added value in a `CHECK`), the tables, and the export's page weight.
