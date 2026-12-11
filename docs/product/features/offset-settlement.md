# Encontro de contas: offsetting a payable against a receivable of the same partner

**Status:** specified (user decisions of 2026-12-10 recorded, two rounds; Q-16 to Q-18 open; depends on [period-close](period-close.md) and, for sócios, [partner-current-account](partner-current-account.md), both specified in parallel) · **Track:** Full (money and a migration) · **Modules:** `finance` (titles, settlements, offsets, documents, reports, export, audit), `mcp` and `app` (assistant operation and its enricher), frontend; `weighing` and `inventory` if Q-16 (a) · **Company kinds:** `Farm` and `GrainMerchant` · **Backlog:** #126 · Rules: [Settlement, the offset, and the encontro de contas](../../backend/crates/finance/docs/titles-and-settlements.md#settlement), [Barter](../../backend/crates/finance/docs/contracts.md#barter), [ADR 0003](../adr/0003-barter-offset.md), [withholdings](../../backend/crates/finance/docs/withholdings.md), [documents](../../backend/crates/finance/docs/documents.md), [expense report](../../backend/crates/finance/docs/expense-report.md), [categories and the report](../../backend/crates/finance/docs/categories-and-report.md), [receiving capacity](../../backend/crates/finance/docs/receiving-capacity.md), [Settings, sócios](../../backend/crates/finance/docs/board-price-and-settings.md), [integration](../../backend/crates/finance/docs/integration.md), [assistant](mcp-assistant.md), [titles-and-settlements, Pending](../../backend/crates/finance/docs/titles-and-settlements.md#pending-do-not-implement-until-defined)

## Problem

A partner often both owes the company and is owed by it, and the two debts are settled against each other, with no money moving: the encontro de contas. Typical case: a producer sells grain to the cerealista while he still owes it for an advance or for inputs; the sale is settled against the debt and only the difference, if any, is paid in money.

Today the only way to record it is a settlement on some bank or cash account (`account_id` is required on `POST /settlements`), which moves a balance that never moved and shows a payment and a receipt that never happened. A settlement without an account already exists, the offset ("Compensado na troca", ADR 0003), but only the barter creates it, automatically. The user asked to generalize that concept instead of creating a parallel one.

The case that started it (Dr. Marco, who sold corn to SCVC Cerealista on 23/09/2026 against bills the Cerealista paid for him) is a sócio's: the user decided (2026-12-10) that sócios go through a new feature, "Conta corrente de sócio" ([partner-current-account](partner-current-account.md)); this feature is for partners who are not sócios (Q-17).

Who has it: the finance clerk and the owners, of a grain merchant and of a farm.

## Decisions

