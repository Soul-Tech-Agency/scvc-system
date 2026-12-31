# Voiding unused NF-e numbers (inutilização)

**Status:** slices 0 and 1 built, slice 1 except the assistant (AC-13 and AC-15: the operation stays closed until `mcp` has its enricher); slice 2 ready (user answers 2026-12-16: Q-3, Q-4, Q-6 (nfe) as recommended; Q-5 (nfe) corrected by the user to one counter per environment, slice 0; texts approved; 2026-12-17: Q-25 (nfe) (b), the series and last number start empty, AC-24 to AC-30; then Q-26 (nfe) (a) with the series limited to 0 to 889, and Q-27 (nfe) (b), AC-21, AC-25, AC-31 to AC-33, seven texts approved; Q-28 and Q-29 (nfe) open, later; 2026-12-18: AC-31's text approved (C1), and a series change asks the last number issued again, C2 (a), AC-34 to AC-42, with Q-30 (nfe) open; 2026-12-24: Q-31 (nfe) (a), AC-40). Slice 0 is **a prerequisite of production issuing**; slice 1 after it; slice 2 after slice 1 · **Backlog:** #17 · **Modules:** `fiscal`; `app` (the 5-minute check, the assistant's class); `mcp` (the enricher); frontend · **Company kinds:** `Farm`, `GrainMerchant`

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
- The NF-e's series is 0 to 999, but SEFAZ reserves **890 to 899** for the NF-e avulsa (issued by SEFAZ itself) and **900 to 999** for the old SCAN contingency; a company's own system issues only on **0 to 889** (user, 2026-12-17, Q-26 (nfe)).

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
- **AC-21** The switch to production (owner only, as today) shows the production next number before confirming ("A próxima nota em produção será a nº {n}.", approved 2026-12-17), so a company that already issues elsewhere doesn't start over by mistake. Given the production counter empty, then the switch is refused (AC-31).
- **AC-22** At release, the current `next_number` becomes the homologation counter (every note issued so far was built for the environment stored on it; the read-only check of production data confirms no production note exists yet), and the production counter starts **empty** on every profile (AC-24, AC-28; it is a new value, so nothing stored changes). If the check finds production notes, the release stops and the Maestro brings it to the user.

#### Series and last number start empty (Q-25 (nfe) (b), user 2026-12-17)

