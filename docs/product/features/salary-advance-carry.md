# A vale bigger than the salary goes on to the next one; a part paid by hand leaves the rest open (backlog #183, number proposed)

**Status:** specified (2026-12-30), no open question holds it; slice B1 built (2026-12-31), with the line "A pagar" of AC-15 only in the months paid in part; slice A5 written (2026-12-31), showing nothing new until the server of A1 answers the parts of each vale; A2 and A3 written on the server, turned off (2026-12-31): the answers the screens read written too (2026-12-31), with the read of AC-1 and AC-4 (`advance-split`), which the form shows; the rest of A4 built (2026-12-31): the vale's, the salary's and the bill's pages, "Salários do mês", the cancel window, and the sentence of AC-20 on the form; slice B2 built (2026-12-31): the question of AC-18, server and form, and the one of a month not launched yet on the form (AC-19, AC-20), whose server read says whether the month will be launched and what is left to pay (`GET /employee-payments/month-salary`); the vale of a dismissed employee is open with the user and stays out · **Track:** Full (money, migration) · **Modules:** `finance` (owner), frontend (`finance`, `staff`, `payroll`) · **Company kinds:** both · **Input:** user, 2026-12-29 (FOL-30, FOL-31, FOL-P13) and 2026-12-30 (items 24 and 25 of the list, accepted as recommended) · **Rules:** [Employee payments](../../../backend/crates/finance/docs/employee-payments.md), [Month lock](../../../backend/crates/finance/docs/period-close.md), [Scheduled salary](../../../backend/crates/staff/docs/salary.md)

All names and figures here are invented.

## Problem

João earns R$ 3.000,00 a month and took a vale of R$ 3.800,00 in December. The system takes R$ 2.999,99 off December's salary and stops there. The other R$ 800,01 are never taken: January pays R$ 3.000,00 again, and only the vale's own page says that something was left. Two salaries of R$ 3.000,00 cost R$ 6.800,01.

Ana earns the same. When the clerk pays R$ 1.000,00 of her salary by hand, the other R$ 2.000,00 leave Contas a pagar.

**Decided (user, 2026-12-30):** what doesn't fit goes on to the next month; a salary paid in part keeps the rest open.

**Readings taken.** (1) "The next month" is the next automatic salary that can still change: nobody paid any part of it, and its month is open. (2) It goes on for as many months as it needs. (3) How a part is paid is already specified in [closed-month-payroll](closed-month-payroll.md), AC-11 to AC-16: a baixa on the same bill. Slice B here only adds what that leaves uncovered.

### Defaults of this spec (not user decisions; a "no" changes the text here)

- One cent stays on each salary, as today: a bill can't be zero.
- In a month, the lines typed come first and then the vales, the oldest first (by month, then by registration).
- A Salário typed by hand is read as already net of the vales registered until then: they stop there. Until now this is how a vale was settled, and going on would take it twice. The form says how much there is before saving (AC-20).
- What was registered before this is turned on doesn't go on by itself: the screens told people to settle it by hand.
- A part paid before the month's salary is launched is registered as a vale of that month.
- The server asks before a second Salário of a month already paid, as it already does for a smaller one (AC-27 of [employee-pay](employee-pay.md)), so a key and an old screen are asked too.

## Today (code of 2026-12-30; backend paths from `backend/crates/`, `EP` = `finance/src/application/usecases/employee_payment/`)

| What it does | Where |
|---|---|
| A vale comes off the automatic salary of its own month only, leaves one cent, and keeps one salary and one amount | `finance/src/enterprise/entities/employee_payment.rs:50-56, 340-365`; `EP/register.rs:378-422` |
| The launch looks only at the vales of the month it launches | `EP/scheduled_salary.rs:151-206` |
| A salary with any payment never changes; a canceled vale gives back only to the salary of its own month | `EP/salary_advances.rs:54-63`; `EP/cancel.rs:95-145` |
| A Salário by hand cancels the automatic one that nobody paid, asking first when it is smaller; when that one has a payment, it is saved and only warns | `EP/register.rs:424-510` |
| Typed before the launch, it asks nothing, and the month isn't launched while it stands | `EP/register.rs:496`; `EP/scheduled_salary.rs:166-167`; `staff/docs/salary.md:26-27, 98` |
| Only the vale's page says that something was left; the employee's page shows the gross of each month | `frontend/src/features/finance/components/salary-advances.tsx:33-35, 98-106`; `frontend/src/features/staff/components/salary-launches-section.tsx:75-98` |
| `payroll` knows no vale: Conciliação compares the accountant's net with what the salary pays | `payroll/src/application/usecases/reconciliation/mod.rs:327-343, 376` |

