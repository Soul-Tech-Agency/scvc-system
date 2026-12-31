# "Lançar" on a line of the bank statement (backlog #177, number proposed)

**Status:** both slices in code (2026-12-31), to go out in the same release; no open question · **Track:** Full (money) · **Modules:** `finance` (owner), frontend · **Company kinds:** farm and grain merchant · **Input:** user, 2026-12-14 (Q-2b of the closing, BCO-23, accepting the recommendation; on 2026-12-29 BCO-23 was left without an answer, so that decision stands) · **Rules:** [period-close.md](../../../backend/crates/finance/docs/period-close.md) (Reconciliation, "Lançar"), [accounts-and-transactions.md](../../../backend/crates/finance/docs/accounts-and-transactions.md). Details AC-31 (slice 4) of [period-close.md](period-close.md).

All names and figures here are invented.

## Problem

Ana checks the November statement of "Banco Exemplo". The bank charged "TARIFA PACOTE", R$ 35,00, on 12/11, and nobody recorded it: the line is in "No extrato, falta no sistema", Diferença is −R$ 35,00, and the account can't be closed. Today she opens "Novo lançamento", types account, date, value and text again, comes back, and depends on the system pairing the two. With two fees of R$ 35,00 on the same day it doesn't, because it only pairs what has one candidate.

## Decisions

| Topic | Decision | Source |
|---|---|---|
| The action | A line missing in the system gets "Lançar". "Tarifa de R$ 35,00 no extrato: um botão "Lançar" cria a saída já casada." | user, 2026-12-14, Q-2b |
| What comes filled | Date, direction, value, and the line's text as description; the category is chosen by the person and required | same |
| Matching, closing, who reconciles | Unchanged | Q-1, Q-2, Q-6 and Q-15 (2026-12-14), Q-29 (fech.) and Q-32 (2026-12-15) |

**Reading taken.** "Já casada" is literal: the entry and its match are saved together, or neither is. It doesn't wait for the automatic match, which fails with two equal lines. One line makes one entry.

### Defaults of this spec (not user decisions; a "no" changes the text here)

1. **A window over the reconciliation page,** so several lines follow one another. Account, date, direction and value are the line's and are fixed in it; whoever needs another date uses "Novo lançamento".
2. **The text loses CPF and CNPJ.** The statement's text is kept from the assistant and from the history, but an entry's description is read by whoever reads entries, and by the assistant. The field starts with the line's text without those numbers, cut at the field's limit, and the person changes it before saving.
3. **The match is the person's** (badge "Manual", "por Ana em 05/12"), as one made with "Conciliar".
4. **A baixa isn't made here.** The window says what a bill's payment and a transfer are, with the links; the system doesn't guess.

## User stories

- **US-1** As the finance clerk, I want to record the bank's fee from the statement's own line, so that I don't type what the bank already told me.
- **US-2** As the owner, I want each line to become one entry at most, so that the month closes with no invented difference.

## Acceptance criteria

