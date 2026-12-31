# The closed month holds every payment to an employee (backlog #174, number proposed)

**Status:** slice 1 (server) built (2026-12-31), going live with the screens of slices 2 and 3, which are written · **Track:** Full (money) · **Modules:** `finance` (owner), frontend (`finance`) · **Company kinds:** both · **Input:** user, 2026-12-29 (FEC-12, FEC-11, FOL-56, FOL-30, FOL-P13) and 2026-12-30 (question 3; "Se você pagar só uma parte do salário à mão, o resto deve continuar em aberto?") · **Rules:** [Month lock](../../../backend/crates/finance/docs/period-close.md), [Employee payments](../../../backend/crates/finance/docs/employee-payments.md)

All names and figures here are invented.

## Problem

November is closed and Bruno's salary can't change. But on 10/12 anyone can still register a Prêmio of R$ 500,00 of 11/2026, or cancel the vacation that was counted there, and the month the owner checked is no longer the same. Apart from that, when the clerk types R$ 1.000,00 of a salary of R$ 3.000,00, the other R$ 2.000,00 leave Contas a pagar.

## The conflict he noticed, and how it is settled

| He answered | To what |
|---|---|
| FEC-12 (and FEC-11): "Concordo, mas acho que isso pode estar entrando em conflito com decisões acima" | a sentence that described the system of that day: "O mês fechado não trava notas fiscais, folha nem estoque" |
| "nenhum desses itens pode alterar o mês anterior"; "tudo relacionado ao financeiro daquele mês precisa ficar travado"; FOL-56, "Precisa haver" | the rule, in his own words |
| question 3, accepted: "recuso lançar e cancelar, mas deixo pagar" | exactly these payments, a day later |

**Settled:** the lock wins. He agreed with the description and saw the conflict himself; the answer to question 3 is later and names these payments. FOL-P13 (only warn when a salary by hand is smaller) is also replaced by the later answer: ask, and keep the rest open.

**Readings taken.** (1) Every type: question 3 doesn't name "13º salário" nor "Outros", which are the same hole. (2) A payment is of the month of its "Mês de referência"; its unpaid bill also holds the month it is due in, as every other bill does. (3) What enters late follows his rule for the nota, "ela precisa ser lançada no mês atual com uma observação"; or the owner reopens the month. (4) Part of a salary is a baixa on that salary's bill, which already leaves the rest open: no new kind of record.

### Defaults of this spec (not user decisions; a "no" changes the text here)

- "Salário" isn't moved to the current month: there it would take the place of that month's automatic salary. A salary of a closed month waits for the reopening, as today.
- The remark is written in "Observações", where the person can change it.

## User stories

- **US-1** As the owner, I want a closed month to keep the pay it had, so that what I checked with the bank stays true.
- **US-2** As the finance clerk, I want what arrived late to go to the current month with the remark ready, so that I don't have to ask for a reopening.
- **US-3** As the finance clerk, I want to pay part of a salary and still see what is left, so that nobody is paid less by mistake.

## Acceptance criteria

November 2026 is closed and it is 10/12/2026.

### Registering and canceling