## User stories

- **US-1** As the finance clerk, I want what is left of a vale to come off the next salaries by itself, so that nobody has to remember it.
- **US-2** As the owner, I want to see how much vale each employee still has to give back, so that I decide on the next one knowing it.
- **US-3** As the finance clerk, I want a salary paid in part to show what is left, and to be asked before it is paid twice, so that nobody gets less or more than he should.

## Acceptance criteria

### Slice A: the vale goes on

João's automatic salary is R$ 3.000,00. On 10/12/2026 a vale of R$ 3.800,00 of 12/2026 is registered, already paid. The salary of 12/2026 is launched and nobody paid any of it; the one of 01/2027 is launched on 01/01/2027.

- **AC-1** Given that vale, when it is registered, then 12/2026 pays R$ 0,01, as today, and R$ 800,01 wait. Before saving, the form says "Este vale será descontado em mais de um mês: R$ 2.999,99 do salário de 12/2026 e R$ 800,01 do próximo salário."
- **AC-2** Given what waits, when the next automatic salary is launched, then it is launched with that already off: 01/2027 pays R$ 2.199,99. If 01/2027 was launched before the vale, it changes in the same act as 12/2026.
- **AC-3** Given each case of this table, then each salary takes and pays exactly that. Each cent of a vale comes off once, and its parts never add up to more than the vale.

| Case | 12/2026: takes / pays | 01/2027: takes / pays |
|---|---|---|
| a. the vale of R$ 3.800,00 | 2.999,99 / 0,01 | 800,01 / 2.199,99 |
| b. and a vale of R$ 500,00 of 01/2027 | 2.999,99 / 0,01 | 800,01 + 500,00 / 1.699,99 |
| c. a vale of R$ 7.000,00 instead: three months | 2.999,99 / 0,01 | 2.999,99 / 0,01, and then 02/2027: 1.000,02 / 1.999,98 |
| d. raise to R$ 3.500,00 from 12/2026 on | 3.499,99 / 0,01 | 300,01 / 3.199,99 |
| e. raise to R$ 3.500,00 from 01/2027 on | 2.999,99 / 0,01 | 800,01 / 2.699,99 |
| f. 01/2027 already paid, and only 12/2026 changed to R$ 3.500,00 | 2.999,99 / 500,01 | 800,01 / 2.199,99 (paid, unchanged) |
| g. "INSS" R$ 250,00 typed as a discount in 12/2026 | 2.749,99 / 0,01 | 1.050,01 / 1.949,99 |
| h. the vale canceled, no salary paid | 0,00 / 3.000,00 | 0,00 / 3.000,00 |
| i. the vale canceled, 12/2026 already paid | 2.999,99 / 0,01 (paid, unchanged) | 0,00 / 3.000,00 |

- **AC-4** Given 12/2026 already has a payment, a part or all of it, when a vale of R$ 500,00 of 12/2026 is registered, then 12/2026 doesn't change and the R$ 500,00 come off 01/2027: "O salário de 12/2026 já tem pagamento e não muda. Este vale será descontado do próximo salário." Today the form says "acerte R$ 500,00 à mão".
- **AC-5** Given 01/2027 isn't launched ("Parar de lançar"), then what waits comes off the next salary launched.

**When a salary is counted again**

- **AC-6** Given a raise, the amount of one month, the lines of the month or of every month, "Mudar tipo", a salary the system cancels, or a repeated request, then the parts are counted again from the earliest salary that can still change (cases d to g). What a canceled salary had taken waits again.
- **AC-7** Given case g, then the discount is saved. It is refused only when the lines alone leave less than R$ 0,01. Today the whole vale is counted: the same line is refused after the vale and accepted before it.
- **AC-8** Given the baixa of a salary is reversed, then nothing is counted again by itself, as today: "Descontar", or saving its lines, does it.

