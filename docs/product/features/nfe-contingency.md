# Issuing NF-e in contingency (SEFAZ unavailable)

**Status:** slice 1 (SEFAZ's status and the stuck notes made visible, the owners told) ready; slice 2 (issuing in contingency) specified, **waits only for the user's answer** to A-6 and A-7 (nfe) (no longer the accountant's, 2026-12-17). User answers 2026-12-16: Q-7, Q-8, Q-9 (nfe) as recommended; every text approved (Q-12 (nfe)) · **Backlog:** #18 · **Modules:** `fiscal`; `app` (jobs, the assistant's classes); `notification` and `shared_kernel` (slice 1, the owners' message); `mcp`; frontend · **Company kinds:** `Farm`, `GrainMerchant`

Rules today: [fiscal, Issuing engine](../../../backend/crates/fiscal/docs/issuing.md#issuing-engine) (cStat 108, 109, 656, 999 are gateway failures: the note stays `Processing`), [Issuing a note for a sale](../../../backend/crates/fiscal/docs/issuing.md#issuing-a-note-for-a-sale) (the 5-minute check), [fiscal, Pending](../../../backend/crates/fiscal/docs/pending.md) (item 2). The taxes of a note in contingency are the sale's rule: contingency adds no CFOP and no tax.

## Problem

When the SEFAZ of Paraná, the issuing state, is down, the note stays "Processando" and the truck waits at the gate with no DANFE. Today the system only retries every 5 minutes; nobody is told that the problem is SEFAZ, not the data, and there is no other way to get the load out legally. The law gives contingency modes for this; which one the company uses is the accountant's answer.

Who has it: the office clerk with a truck waiting; the owner, who decides to enter contingency and answers to the accountant.

## Contingency modes for NF-e model 55 (legal facts, for the accountant's answer)

| Mode (`tpEmis`) | How it works | What it needs from the system |
|---|---|---|
| SVC-AN (6), SVC-RS (7) | SEFAZ activates a virtual authorizer; the note is sent online there and authorized as usual. For Paraná, SVC-RS | another URL, `tpEmis`, `dhCont`, `xJust`; only while SEFAZ has activated it |
| EPEC (4) | an advance event registered at the national environment; the DANFE prints on plain paper; the note goes to the SEFAZ of Paraná later, within SEFAZ's deadline | a new event, the DANFE with the contingency mark, the later transmission and its tracking |
| FS-DA (5) | the DANFE printed on security paper (formulário de segurança) bought by the company; the note goes later | the paper forms, their control, the later transmission |

The series 900 to 999 belonged to the old SCAN contingency and 890 to 899 to the NF-e avulsa; both are reserved by SEFAZ, so the company's system **never** issues on 890 to 999, in contingency or not (user, 2026-12-17, Q-26 (nfe); [fiscal, Series and last number start empty](../../../backend/crates/fiscal/docs/profile-and-certificate.md#series-and-last-number-start-empty)). Every mode above uses a series of 0 to 889.

The **offline** contingency (`tpEmis` 9) is for NFC-e (model 65), not for this note. None of these modes helps when the **warehouse's own internet** is down: the system is online, and this feature covers only SEFAZ's outages (Q-9 (nfe), decided 2026-12-16).

## User stories

- **US-1.** (slice 1) As an office clerk, I want to see that SEFAZ is unavailable, and not a problem with my data, when a note stays "Processando", so that I tell the driver and the owner what is happening.
- **US-2.** (slice 1) As an owner, I want to be told when SEFAZ is down and notes are waiting (Q-8 (nfe)), so that I decide on contingency in time.
- **US-3.** (slice 2) As an owner, I want to put the company in contingency with a reason, in the mode the accountant chose, so that the trucks leave with a valid document.
- **US-4.** (slice 2) As an office clerk, I want the notes issued in contingency marked and sent to SEFAZ by the system when it is back, so that I don't keep a list by hand.

## States

Slice 1 changes no state. Slice 2 (proposal, pending A-6 (nfe)):

| Company state | Shown as | Effect on new notes |
|---|---|---|
| normal | — | as today |
| `Contingency { mode, since, reason, by }` | banner "Emissão em contingência ({modo}) desde {data hora}. Motivo: {motivo}." on the notes screens | issued in that mode (`tpEmis`, `dhCont`, `xJust` from the state) |

| Note in contingency | Shown as | Effect |
|---|---|---|
| issued, awaiting SEFAZ (EPEC, FS-DA) | "Em contingência: aguardando envio à SEFAZ" | the DANFE printed with the contingency mark; the load may leave per the mode's rules |
| sent after the return | as today (`Authorized`, `Rejected`, `Denied`) | a rejection after the load left needs the accountant's procedure (A-7 (nfe)) |
| SVC-authorized | `Authorized`, "Autorizada em contingência (SVC-RS)" | none beyond the mark |

## Acceptance criteria

### Slice 1: SEFAZ's status, visible (no accountant dependency)

- **AC-1** Given a note `Processing` whose latest SEFAZ attempt was a gateway failure (cStat 108, 109, 656, 999, or no answer), then the note and the issue dialog say: "A SEFAZ não está respondendo agora. A nota será enviada de novo automaticamente a cada 5 minutos. Não emita outra nota para esta venda." (today the dialog shows only "Processando"). The cStat is recorded in `answers` as today, or the failure in a new field the Architect chooses, so the screen tells SEFAZ's unavailability apart from a note simply waiting.
- **AC-2** The notes screen shows "Situação da SEFAZ" from SEFAZ's status service (`NfeStatusServico`) for the profile's state and environment, read at most once every 5 minutes per company (by the 5-minute check, never per screen open): "Disponível", "Indisponível desde {hora}", or "Sem informação". The status service's call is a gateway method of `NfeGateway` (`status`), with the certificate as for every SEFAZ call.
- **AC-3** (Q-8 (nfe) (a)) Given SEFAZ unavailable on two checks in a row and at least one note `Processing`, then each owner gets one message by e-mail and WhatsApp: "A SEFAZ está fora do ar desde {hora}. {n} nota(s) de {empresa} aguardam envio. O sistema tenta de novo a cada 5 minutos." and one "A SEFAZ voltou. As notas pendentes estão sendo enviadas." when it comes back; at most one pair per episode. A new event `SefazUnavailabilityDetected` (name for the Architect) in `shared_kernel`, consumed by `notification`.
- **AC-4** The status reads write no audit (reads); a message sent is a `Delivery` in `notification`; the job's own `ActionPerformed` only if it writes the company's status (Architect).
- **AC-5** The assistant reads "Situação da SEFAZ" through the notes' read (`full_read`); nothing to confirm.

### Slice 2: issuing in contingency (waits for A-6, A-7 (nfe))

Who enters and how is decided (Q-7 (nfe), 2026-12-16); the mode's flow (AC-7, AC-8) is a proposal so the accountant's answer can be checked against it. Nothing here is built before A-6 and A-7 (nfe).

- **AC-6** Given a member who is an owner or has `invoice:create` (Q-7 (nfe): the truck is waiting and the owner may be away), when he chooses "Entrar em contingência" with a reason of 15 to 256 characters (the NF-e's `xJust`), then the company enters the mode of A-6 (nfe) from that moment (`dhCont`), and the banner shows. With SVC-RS, entering is refused while SEFAZ hasn't activated the SVC: "A SEFAZ ainda não ativou a contingência (SVC-RS). Tente de novo em alguns minutos." The system never enters by itself: when AC-3's conditions hold, the notes screen suggests "Entrar em contingência" to whoever may do it.
- **AC-7** Given the company in contingency, when a note is issued, then it carries `tpEmis`, `dhCont`, and `xJust` and follows the mode's flow; its number comes from the same series (whether a separate series is needed is A-6 (nfe), now the user's); any series used is 0 to 889, never 890 to 999 (Q-26 (nfe)).
- **AC-8** Given a note left `Processing` from before the contingency, when the same sale needs a note in contingency, then the system follows the accountant's procedure (A-7 (nfe)); the proposal: the old note is queried when SEFAZ returns, cancelled if it was authorized, and its number voided (#17) if SEFAZ doesn't have it.
- **AC-9** The company leaves contingency by itself when SEFAZ is back (AC-2 "Disponível" on two checks in a row), or earlier by "Sair da contingência" with the same permission (Q-7 (nfe)); leaving by itself is audited with actor `System`. The notes still awaiting SEFAZ are sent by the 5-minute check.
- **AC-10** Audit: entering and leaving are `fiscal.contingency.enter` and `fiscal.contingency.leave` (the reason a personal field); each note keeps its mode.
- **AC-11** Assistant: entering and leaving are `write_s` operations with a preview ("Ao confirmar, as próximas notas da empresa são emitidas em contingência ({modo})."), always the member's own confirmation in production, as AC-36a.

## Permissions

| Action | Who |
|---|---|
| see SEFAZ's status (slice 1) | owner or `invoice:read` |
| the owners' message (slice 1) | owners only, as the certificate warning |
| enter or leave contingency (slice 2) | owner or `invoice:create`; leaving also by the system (Q-7 (nfe)) |

## Out of scope

- An offline mode for the warehouse's internet (Q-9 (nfe), decided: SEFAZ outages only).
- NFC-e (model 65) and its offline contingency.
- Choosing the mode in code before the accountant's answer.

## Open questions

For the user (moved from the accountant, user 2026-12-17: the accountant is no longer asked; [fiscal, Pending 2](../../../backend/crates/fiscal/docs/pending.md)): A-6, A-7 (nfe), which block slice 2. The mode and the procedure are how the system works, not tax values, so they are not settings the accountant fills.
