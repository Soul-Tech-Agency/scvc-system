# Finance entry correction

**Status:** S1 ready · S2 ready · S3 ready · S4 ready (all questions answered 2026-11-09) · **Modules:** `finance` (transactions, transfers, settlements, accounts); `auth` (two new permissions); the assistant ([mcp-assistant](mcp-assistant.md)) through the same usecases · **Company kinds:** every kind that has `finance` · **Backlog:** to be numbered by the Maestro

Rules reused: [finance, Accounts and transactions](../../../backend/crates/finance/docs/accounts-and-transactions.md), [finance, Titles, installments, and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md), [planting expenses](../../../backend/crates/finance/docs/planting-expenses.md), [categories and report](../../../backend/crates/finance/docs/categories-and-report.md), [expense report](../../../backend/crates/finance/docs/expense-report.md), [finance Audit](../../../backend/crates/finance/docs/integration.md#audit), [document-attachments](document-attachments.md) (settlement receipts and their indicators).

> **Ended in part (FIN-S7, 2026-12-29):** S2 (correcting a payment) and the assistant's batch correction of S4 no longer exist, and S1 takes only description, category and plantio. A payment is reversed with a reason and registered again ("Estornar e lançar de novo"); a lançamento or transfer is reversed and registered again. **FIN-P6 (user, 2026-12-29; API and screens built, the API still takes a reversal without a reason while `REVERSAL_REASON_REQUIRED` is off):** the reversal takes a reason, and the reversed lançamento stays in the statement, marked "Estornado" and counting as zero ([rules](../../../backend/crates/finance/docs/accounts-and-transactions.md#usecases)). **A payment typed by mistake (user, 2026-12-30; API and screens built, seen when the proof of the refund is asked, `REFUND_PROOF_ACTIVE`):** where no money left or entered, the reversal takes only a reason, never the proof of the refund. AC-1, AC-5 and AC-12 to AC-24 below are history; past corrections and their audit are untouched.

## Problem

"Uma coisa que precisa ser possível é corrigir os lançamentos do financeiro" (user, 2026-11-09). Today a manual lançamento and a transfer can only be created or removed, a settlement (baixa) can only be registered or reversed (estorno), and an account's opening balance and opening date lock after its first lançamento. Any typo is fixed by removing and typing again, and a settlement's typo also means reversing it first.

Real cases given by the user [fact]:

1. Receivable settlements entered with the NF-e date instead of the PIX date (see "Finding: the NF-e date" below).
2. A settlement put on the PF account when the money left the PJ account.
3. A R$ 2.000,00 difference in the amount of a receipt from TX.
4. An account's opening balance typed as R$ 812 mil when it was R$ 437; fixing it took reversing and relaunching 168 settlements (the opening balance locks after the first lançamento).

## Users and outcome

- The owner, or a member allowed to, corrects the date, account, amount, category, or description of what was registered, in place, without removing and retyping, and the balances, reports, and title statuses follow at once.
- Who changed what stays in the audit (before and after), as for every change today.

## Decisions (user, 2026-11-09, "todas ★")

| # | Decision | Status |
|---|---|---|
| 1 | Correctable: manual lançamento, transfer, settlement. Installments of a title with settlements: later | confirmed |
| 2 | Edit in place; the audit keeps before and after. Rejected: reversal + automatic relaunch | confirmed |
| 3 | Manual: amount, date, account, category, description, plantio; no In↔Out switch. Transfer: amount, date, description, both accounts, both sides together. Settlement: date, account, amount (never above what the installment owes), interest, discount; its lançamento follows. A barter offset stays reversal-only | confirmed |
| 4 | A generated title's total and installments are still corrected at the operation; its settlements are corrected like any other | confirmed |
| 5 | No date lock (the account's opening date still applies); a finance period close is a future idea | confirmed |
| 6 | The existing audit only; no "corrigido em" mark and no required reason | confirmed |
| 7 | New permissions to edit a lançamento and a settlement, the owner's by default, grantable to members | confirmed |
| Q-A (a) | An account's opening balance is always correctable; its opening date only if it stays on or before the first lançamento; the kind stays locked; once the account has lançamentos, only the owner. Rejected: `account:update` for it; opening balance only | confirmed |
| Q-B (a) | No batch screen now: one by one on the screen (S2), batches through the assistant (preview, up to 100 per batch, each settlement with its own date and account). Rejected for now: a screen action moving selected settlements at once (a later slice if the assistant's batches aren't enough); one by one only | confirmed |
| Date warning | Yes: the assistant's settlement tool tells the member that the date is the payment's, not the note's | confirmed |
| Q-1 (a) | A lançamento or settlement whose saved account was removed is corrected only in what doesn't change that account's balance (date, description, category, plantio; on a settlement, interest/discount only if the net doesn't change); a new amount or account answers 422 `invalid` on `account_id`, "A conta {nome} foi removida. Para mudar o valor ou a conta, restaure a conta antes." | confirmed (2026-11-09) |
| Q-2 (a) | The assistant's settlement preview adds a non-blocking line when `settled_on` equals the installment's due date (assistant only, not the screen) | confirmed (2026-11-09) |

Names below such as `transaction:update`, `settlement:update`, and new error codes are PO proposals; the Software Architect may rename them, keeping the messages.

## Slices

| Slice | What | Depends on | Status |
|---|---|---|---|
| S1 | Correct a manual lançamento and a transfer | nothing | ready |
| S2 | Correct a settlement (and its lançamento) | nothing; independent of S1 | ready |
| S3 | Correct an account's opening balance and opening date | nothing | ready |
| S4 | Correct many settlements at once through the assistant, and the payment-date warning | S2 (its usecase) | ready |

User priority signal: cases 1–3 are S2; case 4 is S3. Proposed order: S2 and S3 first (they cover all four real cases), then S1, then S4 (needs S2's usecase).

## Acceptance criteria

### S1 — Manual lançamento and transfer

Example: account "Sicredi PJ" (opened 01/01/2026, opening balance R$ 1.000,00) and account "Caixa" (opened 01/01/2026); a manual Out "Conta de energia", R$ 850,00, on 10/10/2026, category "Energia", on "Sicredi PJ".

- **AC-1** Given the example, when a member with `transaction:update` changes it to R$ 580,00 on 12/10/2026, category "Manutenção", description "Conserto do secador", account "Caixa", then the same lançamento (same id) holds those values; "Sicredi PJ"'s balance grows by R$ 850,00 and "Caixa"'s falls by R$ 580,00; each account's `balance_after` is recomputed from that point; the category report and the expense report show R$ 580,00 under "Manutenção" on 12/10/2026 and nothing of it under "Energia" ([Accounts and transactions](../../../backend/crates/finance/docs/accounts-and-transactions.md), [categories and report](../../../backend/crates/finance/docs/categories-and-report.md), [expense report](../../../backend/crates/finance/docs/expense-report.md)).
- **AC-2** Given a manual Out, then its plantio can be set, changed, or cleared (`null`) by the correction, and the plantio's expenses follow; given a manual In, a plantio answers 422 `invalid` on `planting_id` as in `register` ([planting expenses](../../../backend/crates/finance/docs/planting-expenses.md)). This replaces "a lançamento's is set by its `register` only".
- **AC-3** The direction (Entrada/Saída) is never changed by a correction: sending a different direction answers 422 `invalid` on `direction` ("Não é possível trocar entrada por saída. Remova o lançamento e lance de novo."). A category of the other kind answers `category_kind_mismatch`, as today.
- **AC-4** The same rules as `register` hold for the new values: amount greater than 0; description required; a new account of the company not removed (a removed saved account: AC-34); a category of the company not removed; a date not before the (new) account's opening date (422 `invalid` on `occurred_on`, the existing message).
- **AC-5** Given a transfer of R$ 5.000,00 from "Sicredi PJ" to "Caixa" on 10/10/2026, when it is corrected to R$ 4.500,00 on 11/10/2026, from "Sicredi PJ" to "Banco do Brasil PF", description "Retirada", then both sides change together in one commit (same `transfer_id`, same ids): "Caixa" no longer has it, "Banco do Brasil PF" has the In of R$ 4.500,00, "Sicredi PJ" the Out of R$ 4.500,00, both on 11/10/2026. The correction can be started from either side. The same account on both sides answers 422 `invalid` on `to_account_id`, as in `transfer`; a date before either account's opening date, 422 `invalid` on `occurred_on`.
- **AC-6** Given a settlement's lançamento, when someone tries to correct it as a lançamento, then 422 `transaction_from_settlement` with the message "Este lançamento é de uma baixa: corrija a baixa." (the correction goes through the settlement, S2).
- **AC-7** Given a removed lançamento, or one of another company, or an id that doesn't exist, then 404 `not_found`; nothing of another company is read or changed.
- **AC-8** Given two corrections of the same lançamento (or transfer) at the same moment, then one is saved and the other answers 409 `conflict`; never a silent mix of both [proposal; the Architect chooses how].
- **AC-9** Given a member without `transaction:update`, then 403, and the screen doesn't offer "Editar"; the owner always can. `transaction:create` and `transaction:delete` alone do not allow it. The permission is listed with the others of "Lançamentos" and is grantable (decision 7).
- **AC-10** Each correction has an audit record with before and after of every changed field, as any finance change; a transfer's correction is one record covering both sides [the record's exact shape is the Architect's] ([finance Audit](../../../backend/crates/finance/docs/integration.md#audit)).
- **AC-34** (Q-1) Given a manual lançamento, or a transfer, whose saved account (either side, for a transfer) was removed, when it is corrected only in date, description, category, or plantio, then the correction is saved and the removed account's balance doesn't change; when the amount or an account changes, then 422 `invalid` on `account_id` with "A conta {nome} foi removida. Para mudar o valor ou a conta, restaure a conta antes." ({nome}: the removed account's name) and nothing changes. The date still respects the account's opening date (AC-4).
- **AC-11** The assistant may correct a lançamento or a transfer through the same usecase, only with its preview (before → after of each changed field, and the accounts affected) and confirmation ([mcp-assistant](mcp-assistant.md) AC-30, P-6).

### S2 — Settlement

Example: receivable "Venda soja TX", partner TX, installment 1 of R$ 50.000,00 due 30/09/2026; a settlement of R$ 48.000,00 on 25/09/2026 (the NF-e date) on account "Banco do Brasil PF"; the PIX actually came on 03/10/2026 into "Sicredi PJ".

- **AC-12** Given the example, when a member with `settlement:update` corrects the settlement to R$ 50.000,00 on 03/10/2026 on "Sicredi PJ", then the same settlement (same id) holds those values, and in the same commit its lançamento moves with it: In of R$ 50.000,00 on 03/10/2026 on "Sicredi PJ"; "Banco do Brasil PF" no longer has it; the installment is "Paga" (open R$ 0,00) and the title's status, `open_amount`, overdue mark, and totals follow ([Titles, installments, and settlements](../../../backend/crates/finance/docs/titles-and-settlements.md)). Covers real cases 1, 2, and 3.
- **AC-13** The lançamento's amount is `amount + interest − discount` after the correction, which must stay greater than 0 (422 `invalid`, existing rule); interest and discount can be corrected (greater than or equal to 0).
- **AC-14** The amount can't pass what the installment owes without this settlement: given the example corrected to R$ 52.000,00, then 422 `settlement_exceeds_installment` ("O valor passa do que falta pagar desta parcela."), and nothing changes. Lowering the amount reopens the installment ("Parcial" or "Em aberto"), with its overdue mark when its due date has passed.
- **AC-15** The installment and the title of a settlement don't change by a correction [proposal: moving a payment to another installment or title is a reversal and a new settlement; decision 3 lists the fields and these aren't among them].
- **AC-16** The date can't be before the (new) account's opening date (422 `invalid` on `settled_on`); a new account is one of the company, not removed (a removed saved account: AC-35).
- **AC-35** (Q-1) Given a settlement whose saved account was removed, when it is corrected only in its date, or in interest and discount keeping the net (`amount + interest − discount`) the same, then the correction is saved and the account's balance doesn't change; when the amount, the account, or the net changes, then 422 `invalid` on `account_id` with "A conta {nome} foi removida. Para mudar o valor ou a conta, restaure a conta antes." and nothing changes.
- **AC-17** Given a settlement of a generated title (sale, purchase, freight, payroll, NF-e duplicatas...), then it is corrected exactly as a manual title's; the title's total and installments still change only through the operation (decision 4; `title_total_fixed`, `title_has_settlements` unchanged).
- **AC-18** Given a barter offset ("Compensado na troca"), when someone tries to correct it, then 422 `settlement_is_offset`: "Esta baixa é uma compensação da troca e não pode ser editada. Estorne a compensação para refazê-la." (decision 3).
- **AC-19** The correction takes the title's `version` like `POST /settlements`; a stale one answers 409 `conflict`, nothing changes.
- **AC-20** A settlement's receipts stay linked after the correction; the "Divergência de valor" indicator is recomputed with the new effective amount ([document-attachments](document-attachments.md)). The category report, the expense report ("Pago"), and the account's statement follow the new date, account, and amounts.
- **AC-21** Given a reversed settlement, or one of another company, or an id that doesn't exist, then 404 `not_found`.
- **AC-22** Given a member without `settlement:update`, then 403 and no "Editar" on the settlement; the owner always can; `settlement:create` / `settlement:delete` alone do not allow it; grantable (decision 7).
- **AC-23** The audit record has before and after of every changed field, with the title's partner as its subject (none for a payee-less title), as the settlement's other records.
- **AC-24** The assistant may correct a settlement through the same usecase, only with its preview (partner, title, installment, before → after of date, account, amount, interest, discount, and the installment's open amount after) and confirmation; a batch counts each item as a write ([mcp-assistant](mcp-assistant.md) AC-35, AC-42).

### S3 — Account opening

Decision Q-A (a).

- **AC-25** Given account "Sicredi PJ" with opening balance R$ 812.000,00 and 168 lançamentos, when the owner corrects it to R$ 437,00, then the account's balance and every `balance_after` fall by R$ 811.563,00, and no lançamento or settlement changes (real case 4).
- **AC-26** The opening date can be corrected to a date not after the account's first lançamento; a later date answers 422 `account_has_transactions` with "A data de abertura não pode ficar depois do primeiro lançamento ({data})." The kind (banco/caixa) still can't change after the first lançamento.
- **AC-27** Only the owner corrects the opening balance or date once the account has lançamentos (403 otherwise); before the first lançamento, `account:update` as today. The audit record has before and after.

### S4 — Many settlements at once, through the assistant

Decisions Q-B (a) and the date warning. Example: 30 receivable settlements of TX registered on "Banco do Brasil PF" with each note's date; the member gives the assistant the bank statement of "Sicredi PJ" with the PIX dates.

- **AC-28** Given the example, when the member asks the assistant to correct them, then the assistant prepares one preview listing, per settlement: the partner, the title, the installment, before → after of each changed field (date, account, amount, interest, discount), and the installment's open amount after; plus the number of settlements and, per account, how its balance changes. Nothing changes until the member confirms; each settlement has its own date and account, never one value forced on all ([mcp-assistant](mcp-assistant.md) P-6, AC-35).
- **AC-29** A batch has at most 100 settlements, and each counts as a write in the assistant's limits; more than 100 are split into several previews ([mcp-assistant](mcp-assistant.md) AC-42).
- **AC-30** Each item goes through S2's correction with all its rules (AC-13 to AC-21): an item refused (e.g. `settlement_exceeds_installment`, `settlement_is_offset`, a stale title `version`, a date before the account's opening) is reported with its message and changes nothing; the others are saved, and the answer says which were corrected and which weren't [proposal: per-item result, as the assistant's other batches].
- **AC-31** The batch needs `settlement:update` for each item (AC-22); the audit has one record per settlement, marked "via assistente", as AC-23 and [mcp-assistant](mcp-assistant.md) AC-40.
- **AC-32** Given the assistant registering or correcting a settlement, one or in a batch, then its tool tells the member, and its preview shows, that the date is the payment's (the day the money came in or left the account: PIX, transferência, boleto), not the note's issue date nor the installment's due date; the preview labels it "Data do pagamento". This changes the existing settlement tool too, not only the correction [decision of 2026-11-09; the exact wording is the Product Designer's, in pt-BR].
- **AC-36** (Q-2, with AC-32) Given the assistant registering or correcting a settlement, one or in a batch, whose `settled_on` equals its installment's due date, then that item's preview adds a line that doesn't block the confirmation, e.g. "A data do pagamento é igual ao vencimento da parcela ({data}). Confirme que o dinheiro entrou ou saiu nesse dia." [wording: proposal, final text by the Product Designer]; a different date shows no line. Only the assistant: the settlement screen and the API rules don't change.
- **AC-33** No batch-correction screen in this slice; the screen corrects one settlement at a time (S2).

## Open questions for the user

None. Q-A and Q-B were answered on 2026-11-09 (see Decisions).

## Finding: the NF-e date on settlements (case 1)

[fact, from the repository] No import in the system creates settlements. The invoice import ([invoice-import](invoice-import.md)) keeps the note only (AC-24) and "Criar conta a pagar/receber a partir das duplicatas" (AC-25) creates the title with installments, never a settlement. The settlement screen proposes Brasília's today as the date; the assistant (MCP) sends the date its caller gives and shows it in the preview ("Dá baixa de R$ … na parcela … (em {data})") before the member confirms. So a settlement dated with the NF-e date came from whoever entered it (most likely a batch through the assistant or the integration key fed with the notes' data), not from a rule or a defect of `finance`. [assumption] Which path it was can be confirmed in the audit (records "via assistente" or by an integration key) — a read of production data that needs the user's authorization. No bug to open in `finance`. The user accepted the improvement: the assistant's settlement tool warns that the date is the payment's (AC-32).

## Out of scope

- Correcting the installments of a title that has settlements (decision 1, later).
- Switching a lançamento between Entrada and Saída; moving a settlement to another installment or title (reverse and settle again).
- Editing a barter offset.
- A finance period close / date lock (decision 5, future idea).
- A visible "corrigido" mark or a required reason (decision 6).

## Next owners

- S1, S2: Software Architect (update usecases, concurrency for a lançamento without `version`, error codes, permission names, audit shape), Product Designer (the "Editar" on the statement, the transfer, and the settlement; pt-BR texts above), then backend and frontend; QA with the AC.
- S3: Software Architect (who may change the opening once the account has lançamentos), Product Designer (the account form), backend and frontend.
- S4: Software Architect and the assistant's developer (batch correction tool, the "Data do pagamento" wording in the register and correct tools), Product Designer for the pt-BR wording.