**The vale undone**

- **AC-9** Given the baixa of the vale is reversed, then no salary changes: the vale still exists. Only canceling it gives the money back, to every salary that can still change, in the same act (case h), and the other vales of that employee are counted again (AC-6).
- **AC-10** Given case i, then the canceled vale says "R$ 2.999,99 foram descontados do salário de 12/2026, que já foi pago e não muda. Acerte esse valor com o funcionário." The cancel window names, before, the months that change and the ones that don't. An unpaid salary of a closed month doesn't change either: "que está em mês fechado e não muda".

**Closed month**

- **AC-11** Given 12/2026 is closed, when 01/2027 is launched, then it takes what waits, and nothing of 12/2026 changes: its salary, its vale and its cost.
- **AC-12** Given an unpaid salary of a closed month, then it keeps what it took and takes nothing new: the rest goes to the next open month. Canceling a vale that this salary took a part of is refused, `period_closed`, naming that month, and nothing is saved. A vale of a closed month is neither registered nor canceled ([closed-month-payroll](closed-month-payroll.md), AC-1 and AC-6).

**What doesn't go on by itself**

- **AC-13** Given 01/2027 is paid with a Salário typed by hand, then what waited comes off neither it nor 02/2027, and the vale says "O salário de 01/2027 foi lançado à mão. Os R$ 800,01 que faltavam não serão descontados de outro mês: confira se já saíram dele." To take them later, a person types a discount in "Salários do mês". When that Salário took the place of an automatic one, what this one had taken stops too, and what other salaries took stays: a discount or a smaller salary that leaves no room for it is refused, saying how much fits. If the Salário by hand is canceled and the month is launched, the launch takes them. A vale registered after it goes on (AC-4).
- **AC-14** Given a vale registered before this was turned on, a vale of a month before the employee's first automatic salary, or an employee without an automatic salary, then nothing changes: today's rule and today's texts. A vale recorded before the very first automatic salary is launched goes on when that salary is of its month, so before saving the form doesn't tell anybody to settle the rest by hand (`first_salary_not_launched`), but only of who will have an automatic salary of that month, which the staff module says: of a diarista, or of who has no salary in his record, today's texts stay.

**What a person sees**

- **AC-15** Given case a, then each place shows what this table says, and amounts only to who has `employee_payment:read`.

| Where | Today | With this |
|---|---|---|
| "Salários do mês" | "Vales" with the total of the month | 12/2026: −R$ 2.999,99 and, under it, "Faltam R$ 800,01, no próximo salário". 01/2027: −R$ 800,01 and, under it, "do vale de 12/2026" |
| The vale's page | "R$ 800,01 deste vale passaram do salário do mês e não foram descontados. Decida com o funcionário como acertar." | a line for each month, "Descontado do salário de 12/2026: R$ 2.999,99", and "Falta descontar: R$ 800,01, do próximo salário" while there is something left, "dos próximos salários" when one isn't enough |
| The salary's page and its bill in Contas a pagar | "Vale" | a line for each month it came from: "Vale de 12/2026", −R$ 800,01 |
| The employee's page, "Salário lançado" | R$ 3.000,00 in each month, nothing about vales | under it, "A pagar: R$ 2.199,99, já sem o vale"; above the list, "Falta descontar R$ 800,01 de vale" |
| "Resumo": the cost of the two months | R$ 3.800,01 + R$ 3.000,00 = R$ 6.800,01 | R$ 3.800,01 + R$ 2.199,99 = R$ 6.000,00 |
| Conciliação, with an accountant's net of R$ 3.000,00 for 01/2027 | "Confere": the salary pays the same R$ 3.000,00 | "Diferença" of +R$ 800,01 with its reason, "Já descontado: R$ 800,01 do vale de 12/2026", and "Usar o líquido do contador" warns "O funcionário vai receber de volta os R$ 800,01 do vale." |
| Payslip | the system issues none (out of scope of [payroll](payroll.md)): the accountant does | the same. He has to be told the "Vales" of each month, R$ 2.999,99 and then R$ 800,01, which "Salários do mês" now gives |