- **AC-1** Given a payment of any type with "Mês de referência" 11/2026, when it is registered, then 422 `period_closed`, "O mês 11/2026 está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês.", and nothing is saved. So it is for Salário today.
- **AC-2** Given that refusal on a Prêmio of R$ 500,00, then the form keeps what was typed and offers "Lançar em 12/2026": the month changes, and "Referente a 11/2026, lançado depois do fechamento." goes to "Observações", after what was there. Nothing is saved before "Registrar pagamento". The bill is "Prêmio 12/2026" and the cost is December's.
- **AC-3** Given a Salário, then there is no such button: "Salário não passa para outro mês, porque trocaria o salário automático dele." Nor for a 13º salário, whatever the month: "13º salário não passa para outro mês: a folha usa o mês para saber se é a 1ª ou a 2ª parcela." (assumed by the coordinator, 2026-12-31, question 116 of the owner's list)
- **AC-4** Given a vale of R$ 200,00 moved to 12/2026, then it comes off December's salary: R$ 3.000,00 becomes R$ 2.800,00, as any vale of December.
- **AC-5** Given the month 12/2026 and "Vencimento" 28/11/2026, "A pagar", then the same refusal, shown on "Vencimento". With "Já foi pago" on 28/11, the account's own close answers, as today.
- **AC-6** Given vacation of 11/2026 still unpaid, when it is canceled, then `period_closed`. Paid or not, the month is told first, and only then "estorne a baixa antes".
- **AC-7** Given that vacation, R$ 3.600,00, when it is paid on 10/12 from an account open in December, then it is accepted, and so is the estorno of that baixa: it is December's money, and November keeps its R$ 3.600,00.
- **AC-8** Given the owner reopens November, with a reason, then AC-1 and AC-6 are accepted until it closes again.
- **AC-9** Given the first request was saved and the month closed before the answer arrived, when it is sent again with the same key, then it answers the payment saved, not a refusal.
- **AC-10** "O que este mês trava" gains "Pagamentos a funcionários": "Travado: lançar e cancelar os deste mês; pagar continua livre". The dialogs that list what the month locks name them too.

### Part of a salary

Bruno's automatic salary of 12/2026 has R$ 3.000,00 open.

- **AC-11** Given a Salário of R$ 1.000,00, "Já foi pago", when the clerk saves, then the form asks "O salário de 12/2026 tem R$ 3.000,00 em aberto. Este pagamento é uma parte dele?". "É uma parte" makes a baixa of R$ 1.000,00 on the bill "Salário 12/2026", from the account and on the day typed, and no other payment: "Baixa feita. Faltam R$ 2.000,00 do salário de 12/2026." "É o salário inteiro" does what is done today and says it there: "O salário lançado automaticamente, de R$ 3.000,00, será cancelado e R$ 2.000,00 deixam de aparecer em Contas a pagar."
- **AC-12** Given R$ 2.000,00 left and a new Salário of R$ 2.000,00, then the same question; the second choice is "É outro pagamento". Today it is saved with a warning, and the month shows R$ 5.000,00.
- **AC-13** Given "A pagar", then "É uma parte" isn't there, because no money left: "Dê baixa só do valor pago na conta do salário. O resto continua em aberto.", with "Abrir a conta do salário". The same when that bill is split into installments.
- **AC-14** The question also says what already happens: "Depois de pago em parte, o salário não muda mais: vale e aumento são acertados à mão." A remark typed isn't kept by a baixa, and the question says so when there is one.
- **AC-15** Given the salary is of 11/2026, then "É uma parte" works, because paying is free, and "É o salário inteiro" is refused as AC-1.
- **AC-16** Given who may not see the pay or give a baixa (`employee_payment:read`, `settlement:create`), then the form shows no amount: "Se for só uma parte do salário, peça a quem dá baixa em Contas a pagar."

### Who, where and what is recorded

- **AC-17** Permissions don't change: `employee_payment:create` and `employee_payment:delete`; only the owner reopens. A key gets the same refusals. The assistant reads and writes none of it, as today. Another company's closed month never counts.
- **AC-18** A refusal records nothing. The baixa has its own audit, and the export doesn't change: the remark is in "Observações".

## Data that exists and older versions

No migration and no new stored value. What was registered in a closed month stays and counts. An older version only accepts again what this one refuses, so nothing has to come first.

## Notes for the Architect

- `register.rs`: the month (`PeriodTouch::month`) for every kind, plus `due_months` of the new bill. `cancel.rs`: the same two, asked first with `refuse_closed`. `an_advance_is_not_deducted_from_the_salary_of_a_closed_month` changes: that vale is now refused.
- The part is a screen only: the form already reads the month's automatic salary (`title_id`, `open_amount`) and `POST /settlements` exists. "É o salário inteiro" sends `confirm_smaller_salary`.
- `ponto-conferir-1.md` proposed to take the manual salary off the automatic one. It isn't followed: it changes how every salary is counted again and needs a release that only reads it. It would give one thing more, a later vale or raise still changing the rest.
- Docs in the same change: `period-close.md` (the salary's row; "Free"; the paragraph "Open with the user" about these payments goes away), `employee-payments.md` (FOL-P13), the form's screen. In [payment-lines](payment-lines.md), AC-13 waits for slice 1.

## Slices (each at most a day)

| # | What goes live | Module | Depends on |
|---|---|---|---|
| 1 | The refusals (AC-1, AC-5 to AC-9, AC-17) | `finance` | nothing |
| 2 | "Lançar em 12/2026" and the lock's texts (AC-2 to AC-5, AC-10) | frontend | goes live with 1 |
| 3 | The question about a part (AC-11 to AC-16) | frontend | nothing |

**Out of scope:** a vale bigger than the salary passing to the next month (its own item); splitting a salary's bill in parcelas; warning, before closing, about payments not made.