Rule: [fiscal, Series and last number start empty](../../../backend/crates/fiscal/docs/profile-and-certificate.md#series-and-last-number-start-empty). Replaces the earlier "series 1, next number 1" defaults. Each text below says whether it is approved (by the user, 2026-12-17) or proposed.

- **AC-24** Given a company with no fiscal profile, when the owner saves the profile the first time without a series or a last number, then the profile is saved with the series and both counters **empty**: no default 1, nothing suggested, nothing copied from another company.
- **AC-25** (Q-26 (nfe) (a), user 2026-12-17, with the series limited to 0 to 889) Given the owner on "Perfil fiscal", then he types "Série" (whole number, **0 to 889**) and, per environment, "Número da última nota emitida nesta série" (label proposed; whole number, **0 to 999.999.998**; 0 = no note issued yet in this series, shown as the hint "nenhuma nota emitida ainda nesta série", proposed). When he types L, then the screen shows under the field "A próxima nota será a nº {L + 1}." (approved), and on save the system stores L + 1 as that environment's next number (so 1 to 999.999.999). So the previous system's sequence goes on without repeating or skipping a number. Errors, 422 `invalid` on the field, nothing saved:
  | Field | When | Message (pt-BR) | Status |
  |---|---|---|---|
  | `series` | not a whole number, below 0, or above 889 (890 to 899 and 900 to 999 are reserved by SEFAZ, never used by the company's system) | "Informe uma série de 0 a 889." | approved 2026-12-17 |
  | a last number | not a whole number, below 0, or above 999.999.998 | "Informe um número de 0 a 999.999.998." | approved 2026-12-17 |

  The old message "Informe a série, um número inteiro de 1 a 999." is gone. Rule: [fiscal, Series and last number start empty](../../../backend/crates/fiscal/docs/profile-and-certificate.md#series-and-last-number-start-empty).
- **AC-26** Given the profile without a series, or without the counter of the environment the note is built for, when a note is issued or previewed, then 422 `nfe_data_pending`, no number is taken, and after the sentences of [accountant-tax-rules](accountant-tax-rules.md) AC-2b (rules, then the payment means) come, each on its own line:
  | Missing | Message (pt-BR) | Status |
  |---|---|---|
  | the profile's series | "Falta preencher a série da nota fiscal. Preencha no Perfil fiscal." | approved 2026-12-17 |
  | the counter of the note's environment | "Falta preencher o número da última nota emitida em {produção / homologação}. Preencha no Perfil fiscal." | approved 2026-12-17 |

  Given the production counter empty and the profile in homologation, then homologation notes issue normally (only the note's own environment counts). A retry keeps its note's series and number and is never refused for this. Rule: [fiscal, issuing, Errors](../../../backend/crates/fiscal/docs/issuing.md#errors).
- **AC-27** Given a member who is not the owner, when he tries to set the series or a last number, then 403, whatever permissions he holds (Q-21 (nfe) (a), [accountant-tax-rules](accountant-tax-rules.md) AC-7). Given the first note of an environment issued, then that environment's field is read-only and shows the next number ("Próximo número: {n}", approved 2026-12-17); a change answers `next_number_locked` (AC-20).
- **AC-28** Given a profile saved **before** this rule (in production), then its series and `next_number` stay exactly as stored, even a 1 filled by the old default: the release never blanks, recomputes, or changes them (`backend/docs/production-data.md`). Its production counter (new, AC-22) starts empty, so the owner types the last production number before the first production note. A stored series of 890 to 999 (accepted by the old range 1 to 999) is kept too; how it is treated is AC-33.
- **AC-29** The profile's screen shows an empty series or counter as empty, never as 1; the accountant with `fiscal_profile:read` sees it empty too.
- **AC-30** An empty series or counter is `null` in the audit's before and after (`fiscal.profile.update`) and an empty cell in `perfil_fiscal.csv` ("Série", "Próximo número (homologação)", "Próximo número (produção)", AC-23).
- **AC-31** (Q-27 (nfe) (b), user 2026-12-17) Given the profile in homologation and the production counter empty, when the owner switches to production (`POST /fiscal-profile/environment`), then 422 and the environment stays `Homologation`: "Falta preencher o número da última nota emitida em produção. Preencha no Perfil fiscal antes de passar para produção." (approved 2026-12-18, C1; code `production_number_missing`, name for the Architect). The dialog shows that sentence in place of AC-21's and offers no confirmation. Once the owner fills it, the switch follows AC-21. This adds to today's refusals (an incomplete profile or no valid certificate, `fiscal_profile_incomplete`), which come first. Whether an empty series refuses the switch the same way is Q-29 (nfe). Rule: [fiscal, Homologation first](../../../backend/crates/fiscal/docs/profile-and-certificate.md#homologation-first).
- **AC-32** The 0 to 889 limit of AC-25 is checked when the profile is saved, on the value typed; the series of a note already numbered is never checked again by it. The database keeps every stored series: its `CHECK` (today 1 to 999) is widened to take 0, never narrowed to 889 (`backend/docs/production-data.md`; narrowing would need the user's approval, and AC-33 keeps the stored values).
- **AC-33** (**proposal, Q-28 (nfe) open**) Given a profile stored before this rule with a series of 890 to 999, then the release keeps it as stored (AC-28), the screen shows it with the AC-25 message under the field, and an issue or its preview is refused with 422 (code `series_reserved`, name for the Architect), no number taken: "A série {série} é reservada pela SEFAZ e não pode ser usada por este sistema. Mude a série no Perfil fiscal." (**proposed**). The switch to production is refused with the same sentence. A save that sends the series (the screen always does) requires 0 to 889 (AC-25), so the owner changes it on his next save. A retry of a note already numbered on such a series is not refused by this (AC-32); SEFAZ answers it.
- **AC-23** The voiding (slice 1), the list of slice 2, and the checks of AC-3 and AC-4 use the counter and notes of their own environment. The profile's audit (`fiscal.profile.update`) shows both counters before and after; `perfil_fiscal.csv` in the data export carries both ("Próximo número (homologação)", "Próximo número (produção)").

#### Changing the series asks the last number again (C2 (a), user 2026-12-18)

Rule: [fiscal, Changing the series](../../../backend/crates/fiscal/docs/profile-and-certificate.md#changing-the-series). A counter belongs to its series: when the series changes (because it is exhausted, or for any other reason), the counters of the old one are never carried to the new one; the owner types the number of the last note issued in the new series, per environment, as at the start (AC-25). Rejected: keeping the counter on the new series. AC-34 to AC-38 and AC-40 to AC-42 are decided; AC-39 is a proposal pending Q-30 (nfe).

- **AC-34** Given a stored series S and the owner saving the profile with a series T different from S, then, in the same save, the counters of **both** environments become empty, whatever they held and whether they were locked or not; a "Número da última nota emitida nesta série" sent in that same save for an environment sets that environment's counter to it plus 1 (AC-25). Given a save that doesn't send the series, or sends S again, then no counter is cleared by this rule. Nothing from S's counters is kept, copied, or suggested for T.
- **AC-35** Given a series change (AC-34), then each environment's counter is editable again by the owner (not `next_number_locked`) until the first note of **that environment** is issued on the new series; from that note on it is locked again (AC-20, AC-27), and the profile's answer carries the lock per environment (`next_number_locked`, `next_production_number_locked`) accordingly. Given no series change, then a last number sent for a locked environment still answers `next_number_locked`, as today.
- **AC-36** Given a counter left empty by a series change, then an issue or a preview of a note of that environment is refused with `nfe_data_pending` and the approved sentence "Falta preencher o número da última nota emitida em {produção / homologação}. Preencha no Perfil fiscal." (AC-26), no number taken; and the switch to production is refused with `production_number_missing` while the production counter is empty (AC-31). The counter of the other environment, once filled, is not blocked by it.
- **AC-37** Notes numbered before the change keep their own series and number: a retry, the 5-minute check, and a cancellation never read the profile's counters and never take a number of the new series. An issue that read S and its counter is never saved with T, nor with a number of S's counter on T: a series change committed between the issue's read and its numbering makes the numbering fail and the issue read the profile again (how: the Architect, with the numbering `UPDATE` of [issuing](../../../backend/crates/fiscal/docs/issuing.md#issuing-a-note-for-a-sale) step 3).
- **AC-38** Given an environment whose counter is at 1,000,000,000 (number 999,999,999 issued), when a note of that environment is issued or previewed, then 422 `series_exhausted` "A série chegou ao último número. Mude a série no perfil fiscal." (as today), no number taken. On "Perfil fiscal", that environment's read-only field shows "A série chegou ao último número. Mude a série para continuar emitindo." (**proposed**) in place of "Próximo número: 1.000.000.000". The owner changes the series, and AC-34 applies.
- **AC-39** (**proposal, Q-30 (nfe) open**) Given the profile in production, when the owner saves a series change without the production last number, then 422 `invalid` on `last_production_number`, nothing saved: "Ao mudar a série, informe o número da última nota emitida nesta série em produção." (**proposed**). Given the profile in homologation, then the save needs no last number: the empty counters only refuse the notes of their environment (AC-36).
- **AC-40** (Q-31 (nfe) (a), user, 2026-12-24) Given a last number L typed for an environment (at a series change, or before the first note of an environment), when this system already holds an issued note of that environment on that series with a number above L (in any status: a series used before, then left), then 422 `invalid` on that field, nothing saved: "Este sistema já tem a nota nº {n} nesta série em {produção / homologação}. Informe um número igual ou maior." ({n} the highest such number). A last number whose next one is in a voiding `Sending` or `Registered` is refused too, on the current series as on an old one: "O número {n} desta série já foi inutilizado ou está sendo inutilizado em {produção / homologação}. O último número usado precisa ser {fim} ou maior." ({n} the number that would come next, {fim} the last of the range, neighboring ranges counted as one: with 10 to 15 voided, 9 typed says 10 and 15, and 5 typed is accepted). So a counter never points to a number the system already used or voided, and an issue that still finds its counter inside voided ranges jumps to the first number after them.
- **AC-41** The screen (designer: layout and the warning's form): when the owner types in "Série" a value different from the stored one, both counter fields become empty, editable "Número da última nota emitida nesta série" fields (the hint and "A próxima nota será a nº {n}." of AC-25), even when they were read-only, and the screen says before the save: "Ao mudar a série, informe o número da última nota emitida na nova série em cada ambiente. O contador da série {antiga} não passa para a nova." (approved by the Maestro under the user's delegation of 2026-12-19; it replaces "Os números da série {antiga} deixam de valer.", which could be read as the notes already issued losing value, AC-37). Putting the stored series back restores the stored counters and their lock on the screen; nothing is saved until "Salvar".
- **AC-42** The audit of a series change (`fiscal.profile.update`) shows the series and both counters before and after, a cleared counter as `null` (AC-30); `perfil_fiscal.csv` shows it as an empty cell. **Production data:** no release clears or changes a stored series or counter; only an owner's save that changes the series clears counters (`backend/docs/production-data.md`). Series and counters are already nullable (PR #21, ADR 0050 N1), so C2 needs no migration that drops or narrows anything. If the Architect stores the lock's restart (e.g., a per-environment mark of the first note on the current series), it is an additive column, filled at release so that every profile keeps today's lock state.

**For the Architect and the DBA (schema):** today the profile has one `next_number` column (`fiscal.profiles`), and `fiscal.invoices` has the unique `(company_id, series, number)` for issued notes, while the environment lives in `fiscal.issued_invoices`. Slice 0 needs a counter per environment (an added column or table: additive) and the unique number per environment (the current unique index replaced: a constraint change, which needs the user's **explicit approval** under `backend/docs/production-data.md`; the user approved the tax rules' index swap of #143, not this one). The Maestro asks for it with the DBA's migration plan.

### Slice 1: void a range or a rejected note's number

- **AC-1** Given a member who is an owner or has `invoice:update` (Q-3 (nfe)), when he asks "Inutilizar números" with a first and a last number of the profile's current series and a reason of 15 to 255 characters, then the system saves the request `Sending`, signs it with the company's certificate, sends it to SEFAZ in the **profile's current environment**, and saves the answer; on cStat 102 it is `Registered` with the protocol, date, and XML.
- **AC-2** Given a `Rejected` note, then its page offers "Inutilizar este número", a range of one number with the same flow; on success the note becomes `Voided` ("Inutilizada").
- **AC-3** Given a range holding a note of the **same environment** in `Processing`, `Authorized`, `Denied`, or `Canceled`, then 422 `numbers_in_use`: "O número {n} já é de uma nota {situação}. Só números sem nota autorizada, denegada ou em processamento podem ser inutilizados." and nothing is sent. A note of the other environment doesn't hold the number in this one (slice 0).
- **AC-4** Given a range at or above the next number of the environment (slice 0), then 422 `numbers_not_skipped`: "Só é possível inutilizar números que o sistema já passou. O próximo número da série é {n}." (Q-4 (nfe) (a).)
- **AC-5** Given a range overlapping a voiding already `Registered` or `Sending` in the same series and environment, then 422 `numbers_already_voided`: "Os números {de} a {até} já foram inutilizados ou estão sendo inutilizados." (one number: "O número {n} já foi inutilizado ou está sendo inutilizado.") and nothing is sent.
- **AC-6** Given a first number above the last, a number below 1 or above 999,999,999, a reason under 15 or over 255 characters after trimming, with a control character, or with one outside SEFAZ's schema (from the space to `ÿ`), or a range of more than 10,000 numbers (SEFAZ's limit), then 422 `invalid` on the field.
- **AC-6a** Given a company whose document is a CPF, then a voiding and its preview are refused before anything is saved or sent, 422 `voiding_needs_cnpj`: "A SEFAZ só aceita inutilizar números de companhia com CNPJ, e esta companhia tem CPF." On the screen, who could void sees this sentence in place of the button, on the tab and on a rejected note.
- **AC-6b** Given a profile in production while production issuing is closed (2026-12-29), then a voiding and its preview are refused before anything is saved or sent, 422 `production_voiding_closed`: "A inutilização de números em produção ainda não está liberada neste sistema. Use o ambiente de homologação." (proposed text). It opens together with production issuing.
- **AC-7** Given SEFAZ refuses it, then the request is `Rejected` with SEFAZ's code and message, the answer is 422 `voiding_rejected` with SEFAZ's message, and the notes in the range stay as they were.
- **AC-8** Given SEFAZ unavailable or no answer, then the request stays `Sending`, the call and its save run in their own task (as cancel), and the 5-minute check resolves each request `Sending` for more than 3 minutes. SEFAZ has no status query for a voiding: how a lost answer is resolved (sending the same request again and reading a duplicate answer) is in [fiscal, Voiding unused numbers](../../../backend/crates/fiscal/docs/issuing.md#voiding-unused-numbers-inutilização); it is never `Registered` without SEFAZ's protocol.
- **AC-9** The dialog shows before sending: the series, the range, how many numbers, the rejected notes inside it (number, sale, recipient), the environment line of AC-36a, and "A inutilização é enviada à SEFAZ e não pode ser desfeita. Estes números não poderão mais ser usados." (one number: "Este número não poderá mais ser usado.")
- **AC-10** The notes list gets a tab "Inutilizações": each request with series, range, count, state, reason, who, when, protocol, and SEFAZ's message; `GET /number-voidings/{id}/xml` downloads a registered one's XML (owner or `invoice:read`).
- **AC-11** The company's data export carries them: `inutilizacoes.csv` (series, first, last, environment, state "Enviando", "Registrada", "Recusada", reason, protocol, dates) and each registered XML at `notas/inutilizacoes/<serie>-<de>-<ate>.xml` (`<serie>-<de>-<ate>-homologacao.xml` for one of homologation, whose numbers can be the same); `Voided` is exported as "Inutilizada" in `notas.csv` ([fiscal, Data export](../../../backend/crates/fiscal/docs/integration.md#data-export)). The company's purge purges them.

### Audit

- **AC-12** Each request writes `ActionPerformed` `fiscal.number_voiding.send` (entity `number_voiding`) when it is saved, before the send, and `fiscal.number_voiding.register` with its answer, both with the series, range, environment, reason, and result; the reason is a personal field (`/reason`), as the cancellation reason. A note turned `Voided` writes `fiscal.invoice.void` (before and after the status) in the same transaction. The check's resolution writes the answer's with actor `System`. A refusal before sending writes none. Through the assistant, the "via assistente" mark and the connection ([mcp-assistant](mcp-assistant.md) AC-40).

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
| set the series or a counter from the last number issued (slice 0), change the series (AC-34), switch to production (refused while the production counter is empty, AC-31) | owner only, as the profile today (Q-21 (nfe) (a)) |

## Out of scope

- Voiding numbers of a series other than the profile's current one (a later item, if a series is ever changed with gaps).
- Choosing the numbers automatically and voiding without a person: always someone's decision, with a reason.
- Reusing a voided number.
- Issuing on series 890 to 999 (NF-e avulsa and the old SCAN contingency, reserved by SEFAZ), in any mode, contingency included.

## Open questions

Resolved 2026-12-17: Q-25 (nfe) (b) → AC-21, AC-22, AC-24 to AC-30 (series and last number start empty; the note is refused until filled; the owner types the last number issued). Q-26 (nfe) (a), with the series limited to 0 to 889 (890 to 999 reserved by SEFAZ) → AC-25, AC-32. Q-27 (nfe) (b) → AC-21, AC-31. Approved texts: the two sentences of AC-26, "A próxima nota será a nº {n}.", "A próxima nota em produção será a nº {n}.", "Próximo número: {n}", "Informe um número de 0 a 999.999.998.", "Informe uma série de 0 a 889.".

Resolved 2026-12-18: C1, AC-31's refusal approved. C2 (a): a series change asks the last number issued again per environment, never keeping the counter → AC-34 to AC-42. Q-28 and Q-29 (nfe) stay open, for later (C3).

For the user (in pt-BR, asked by the Maestro):
- **Q-30 (nfe).** Mudar a série com o perfil em produção: (a) o salvamento exige, junto, o número da última nota emitida em produção na nova série, e recusa sem ele (AC-39); (b) salva sem ele, e as notas de produção ficam recusadas até preencher (AC-36). Recomendação: (a): em produção, (b) deixaria a empresa sem emitir nota de venda logo depois de salvar, sem aviso na hora; em homologação nada é exigido.
- **Q-31 (nfe). Answered (a), user, 2026-12-24.** Número digitado menor do que uma nota que o próprio sistema já tem naquela série e ambiente (por exemplo, volta para uma série usada antes): (a) recusa, com o maior número já usado na mensagem (AC-40); (b) aceita, e a nota que cair num número já usado é barrada só na emissão, pelo índice único, com um erro técnico. Recomendação: (a): evita número repetido e o erro aparece para o proprietário, que sabe a resposta, e não para quem emite.
- The proposed texts of 2026-12-18: AC-38's field text, and AC-39's refusal (with Q-30). AC-40's was approved on 2026-12-24. AC-41's warning was approved on 2026-12-19 (by the Maestro under the user's delegation).
- **Q-28 (nfe).** Perfis já gravados com série de 890 a 999 (a faixa antiga aceitava até 999): (a) a série gravada fica como está (uma atualização nunca muda dado de produção), mas a nota é recusada com uma mensagem pedindo ao proprietário que mude a série, e ele só salva o perfil de novo com série de 0 a 889 (AC-33); (b) a atualização troca a série sozinha (por exemplo para 1), o que muda dado de produção e precisa de aprovação explícita. Recomendação: (a).
- **Q-29 (nfe).** Passar para produção com a série vazia: (a) recusa a troca também, com o texto aprovado "Falta preencher a série da nota fiscal. Preencha no Perfil fiscal."; (b) permite, e as notas são recusadas até preencher (AC-26). Recomendação: (a), pelo mesmo motivo da Q-27.
- The proposed texts: AC-33's refusal, the label "Número da última nota emitida nesta série", and the hint "nenhuma nota emitida ainda nesta série".

Also for the user: the explicit approval of slice 0's unique index change (asked by the Maestro with the DBA's plan). A-8 (nfe) is no longer asked (user, 2026-12-17): the production counter is a setting the owner fills before the first production note (AC-20). For the user (moved from the accountant): A-9 (nfe) (the reminder before the deadline, AC-17). Technical, for the Architect: slice 0's schema, the lost answer (AC-8), the new status value (`voided`, an added value in a `CHECK`), the tables, and the export's page weight.