### Slice B: part of the salary paid by hand

The question on the form is [closed-month-payroll](closed-month-payroll.md), AC-11 to AC-16. Ana's automatic salary of 12/2026 is R$ 3.000,00, and R$ 1.000,00 of it were paid there as "É uma parte".

- **AC-16** Given that part, then the rest is the same bill: "Salário 12/2026", "Parcial", R$ 2.000,00 "Em aberto", with the same due date. "Salários do mês" says "Pago R$ 1.000,00, falta R$ 2.000,00" (today "A pagar" stays R$ 3.000,00, with "Já tem pagamento: não muda"), and the employee's page says "Paga parcialmente" and "Falta R$ 2.000,00".
- **AC-17** Given that rest, then it is paid only by a baixa on that bill, up to what is open: R$ 2.500,00 is refused with "O valor passa do que falta pagar desta parcela.", as today. No other bill is created for the rest.
- **AC-18** Given the automatic salary of a month has any payment, when another Salário of that month is registered, by any client, then nothing is saved until it is confirmed: "O salário de 12/2026 já tem R$ 1.000,00 pagos e R$ 2.000,00 em aberto. Este pagamento seria mais um salário do mesmo mês." Without `employee_payment:read`, no amounts. Today it is saved, and the warning comes after. This also covers what the form's question leaves out: a month paid in full, and an amount above what is left.
- **AC-19** Given it is 20/12/2026 and a Salário of R$ 1.000,00 of 01/2027, not launched yet, then the form asks "O salário de 01/2027 ainda não foi lançado. Este pagamento é uma parte dele?". "É uma parte" registers an "Adiantamento (vale)" of 01/2027, and the launch leaves R$ 2.000,00 to pay. "É o salário inteiro" does what is done today: the month isn't launched. Today nobody asks, and the R$ 2.000,00 never appear. Only a month after the current one is asked about, so who types every salary by hand sees nothing new.
- **AC-20** Given R$ 500,00 of vale to take in that month, when "É o salário inteiro" is chosen, then the question says "Há R$ 500,00 de vale a descontar, que não sai de um salário lançado à mão. Digite o valor já sem ele."
- **AC-21** Given slice A is on, then the sentence of AC-14 of that spec becomes "Depois de pago em parte, o salário não muda mais: vale novo é descontado do próximo, e aumento é acertado à mão."

### Who, where and what is recorded

- **AC-22** Given two vales registered at the same time, or a vale while the month is launched, then the second waits, counts again, and nothing comes off twice. The same request sent again answers the payment it saved.
- **AC-23** Permissions don't change: `employee_payment:create` registers and discounts, `employee_payment:delete` cancels. A key gets the same rules and refusals. The assistant reads and writes none of it, as today. A vale never comes off a salary of another company; "Mudar tipo" keeps it with the person.
- **AC-24** Each salary changed has its entry in the history, with the vale that caused it, as personal data. The export gains `vales_descontados.csv`, a row for each part (vale, salary, month, amount); today's two columns keep the part of the vale's own month. Deleting a company for good deletes the parts too.

## A dismissed employee (open with the user: question 3 of the list of 2026-12-30)

Not decided, so nothing of it is built. João leaves in January and R$ 800,01 are left that no salary took: they stay as "Falta descontar", and nothing takes or forgives them. The answer enters in four places: the vale's page, the employee's page, "Desligar", and the "Rescisão", as a line of [payment-lines](payment-lines.md). It also has to say if the last automatic salary still takes what fits, as any month does: `finance` isn't told who left, so a "no" needs `staff` to say it.

## For the accountant (holds nothing)