- **AC-1 The button.** Given 11/2026 of Banco Exemplo open, with a statement, then each line of "No extrato, falta no sistema" has "Lançar" (spoken "Lançar 12/11/2026, −R$ 35,00") for whoever has `bank_statement:reconcile` and `transaction:create`; the owner has both. It isn't drawn on a matched line, on a closed account, nor for whoever lacks one of the two.
- **AC-2 The window.** "Lançar do extrato" shows, fixed, "Banco Exemplo · 12/11/2026 · Saída de R$ 35,00"; "Categoria" (required, only despesas for a saída and receitas for an entrada); "Descrição", filled with "TARIFA PACOTE"; and, on a farm's saída, "Mais detalhes (opcional)" with Safra and Talhão, as in "Novo lançamento". The button is "Lançar saída" or "Lançar entrada". It works at 360 px.
- **AC-3 What isn't an entry of its own.** Under the fields: "É o pagamento ou o recebimento de uma conta? Registre a baixa na conta, que já cria o lançamento. É dinheiro entre contas da empresa? Use a transferência.", with links to Contas a pagar (or a receber, for an entrada) and to the transfer form.
- **AC-4 Saved together.** Given a statement balance of R$ 9.965,00 and a system balance of R$ 10.000,00, when Ana chooses "Tarifas bancárias" and saves, then there is one saída of R$ 35,00 on 12/11/2026, the line is in "Conciliados", the system balance is R$ 9.965,00, Diferença is R$ 0,00, and the page says "Lançado e conciliado. Diferença R$ 0,00.", with the focus on the next line. When anything is refused, neither the entry nor the match exists.
- **AC-5 Two equal lines.** Given two lines of −R$ 35,00 on 12/11, "Lançar" on one takes that one only; the other stays in the list with its own "Lançar".
- **AC-6 There is a similar entry.** Given a line of −R$ 500,00 with "Sugestão: 2 lançamentos", then the window starts with "O sistema já tem 2 lançamentos de R$ 500,00 perto desta data. Se um deles for este dinheiro, feche e use Conciliar.". It warns and never blocks.
- **AC-7 Only once.** Given Ana and Bruno saving the same line together, then one entry exists; the second one reads "Esta linha ou este lançamento já está conciliado." (409 `already_matched`) and the page loads again. The same when somebody typed the entry meanwhile and the system had already paired it. Given Ana sending again after a lost connection: "Este registro já tinha sido salvo. Nada foi duplicado.".
- **AC-8 Refusals of any entry hold.** A date before the account's opening, a category of the other kind or one removed meanwhile answer as in "Novo lançamento", in the window. When the statement was replaced and the line is gone: "Lançamento ou linha não encontrado neste mês."; nothing is saved.
- **AC-9 Closed month.** Given the account closed in 11/2026, then the button isn't drawn, and a request that arrives late reads "A conta Banco Exemplo está fechada em 11/2026. Para lançar ou corrigir nesse mês, o dono precisa reabrir a conta." (`period_closed`), with nothing saved. Reopened by the owner, the button is back.
- **AC-10 Undoing.** Reversing the entry ("Estornar", with a reason) unmatches it, and the line returns to the list with "Lançar". "Desfazer conciliação" sends both to their lists and they stay there: the pair isn't made again by itself, only by a person. While an entry taken off the line that way is in "No sistema, falta no extrato", "Lançar" on the line is refused, whatever the entry is (typed by hand, the payment of a bill, a transfer) and whatever its day and value: "Já existe um lançamento de R$ 35,00 em 12/11/2026 que foi separado desta linha. Concilie ou estorne esse lançamento antes de lançar de novo. Se for outro pagamento, use “Novo lançamento”." (`line_already_posted`; the date and the value are the entry's, not the line's). "Novo lançamento" is never refused for it. Replacing the statement keeps the match while the new file has the same line, as today.
- **AC-11 Who can't.** A member without one of the two permissions, an integration key and the assistant get 403; the assistant never reads the lines, as today. Another company's account or line: 404.
- **AC-12 History, export and reports.** The history has the entry's registration, with the line's id, and the match, both by the person and in the same instant; the description is marked personal, and the statement's text is written nowhere else. The export has the entry in `lancamentos.csv` and the pair in `conciliacoes.csv`, with no new column. In the reports it counts in its category and date like any entry.

## Data that exists and older versions

No migration and no new stored value: the entry is an ordinary manual one and the match an ordinary match, which every version since the closing reads. Nothing saved changes; the lines missing today just get the button. **Nothing has to go in the big release.**

## Notes for the Architect

- One call with the line's id, the category, the description and the plantio; the server reads account, date, direction and value from the stored line, never from the request, and writes the entry and the match in one commit under the account's period key. Today `register` commits through `period_lock::commit` and `create_match` opens its own transaction. Suggested: `POST /accounts/{id}/reconciliations/{yyyy-MM}/lines/{line_id}/transaction`, with `Idempotency-Key`.
- AC-10: undoing a manual match only deletes it, and a single pair of equal value and date would be paired again at once; store the exclusion the undo of an automatic match already stores.
- CPF and CNPJ in the text: 11 or 14 digits, with or without punctuation, and the CNPJ with letters when it has its punctuation. The names stay, and the person sees the text before saving.
- Docs to change: `finance/docs/period-close.md` ("Lançar": saved together, the text without CPF/CNPJ), `period-close.md` (AC-31 and slice 4 point here), `frontend/docs/design/screens/finance/reconciliation.md` (row action, window), `assistant-operations.txt` (`closed`), `openapi.json`, `schema.ts`.

## Slices (each at most a day)

| # | What goes live | Module | Depends on |
|---|---|---|---|
| 1 | The call: entry and match together, its refusals, the undo that doesn't pair again | `finance` | none |
| 2 | "Lançar" on the line and its window | frontend | 1, in the same release |

**Out of scope:** making the baixa of a bill from the line (worth its own item: it would find the open bill of the same value); several lines at once; suggesting the category from earlier lines; naming the debit card of a purchase; "Marcar como conferida" (user, 2026-12-15: not now).