| Topic | Decision | Who |
|---|---|---|
| Do it, as a generalization of the existing offset | one operation links one payable installment and one receivable installment, same amount, same date, creating two settlements of kind `offset` with no account, linked to each other by one offset record; no parallel concept | user, 2026-12-10 (request) |
| Reason and document | a reason (description) is required; attaching the agreement document is optional | user, 2026-12-10 (request) |
| Reversal | reversing one side reverses both, atomically; never a hard delete; audited on create and on reverse | user, 2026-12-10 (request) |
| Money | no bank or cash balance changes | user, 2026-12-10 (request) |
| Assistant | preview and confirmation, like every write | user, 2026-12-10 (request) |
| Who may be offset | only titles of the **same partner**, in the **same company** | user, 2026-12-10 |
| Partial offsets | allowed: the amount is at most the open balance of each installment; the remainder stays open | user, 2026-12-10 |
| Funrural | a purchase with Funrural withheld is offset by its **net** amount (the producer's payable); the withholding stays owed by the company to the government | user, 2026-12-10 |
| Date | the date of the agreement, typed by the user; never the NF's date or a due date | user, 2026-12-10 |
| Track and timing | Full track (money and a migration); code starts only after the ADR is approved and the `finance` module is free (after #123 ships to production) | user, 2026-12-10 |
| Production data | no existing row changes; existing barter offsets keep working unchanged; any narrowing or removal in the database needs the user's explicit approval | standing rule (`backend/docs/production-data.md`), restated 2026-12-10 |
| Q-1 Permission | `settlement:create` records it; `settlement:delete` reverses it; no new permission (rejected: a new `offset:create`) | user, 2026-12-10 |
| Who may record (addition) | the 2026-12-10 rule stays (a real offset, `settlement:create`, no new permission), plus: **an owner is required** when the payable in the encontro was created by the same member who records the encontro **and** created after the partner's receivable (AC-22a); a list filter "Encontros por autor" lets the user audit the encontros where one person created the payable and another made the offset (AC-22b). No existing data changes: a payable with no recorded author is "Autor desconhecido" and needs an owner as the same-author case; "Sistema" and "Integração" payables never trigger it; only a person records an encontro, an integration key gets 403 (AC-22c) | user, 2026-12-11 |
| Q-2 Which titles | every title with a partner, except an employee payment's (origin `EmployeePayment`) and the month's withheld-tax payable (origin `MonthlyWithholding`) (rejected: all with a partner; only manual, purchases, sales, input purchases) | user, 2026-12-10 |
| Q-3 Installments | one installment per side; several encontros cover several installments; a later slice only if frequent (rejected: several installments or titles per side) | user, 2026-12-10 |
| Q-4 Date limits (changed from the recommendation) | today (Brasília) or earlier, **and** not inside a closed period (an account closed for that month, or the month closed), as [period-close](period-close.md) defines it; the closed-period check is a dependency (rejected: any date; today or earlier with no period check) | user, 2026-12-10 |
| Q-5 Interest, fines, discounts | none, as the barter offset; a difference is settled on the remaining amount by an ordinary payment (rejected: interest or discount on one side) | user, 2026-12-10 |
| Q-6 Undoing the origin (changed from the recommendation) | reverting or canceling the operation that generated a title (purchase, sale, or any other origin operation) is **blocked** while that title has a live encontro: "Estorne o encontro de contas primeiro."; no automatic reversal, and never an encontro left without its origin (rejected: as with a payment, the operation `Reverted`; automatic reversal as the barter's). The event-driven reversals are Q-16 | user, 2026-12-10 |
| Q-7 Reports | a figure of its own, "Pago por encontro de contas", next to the barter's (labelled "Pago em troca"), both inside "Pago"; the same apart for what was received (rejected: one figure for both kinds of offset) | user, 2026-12-10 |
| Q-8 Receiving capacity | "Caixa" unchanged; the open-title figures ("Vendas a receber", "A pagar a produtores") follow the titles (rejected: keep the offset titles counted as open) | user, 2026-12-10 |
| Q-9 Agreement document | one document of type "contrato", linked to both settlements of the encontro ("contrato" becomes allowed on an offset's settlement: a widened CHECK, no row changes), uploaded in the same dialog right after saving; kept 5 years as the other fiscal and contract documents (rejected: "outro"; "contrato" on the titles) | user, 2026-12-10 |
| Q-10 Wording | label "Encontro de contas" and the line "Compensado com a conta a receber "{descrição}", parcela {n}" (or "a conta a pagar"), linking to it, then "Motivo: {motivo}"; the barter keeps "Compensado na troca" (rejected: "Compensado com título {id curto}") | user, 2026-12-10 |
| Q-11 Screen texts | approved as proposed (see Texts) | user, 2026-12-10 |
| Q-12 Reversal reason (changed from the recommendation) | reversing an encontro **requires a reason** (it has no bank statement as evidence), kept with the offset and audited (rejected: no reason, as other estornos) | user, 2026-12-10 |
| Q-13 Company kinds | farm and grain merchant (rejected: grain merchant only) | user, 2026-12-10 |
| Q-14 Categories and links | no restriction: each title keeps its own category, plantio, and purchase request, and counts in its own category (rejected: same category only) | user, 2026-12-10 |
| Q-15 Dr. Marco (changed from the recommendation) | no manual receivable is created for Dr. Marco; sócios go through the new "Conta corrente de sócio" ([partner-current-account](partner-current-account.md)); #126 is for partners who are not sócios (rejected: register a manual receivable; create it from the bills). How a sócio's title is treated here is Q-17 | user, 2026-12-10 |
| One model without a bank account | the Software Architect evaluates one coherent model for compensating without a bank account: this offset, the sócio's current account, and #71's customer credit (ADR 0024) | user, 2026-12-10 |

## Texts

Approved by the user (Q-11, 2026-12-10) unless marked proposed:

| Where | Text |
|---|---|
| Button on a title | Encontro de contas |
| Dialog title | Encontro de contas com {parceiro} |
| Fields | Valor · Data do acordo · Motivo · Acordo (opcional) |
| Confirmation | As duas contas serão baixadas em {valor}, sem movimentar conta bancária ou caixa. |
| Settlement line (Q-10) | Encontro de contas · Compensado com a conta a receber "{descrição}", parcela {n} (or "a conta a pagar") · Motivo: {motivo} |
| Reversal dialog | Estornar o encontro de contas? As baixas das duas contas serão estornadas. |
| Reversal reason field | Motivo do estorno (proposed) |
| Errors | As duas contas precisam ser do mesmo parceiro. · Escolha uma conta a pagar e uma conta a receber. · Informe a data do acordo. · Informe o motivo do encontro de contas. · Esta conta não pode entrar em um encontro de contas. |
| Future date | A data do acordo não pode ser depois de hoje. (proposed) |
| Reversal without reason | Informe o motivo do estorno. (proposed) |
| Origin undone (Q-6) | Estorne o encontro de contas primeiro. (user) |
| `settlement_is_offset` (both kinds) | Esta baixa é uma compensação e não pode ser editada. Estorne a compensação para refazê-la. |
| Export type | Encontro de contas |
| Reports | Pago por encontro de contas · Recebido por encontro de contas (proposed, the receiving side of Q-7) · Pago em troca |

## How it works

1. The clerk opens a payable (or a receivable) of the partner and chooses "Encontro de contas".
2. The screen lists the partner's open installments of the other kind; the clerk picks one installment, types the amount (at most what each installment still owes), the date of the agreement, and the reason, saves, and may then attach the agreement in the same dialog.
3. On save, both installments are settled by that amount, each by a settlement of kind `offset`, with no account and no transaction; one offset record ties them.
4. Reversing (estorno) either settlement, with a reason, reverses both; the offset and its settlements stay in the history as reversed.

Example (used in the AC): producer João Pereira (not a sócio). His corn purchase of 23/09/2026, gross R$ 50.000,00, Funrural 1,63% withheld (R$ 815,00), producer's payable R$ 49.185,00 (net), open. A manual receivable of his, "Adiantamento para a colheita", R$ 60.000,00, open. Agreement signed on 25/09/2026; September 2026 not closed.

## User stories

- As a finance clerk, I want to settle a producer's grain payable against what he owes the company, so that both titles show the truth without a fake payment on a bank account.
- As a finance clerk, I want to offset only part of a title, so that the rest stays open and is paid or received in money.
- As a finance clerk, I want to undo an encontro de contas recorded by mistake in one step, saying why, so that both titles reopen together and nothing is lost from the history.
- As an owner, I want the reports to count an encontro de contas as paid and received but show it apart, so that I see what was settled without cash.
- As an owner, I want to see, on each title, which title it was offset with and why, with the agreement attached, so that I can answer the partner or the accountant.
- As a member using the AI assistant, I want to ask it to record an encontro de contas, so that it shows me exactly what it will do and records it only when I confirm.

## Acceptance criteria

Rules: [Encontro de contas](../../backend/crates/finance/docs/titles-and-settlements.md#encontro-de-contas-126) in `titles-and-settlements.md`; what is still open is in its Pending.

### Recording it

- **AC-1 (create).** Given the example's payable (R$ 49.185,00 open) and receivable (R$ 60.000,00 open) of João Pereira, when a member with `settlement:create` records an encontro de contas between one installment of each, of R$ 49.185,00, dated 25/09/2026, with the reason "Acordo de 25/09: milho de 23/09 abatido do adiantamento", then in one transaction one offset record and two settlements of kind `offset` are created, one on each installment, each of R$ 49.185,00, dated 25/09/2026, with no account; the payable is "Pago" and the receivable "Parcial", with R$ 10.815,00 open. One installment per side (Q-3).
- **AC-2 (same partner).** Given a payable and a receivable of two different partners, then 422 "As duas contas precisam ser do mesmo parceiro." and nothing is written. A title without a partner (a payable "Sem favorecido", an inter-company title) is refused with the same text.
- **AC-3 (one of each kind).** Given two payables, or two receivables, then 422 "Escolha uma conta a pagar e uma conta a receber.", nothing written.
- **AC-4 (same company).** Given a title or installment of another company, or one removed, then 404 `not_found`, as every finance route answers.
- **AC-5 (amount).** Given an amount of 0 or less, then `invalid` on `amount`; above the open amount of either installment, then 422 `settlement_exceeds_installment` ("O valor passa do que falta pagar desta parcela.") naming which side; above the R$ 100 bilhões cap, `invalid` as every money input. An amount below both open amounts leaves the remainder of each open ("Parcial").
- **AC-6 (date).** Given no date, then `invalid` on `settled_on` ("Informe a data do acordo."); given a date after today (Brasília), `invalid` on `settled_on` ("A data do acordo não pode ser depois de hoje.", proposed); the screen never prefills it from the NF, the purchase, or a due date, and both settlements take exactly the typed date. **Dependency ([period-close](period-close.md)):** given a date inside a closed month, the encontro is refused with the closed-period error that feature defines; how "an account closed for that month" applies to a settlement with no account is Q-18. Until period-close is built there is no closed period, and only the "today or earlier" rule applies.
- **AC-7 (reason).** Given no reason, or one blank after trimming, longer than 200 characters, or holding a control character, then `invalid` on `reason` ("Informe o motivo do encontro de contas."). The reason is shown on both titles' settlements and is a personal field in the audit record.
- **AC-8 (no interest or discount).** The encontro carries no interest, fine, or discount on either side; a body with them is `invalid`.
- **AC-9 (which titles).** Given a title of origin `EmployeePayment` or `MonthlyWithholding` on either side, then 422 "Esta conta não pode entrar em um encontro de contas.", nothing written. Every other origin with a partner may enter (manual, purchase, sale, fixation, withdrawal, freight, input purchase, brokerage, service statement, waiver shortfall charge), each title in any category, with any plantio or purchase request (Q-14). A sócio's title follows Q-17.
- **AC-10 (concurrency).** Given two writes at the same moment on the same installment (two encontros, or an encontro and a payment), then the second answers 409 `conflict` or `settlement_exceeds_installment`, and the installment's settled amount never exceeds its amount. Both titles are saved with their versions, in the order of their ids.

### Money and reports

- **AC-11 (no account movement).** Given the encontro of AC-1, then no transaction is created, no account balance changes, the accounts' statements are unchanged, `GET /settlements?account_id=` never returns its settlements, and the receiving capacity's "Caixa" is unchanged; its "A pagar a produtores" falls by R$ 49.185,00, since the purchase's payable is settled, and "A receber" doesn't change, since the panel doesn't count manual receivables (Q-8).
- **AC-12 (Funrural by the net).** Given the example's purchase, then the encontro is limited by the producer's payable, which is the net (R$ 49.185,00); the month's Funrural payable (to the tax's payee) is untouched and stays owed (R$ 815,00 in competence 09/2026, unless the NF moves it); the purchase's withholdings, competence, and the withheld list don't change.
- **AC-13 (reports count it, apart).** Given the encontro of AC-1 and a report period that includes 25/09/2026, then the category report counts R$ 49.185,00 in `done` of "Compra de grão" and of the receivable's income category, each also in its own figure of what was done by encontro; the expense report counts it in `paid` on 25/09/2026, under the partner in the suppliers, and also in "Pago por encontro de contas"; a barter offset counts in "Pago em troca" (today's `offset_paid`) and never in the encontro's figure. Field names: the Architect.

### Showing it

- **AC-14 (title detail and settlements list).** Given either title of AC-1, when the member opens it, then its settlement shows "Encontro de contas", the line "Compensado com a conta a receber "Adiantamento para a colheita", parcela 1" (on the receivable: "a conta a pagar" and the purchase's description) linking to the other title, the date, the amount, and "Motivo: {motivo}"; the account column shows none. A barter offset keeps "Compensado na troca". Each settlement's answer carries `kind` `offset` and the offset record with the other side's title and installment.
- **AC-15 (agreement attached).** Given an encontro just saved, when the member attaches the agreement in the same dialog, then one document of type "contrato" is created through the existing documents (ADR 0016), with their limits (10 per target; PDF 20 MB, photo 10 MB), linked to both settlements of the encontro, and kept 5 years from its date as the other contract documents; "contrato" is accepted only on an offset's settlement, a comprovante or recibo stays refused on any offset (`offset_has_no_payment`), and the encontro never counts as "sem comprovante" or "com comprovante". Attaching is optional; the encontro is saved without it.
- **AC-16 (export).** Given a company export, then `baixas.csv` shows each side with the type "Encontro de contas" and the offset's id, with the account empty, and `compensacoes.csv` lists the offset with its reason, amount, date, both titles, creation, and reversal with its reason; barter rows stay as today ("Compensação na troca", with contract and sale).

### Reversing it

- **AC-17 (reverse both, with a reason).** Given the encontro of AC-1, when a member with `settlement:delete` reverses (estorno) either of its two settlements with a reason, then in one commit both settlements and the offset record are marked removed (never deleted), the reason is kept with the offset, both installments reopen by R$ 49.185,00, and both titles show the settlements as "estornada". Without a reason, or with one blank, over 200 characters, or with a control character: `invalid` on `reason` ("Informe o motivo do estorno.", proposed), nothing changes. A stale title version answers 409 and writes nothing. A barter offset's estorno keeps today's rule (no reason). Whether an encontro dated in a closed month may be reversed is Q-18.
- **AC-18 (no edit).** Given a settlement of an encontro, when a member tries to correct it (`PATCH /settlements/{id}`), then 422 `settlement_is_offset` ("Esta baixa é uma compensação e não pode ser editada. Estorne a compensação para refazê-la.", also for the barter's) and nothing changes.
- **AC-19 (guards on the titles).** Given a title with a live encontro, then it counts as settled for every existing guard: its installments can't be edited, it can't be removed, a generated title's revaluation is refused (`title_has_settlements`), as with a payment.
- **AC-20 (origin can't be undone).** Given a title generated by an operation (a purchase, sale, withdrawal, input purchase, freight, fixation, brokerage, service statement, or waiver shortfall charge) with a live encontro, when a member reverts, cancels, or removes that operation through a finance route, then 422 "Estorne o encontro de contas primeiro." and nothing changes; the encontro is never reversed automatically and never left without its origin. When the undo starts outside `finance` (a ticket reversed or corrected, a stock reversal, the scale's deletion), the behaviour follows Q-16.

### Audit, permissions, assistant

- **AC-21 (audit).** Given a create, then an audit record of the offset with both settlements, both titles, amount, date, and reason (marked personal), the partner as subject, the actor and the moment; given a reversal, a record with the same snapshot before, its removal after, the reversal's reason (marked personal), and who reversed it. Reads write no record.
- **AC-22 (permission).** Given a member without `settlement:create`, then 403 and the screen hides "Encontro de contas"; reversing needs `settlement:delete`. A member who can't read one of the titles never sees it among the candidates.
- **AC-22a (owner when the same member created the payable after the debt; user, 2026-12-11).** Given a partner's receivable created on 20/09/2026 and a payable to him created on 23/09/2026 by member Ana, when Ana, who has `settlement:create` but is not an owner, records an encontro between them, then 403 and nothing is written: "Você criou esta conta a pagar depois da dívida do parceiro. Este encontro de contas precisa ser feito por um dono da empresa." (proposed). An owner records it as AC-1. The rule applies only when both hold: the payable's creator is the member recording the encontro, and the payable was created after the receivable (by creation moment, not by due date or document date). A payable created by another member, by an owner, or before the receivable follows AC-22 alone. The assistant applies the same check to the member it acts for. The refusal is audited as any 403.
  - **Unknown author (user, 2026-12-11).** No existing data changes: payables created before the system records who created them keep no author (no backfill). Such a payable is treated as the same-author case: when it was created after the receivable, the encontro needs an owner, with the same refusal for anyone else.
  - **System and integration (user, 2026-12-11).** A payable created automatically by the system (`System`) or by an integration key has a known author, "Sistema" or "Integração", and never triggers this rule.
- **AC-22c (only a person records an encontro; user, 2026-12-11).** Given an integration key (or `System`), when it tries to record or reverse an encontro de contas, then 403 `forbidden` and nothing is written; only a person (a member, directly or through the assistant's preview and confirmation, AC-23) records one.
- **AC-22b (filter "Encontros por autor"; user, 2026-12-11).** Given the list of encontros de contas (the settlements of kind `offset` with origin encontro, in "Financeiro", with `settlement:read`), when the user filters "Encontros por autor", then they choose: the member who recorded the encontro; the member who created the payable; and "Conta a pagar criada por outra pessoa" (the payable's creator differs from who recorded the encontro), or "Mesma pessoa" (the same member, which AC-22a lets only an owner do), and "Autor desconhecido" (payables created before the author was recorded); a payable created by the system or an integration shows "Sistema" or "Integração" as its author. Each row shows who created the payable and when, who recorded the encontro and when, the partner, the amount, the date of the agreement and the reason. The filter and these columns are in the CSV export too.
- **Note for the Architect (AC-22a, AC-22b):** a title stores `created_at` but no creator; who created it is in the audit record only. Who created the payable (and, for a generated payable, the member who registered its origin operation, such as the purchase) must be readable by the check and the filter: a column or a read from the audit, the Architect's choice, with no change to existing rows (user, 2026-12-11): what can't be known is "Autor desconhecido" and follows AC-22a's unknown-author rule; the author kind (member, Sistema, Integração, unknown) must be told apart. A payable created by `System` or an integration key never triggers AC-22a.
- **AC-23 (assistant).** Given a member with a connection consented "Acesso completo" for the company and the permission, when the assistant records an encontro, then `preview_write` shows, with nothing written, the partner, both titles and installments, the amount, the date, the reason, what stays open on each side after it, and "O saldo das contas não muda."; only `apply_confirmed` with that preview records it. A reversal's preview shows its reason and that both sides are reversed. A correction stays refused in the preview (`settlement_is_offset`). A company consented read only, a title of an employee, or a member without the permission is refused as every assistant write. Until its enricher exists, the operation stays `closed` to the assistant.

### Company kinds and sócios

- **AC-24 (company kinds).** Given a farm or a grain merchant, then the encontro works the same in both.
- **AC-25 (sócio).** Given a partner who is a sócio in the company's Settings (`shareholder_ids`), then his titles follow Q-17; until answered, the encontro isn't built for them.

### Release

- **AC-26 (barter unchanged).** Given the barter, then its offsets are still planned, labelled "Compensado na troca", reversed with their sale without a reason, and counted in "Pago em troca" exactly as today; an encontro de contas never counts in a contract's barter (`offset_value`, `remaining_value`).
- **AC-27 (no stored data changes).** Given the release, then no stored title, settlement, offset, or document changes; every existing offset reads as a barter offset; the storage only widens (an offset without contract and sale, the reasons, "contrato" on an offset's settlement) and the down migration refuses while any encontro exists. Any narrowing or removal goes to the user first.

## Out of scope

- Several installments, or several titles, on one side of one operation (Q-3: a later slice only if frequent).
- Sócios: their compensations go through "Conta corrente de sócio" ([partner-current-account](partner-current-account.md)).
- Offsets between two partners, even of the same group of CNPJs (#71 S5) or the same establishment (#124), or between two companies (inter-company payments, ADR 0025, are a separate concept). Changed by the user on 2026-12-11: offsets and "Não cobrar" between the Fazenda and the Cerealista use this same mechanism, in #131 ([intercompany-balances](intercompany-balances.md), on `agent/po-socio`); this spec still covers only the same partner in one company.
- Offsetting a payroll title or the Funrural month payable, or any tax owed to the government.
- Interest, fines, or discounts on an encontro.
- Proposing encontros automatically (matching a partner's open titles).
- The notas fiscais: nothing changes in `fiscal`.

## Open questions

- **Q-16: An undo that starts outside `finance`.** A purchase, sale, withdrawal, or input purchase is undone by the `Reversal` of its stock movement, which `inventory` has already applied when `finance` hears of it (a ticket reversed or corrected in `weighing`, a reversal in `inventory`, the scale's automatic reversal of a deleted ticket, ADR 0008); `finance` can't refuse it there, and today it makes the operation `Reverted` and keeps the title. | Recommended: (a) block before the stock moves: `weighing`'s and `inventory`'s reversal and correction ask `finance` (a new query behind a port) whether the operation's title has a live encontro and refuse with "Estorne o encontro de contas primeiro."; the scale's automatic reversal treats it as linked and leaves the ticket for the review screen; if an event still arrives (a race), `finance` keeps today's fallback (operation `Reverted`, title and encontro kept) and lists it for review (why: it honours the user's block where the user acts, and never loses money data in a race) | Options: (a) block upstream with the fallback / (b) only the fallback (operation `Reverted`, title and encontro kept, a warning on the title)
- **Q-17: A sócio's titles.** The docs don't settle it. | Recommended: refused from the release on, on either side, with "Encontro de contas de sócio é feito na conta corrente do sócio." (proposed), also before the current account exists (sócio cases wait for it); an encontro recorded before the partner became a sócio stays as history and can still be reversed (why: one place for a sócio's compensations, as the user decided; no double path to reconcile later) | Options: refused always / allowed until the current account exists / refused only once it exists
- **Q-18: The closed period for a settlement with no account.** The user's rule names "an account closed for that month, or the month closed"; an encontro has no account. | Recommended: only the company's month close applies, judged on the encontro's date; the reversal of an encontro dated in a closed month is refused too, with the same error, following what [period-close](period-close.md) decides for the estorno of a settlement (why: the date is the agreement's and is in the closed month's figures; a reversal would change them) | Options: month close on create and on reverse / month close on create only

## Notes for the team

- **Slices.** One slice delivers the whole value: create, show, reverse, reports, export (AC-1 to AC-22, AC-24 to AC-27); the assistant (AC-23) can follow as its own slice, the operation `closed` until its enricher exists (the pattern of `WAITING_FOR_AN_ENRICHER`). The attachment (AC-15) reuses the documents feature with only the "contrato" widening. AC-20's upstream block waits for Q-16; AC-25 for Q-17; AC-6's closed-period part for period-close.
- **Architect (ADR, before code).** Generalize ADR 0003's `Offset`: today `contract_id` and `sale_id` are required and `settled_on` is the sale's date; an encontro has neither, has a reason, a reversal reason, and one installment per side. Keep `SettlementKind::Offset` (so `has_settlements()`, the documents' `NO_RECEIPT_KINDS`, the estorno route, `settlement_is_offset`, and the assistant's refusal of corrections already cover it); add the offset's origin (barter / encontro) to tell them apart in labels, the report figures, and the contract's figures. Storage only widens (nullable columns, new columns with defaults, a widened documents CHECK); the down migration refuses while an encontro exists. Coordinate with the `settlements_kind_check` rule of ADR 0025 Delta 11.
- **One model without a bank account (user, 2026-12-10).** The Architect evaluates one coherent model for compensating without a bank account across this offset, the sócio's current account ([partner-current-account](partner-current-account.md)), and #71's customer credit (ADR 0024, kind `credit`, decided 2026-11-10, not on `main`), before this ADR is approved. **One shared mechanism (user, 2026-12-11):** the settlement without a bank account and "Não cobrar" (a waiver recorded with who, when and why) are designed once for #126, #128 and #131 ([intercompany-balances](intercompany-balances.md): offsets and waivers between the Fazenda and the Cerealista, which also writes in both companies). Priority: #126 and #131 together, right after #128 S0.
- **Database Architect:** review the migration (Full track).
- **Designer:** the dialog on the title's detail (candidates: the partner's open installments of the other kind, with open amount and due date), the attachment step after saving, the settlement line, and the reversal confirmation with its reason.
- **Timing (user, 2026-12-10):** code starts only after the ADR is approved and the `finance` module is free, after #123 ships to production; the closed-period check needs period-close.
- **Verification:** the full local verification (backend fmt, clippy, build, tests; frontend lint, typecheck, tests, build; end-to-end; license gate) runs on the PR's revision and is recorded in the PR body (rule of 2026-12-03, `docs/ops/delivery-and-resources.md` §10); QA [Security] reviews it (money, permissions, company isolation).