1. How much of a month's salary may a vale take? Today it can leave R$ 0,01, and with this for more than one month.
2. And in the rescisão? (CLT, art. 477, § 5º, speaks of one month's pay: he confirms.)

## Data that exists, the database and older versions

- **Rows:** none is rewritten (AC-14).
- **Database:** no existing rule is changed or loosened, so this doesn't need the owner's approval. The parts taken by the salaries of other months go in a new, empty table (company, vale, salary, amount), with its own checks. The part of the vale's own month stays in `deducted_from` and `deducted_amount`. The version that writes also has to mark the vales registered from then on (AC-14): a new column without a rule, or a row in the new table. A check, a unique index, a trigger or a foreign key that binds `finance.employee_payments`, which has rows, would need his yes: this spec asks for none (`deducted_from` has no foreign key today either).
- **Going back:** a version that doesn't know the parts would count 01/2027 again at R$ 3.000,00 and pay João R$ 800,01 more. So one release reads them (A1) and only the next one writes them (A6). Going back from A6 stops at A1.

## Notes for the Architect

- **Trap:** `recompute` (`EP/salary_advances.rs:108-174`) and `change_scheduled_salary_amount` write, on every vale they get, the only discount it keeps. A part of another month passed there erases the part of the vale's own month.
- **Lock:** `SalaryMonthGuard` holds one month, and here one commit reads and changes several. The employee's lock of the repeating lines comes first (`finance/src/infra/database/unit_of_work.rs:3555-3613`; order in `docs/integration.md`, Concurrency), and who lost the race decides again. `EP/repeating_lines.rs:195-248` already changes several months in one commit.
- **Why a table:** a line in the salary's JSON would need no migration, but an older version that saves the lines drops the vale's id, and the vale would be taken again.
- `undeducted_advances` (`finance/src/infra/database/employee_payment_repository.rs:253-278`) counts whole vales and has to count rests. The company's deletion lists its tables one by one (`company_data_repository.rs:165`), and the assistant's server lists what it hides (`backend/mcp/src/privacy.rs`).
- **AC-18:** the yes can be the field that the form of #174 already sends (`confirm_smaller_salary`). The refusal needs a code of its own: today's window is titled "Cancelar o salário automático?", and here nothing is canceled.
- **What the screens need:** for a vale, its parts (month, amount, if that salary was paid) and what is left; for a salary, the vales it took with their months; for an employee, the sum left.
- **Conciliação (today's defect, worth fixing in A5):** with a vale bigger than the salary, "Usar o líquido do contador" doesn't reach the net, because the vale takes part of the line it adds. 12/2026 pays R$ 0,01, the net is R$ 1.000,00, the line adds R$ 999,99, the vale takes R$ 800,01 of it, and the salary pays R$ 199,99 with "Conta ajustada ao líquido do contador." The adjustment has to come after the vales and change nothing of what they take.
- Docs in the same change: `employee-payments.md` (the excess "never goes to another month"; the lines counted "with the whole of the advances"; the second manual Salário), `period-close.md` (the row of the automatic salary), `docs/integration.md`, `employee-pay.md` (AC-14, AC-18 to AC-20, AC-23), and the screens `month-salaries.md` and `employee-payment.md`.

## Slices (each at most a day)

| # | What goes live | Module | Depends on |
|---|---|---|---|
| B1 | What the rest looks like (AC-16, AC-17) | frontend `finance`, `staff` | slice 3 of [closed-month-payroll](closed-month-payroll.md) |
| B2 | The server's question and the part before the launch (AC-18 to AC-20) | `finance`, frontend | the same, and the big release in use (AC-19 needs today's discount) |
| A1 | Parts of other months are read and counted everywhere; nobody writes them (migration) | `finance` | the big release in use, which brings today's discount |
| A2 | Registering, launching and canceling write the parts (AC-1 to AC-5, AC-9 to AC-14, AC-22 to AC-24), turned off | `finance` | A1 |
| A3 | Every other way a salary is counted again (AC-6 to AC-8), turned off | `finance` | A2 |
| A4 | The screens of `finance`, drawn first (AC-1, AC-4, AC-10, AC-13, AC-15) | frontend | A1 |
| A5 | The employee's page and Conciliação, drawn first (AC-15) | frontend `staff`, `payroll` | A1 |
| A6 | Turned on, with the sentence of AC-21 | `finance`, frontend | A2 to A5, and A1 in use one release before |

A and B don't depend on each other. B is the shorter one, so it goes first.

**Out of scope:** what to do with the vale of a dismissed employee; a limit for each month (accountant); taking a vale in fixed parts, such as R$ 500,00 a month; a salary of R$ 0,00; the raise of a salary already paid in part, still settled by hand; showing the pay on the employee's phone.
