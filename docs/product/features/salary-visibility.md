# A permission to see each person's pay ("Ver o salário de cada pessoa") (backlog #158, number proposed)

**Status:** slice 1 built (2026-12-31: the two codes, who has them and who can give them; the narrow code opens nothing until slices 2 to 4 hide the pay) and slices 2 and 3 built (the bills, the categories, Baixas, Lançamentos, the payments between companies and the bank matching, seen by nobody until then); the screens of slices 2 and 3 built (the line without a link or an action, and the payroll categories only in the payment to an employee); slice 4 built (Auditoria), with the narrow code still opening nothing until the switch's release takes the rule out; Q1 and Q2 open, neither blocks them; slice 5 exists only if Q2 is (b) · **Track:** Full (permissions, personal data) · **Modules:** `finance` (owns the data), `shared_kernel`, `party`, `auth`, `audit`, `app`, frontend · **Company kinds:** farm and grain merchant · **Input:** user, 2026-12-29 (FOL-P2, "pode sim"; FOL-C2, "Precisa haver essa permissão") and 2026-12-30 (question 7) · **Replaces:** "Nothing is hidden from them" in [employee payments](../../../backend/crates/finance/docs/employee-payments.md), AC-8 of [employee-pay](employee-pay.md), and the residual accepted in [ADR 0017](../../adr/0017-payroll-and-employer-charges.md), Decision 12 · **Rules:** [Authorization](../../../backend/docs/authorization.md), [audit, Protected values](../../../backend/crates/audit/CLAUDE.md)

All names and figures here are invented.

## Problem

Whoever opens "Contas a pagar" to pay the power bill also reads "Maria Souza · Salário 09/2026 · R$ 3.000,00". The owner can only take the whole of Contas a pagar away.

**Pay**, here, is what the system already treats as payroll (`finance.payroll_titles`): every payment to an employee (salary, advance, vacation, 13th, day's pay) and every bill in a category marked as payroll, which takes in the FGTS, INSS and IRRF guides (Q2).

## Decisions

### By the user

| Topic | Decision | Source |
|---|---|---|
| A permission of its own | yes | FOL-C2; question 7 |
| The first day | on for whoever sees the pay today; the owner takes it from whom he wants | question 7 |
| The assistant | never sees employees, time clock or payroll | 2026-12-10, confirmed 2026-12-29 |
| A total that gives one person away | accepted | 2026-11-07 ([partner-expense-report](partner-expense-report.md)) |

### How it is already on, without touching anybody's data

Saved permissions don't change. "Ver" in "Contas a pagar e a receber" (`title:read`; "Contas a pagar" below) keeps its code and what it shows. Two codes enter the list of implied permissions, which the system works out at each request:

| Code | Saved? | What it opens |
|---|---|---|
| `title:read` | as today | the bills, with the pay |
| `title_without_salary:read`, new | in place of `title:read`, only when the pay is taken away | the bills, without the pay |
| `salary:read`, new | not by the screens; it comes with `title:read`, `employee_payment:read` or `payroll:read` | the pay |

`title:read` also brings `title_without_salary:read`, and `title_without_salary:read` brings `title:read`. The list is applied once and never in a chain, so the narrow code opens Contas a pagar but doesn't bring `salary:read`, and no place that checks `title:read` changes.

**Until the last of slices 2 to 4, the narrow code opens nothing.** Who ends with it and without `salary:read` ends without `title:read` and without Lançamentos, Baixas, Auditoria and the changes that answer a bill, an entry or a baixa, even when they were given (`effective_codes`, one place for people, keys and the assistant). Nobody changes: `title:read` brings `salary:read`. That slice takes the rule out, with its tests.

**The rule: the pay is hidden from who has `title:read` and not `salary:read`**, person or key. The assistant is left out of it and keeps its own filter (Notes). It is how "Entradas e saídas de estoque" was split from "Movimentos" (EST-P2), when nobody lost access and nothing saved changed.

Rejected:

| Option | Why not |
|---|---|
| a migration that gives a new permission to whoever has Contas a pagar | rewrites people's permissions in production |
| a mark "hide the pay" on the person | an older version ignores it and shows everything again, bills with names included; and removing a mark would give access, with nobody checking who removes it |
| a new column on members and keys | two migrations, and an older version shows everything again |
| asking for "Folha" (`payroll:read`) | takes the pay from people on the first day, or gives them the whole payroll |

### Defaults of this spec (not user decisions; a "no" changes the text here)

- Lists leave the pay out; a bill opened by its address "doesn't exist". Where the money must add up (Lançamentos, the bank) the line stays, with date and amount, as "Pagamento de pessoal", as in the card's bill and the sócio's position.
- For someone new, the permission starts off and is turned on on purpose.
- What is already hidden without "Folha" stays hidden; this permission opens nothing new.

## Where one person's pay can be read, and what is shown without the permission

| Place | Opens with, today | Without "Ver o salário de cada pessoa" |
|---|---|---|
| Contas a pagar, also filtered by partner | `title:read` | not listed and not in the totals, with a notice |
| A bill's page, and every action on it | `title:*`, `settlement:*` | "not found" |
| Baixas | `settlement:read` | not listed |
| Lançamentos and the account's extrato | `transaction:read` | "Pagamento de pessoal", date and amount; no description, category or link |
| Payments between companies | `settlement:read` | the same line, in either company |
| Bank matching | `bank_statement:reconcile`, with `transaction:read` and `account:read` | the same line; the bank's own line as the bank wrote it |
| Pagamentos a funcionários, the employee's salary | `employee_payment:read` | turned off together (AC-4) |
| Folha and its documents | `payroll:read` | turned off together (AC-4) |
| Auditoria | `change_record:read` | who, when and what was done; every value as "Dado restrito" |
| Integration keys | their permissions | the same as a person, with the same switch |
| Cash forecast, card's bill, sócio's position, encontros, field cost, documents, a nota's bill, the warning of a repeated bill | already hidden without `payroll:read` | no change |
| The guides to link to Folha | `payroll_guide:manage` | no change: that list already leaves people's bills out |
| Category report, dashboard, cost totals | `finance_report:read` and others | no change: totals, never a person |
| The partner's pages | `partner:read` | no change: they show no bill; "filtered by partner" is Contas a pagar, above |
| Company export | owner only | no change |
| Bell, e-mail, WhatsApp, printed documents | | no change: none carries anyone's pay |
| Assistant | never | no change |

## User stories

- **US-1** As the owner, I want to choose who sees each person's pay, so that who pays the bills doesn't need to know it.
- **US-2** As the owner, I want nothing to change by itself, so that nobody stops working on the day of the release.
- **US-3** As who pays the bills without this permission, I want to be told that something is hidden, so that I don't take the total as complete.

## Acceptance criteria

Maria Souza has a salary of R$ 3.000,00 to pay, and there is a power bill of R$ 800,00. Carla pays the bills.

### The first day and the switch

- **AC-1** Given the release, then every member and key sees exactly what they saw before, and no saved permission is changed.
- **AC-2** Given a member or key with "Ver" in "Contas a pagar e a receber", then under the matrix there is "Ver o salário de cada pessoa", on, with "Salários, vales, férias, 13º, diárias e as guias de FGTS, INSS e IRRF, em Contas a pagar, Baixas, Lançamentos e Auditoria.". In Lançamentos it takes away only whose pay it is and what for: the date and the amount of each payment stay, as "Pagamento de pessoal" (see What this doesn't hide).
- **AC-3** Given the owner turns it off for Carla and saves, then from her next request she doesn't see the pay. Turning it on again gives it back. Both are in the audit.
- **AC-4** Given "Ver" is marked in Pagamentos a funcionários or in Folha, then the switch is on and locked with "Incluído em «Ver Pagamentos a funcionários»." (or Folha), as the matrix already does. The owner unmarks those first.
- **AC-5** Given someone new gets "Ver" in Contas a pagar, then the switch starts off. "Marcar tudo" turns it on, because it marks Folha too.
- **AC-6** Given Carla may edit members or keys, then she can't turn it on for anyone, herself included: 403, as for any permission she doesn't have. She can give Contas a pagar without the pay. Nor by another way: she can't leave a member or a key, herself included, with Lançamentos, Baixas or Auditoria and without Contas a pagar, where the pay shows (AC-14), unless it was already so. The 403 says why.

### What Carla sees with it off

- **AC-7** Contas a pagar shows one bill, total R$ 800,00, and "Os salários e as guias da folha não aparecem aqui: você não tem permissão para ver.".
- **AC-8** Maria's bill, by its address, and any action on it, on its baixa or on its entry (edit, pay, attach, remove) answer 404.
- **AC-9** Maria's payment is not in Baixas. In Lançamentos it is "Pagamento de pessoal", 05/10/2026, R$ 3.000,00, and the account's balance is the same as the owner's.
- **AC-10** The same line shows in the payments between companies and in the bank matching. Each company applies its own permission.
- **AC-11** The payroll categories are not offered to her in a bill, an entry or a filter, and the API refuses them as a category that doesn't exist.
- **AC-12** In Auditoria, the records of Maria's bill, baixa and entry, older ones included, have every value as "Dado restrito". Nothing stored changes.
- **AC-13** The places marked "no change" above answer as before.

### Everyone else

- **AC-14** The owner sees everything. Who has Baixas, Lançamentos or Auditoria without Contas a pagar sees what he sees today.
- **AC-15** Given the assistant, whoever uses it and with the switch on or off, then its answers are today's: Maria's payment isn't there, not even as "Pagamento de pessoal".

## What this doesn't hide

- Who has Baixas, Lançamentos or Auditoria without Contas a pagar keeps what he sees today; in the first two, "Salário 09/2026" and the amount, without the name. So does who may change a bill, an entry or a baixa: the answer is the record. To take it away, the owner takes that permission.
- With a single employee, a total of salaries is his pay (accepted, above).
- In Lançamentos, the payments between companies, the card's bill and the bank matching, each payment of pay keeps its own line, with the date and the amount, as "Pagamento de pessoal". With few employees, that shows whose it is: with João and Maria alone, who knows the team tells the two lines apart. Who must not know even the amount can't have Lançamentos nor the bank matching.
- In the bank matching the line sits beside the bank's own, whose text can show the person's name ("PIX MARIA SOUZA"), with any number of employees.
- An input purchase in a payroll category keeps its total and its category in Compras de insumos: it is a supplier's amount, not a person's pay. Its bill is hidden like any other in that category.
- A salary typed in an ordinary category is an ordinary bill, in Auditoria too.
- Auditoria hides a little more than pay: the history of a bill, a baixa, an entry or a document that was deleted for good, whatever it was, and that of an input purchase in a payroll category. Nothing says any longer what a deleted bill was. A note no longer tied to a payroll bill shows again, but for the records that name the bill.

## What an older version does with the new data

There is no migration, so any version starts normally. The switch goes live after slices 1 to 4, so going back one release finds a version that knows the code and already hides the pay. A version with slice 1 and without slices 2 to 4 opens nothing to who has the narrow code (above).

A version from before slice 1 ignores `title_without_salary:read`. Carla doesn't open Contas a pagar until the new version is back, but Lançamentos, Baixas and Auditoria, if she has them, show what they show today. Saving her permissions there answers "Permissão desconhecida." and changes nothing.

## Notes for the Architect

- One function in `shared_kernel`, used by `finance` and `audit`: hidden when the actor has `title:read` and not `salary:read`. Never the opposite check ("has the narrow code"): `Actor::has` is always true for the owner and the system. The label exists (`PAYROLL_LINE`).
- **The function answers no for the assistant.** Its filter (`drop_payroll`, `backend/mcp`) finds a payroll line by the ids in it, and a `read` connection never has `salary:read`: a line already without its link would get through, with date and amount. Both codes go into `NEVER_GRANTED`, as a test asks of every `:read` code outside its scopes.
- Who gives a permission must have it **and everything it implies** (`ensure_can_grant` in `party`, `require_held` in `auth`, slice 1): checking only the code itself would let Carla give the wide code.
- Who doesn't see the pay opens no other way to it (`Actor::require_pay_to_open`, slice 1), but a key keeps the permissions it was saved with. So slice 6 shows the owner the active keys that read the pay without Contas a pagar, who made each one, and which permission shows it.
- `GET /titles` and `GET /payables` already have the filter `payroll=false`, totals included.
- `audit` gets a port with the ids `finance::find_payroll_record_ids` already gives the assistant's filter, and hides the whole `before` and `after`, as it does with the other company's line of a movement.
- The matrix must not draw the two new codes as rows: that line goes with slice 1, the frontend published first. In slice 6, either code marks "Ver" of Contas a pagar, and the narrow one never locks it.
- Docs in the same change: `authorization.md`, `employee-payments.md`, `titles-and-settlements.md`, `audit/CLAUDE.md`, `auth/docs/assistant.md`, `employee-pay.md` (AC-8), an amendment to ADR 0017, `patterns-permissions-matrix.md`. Two texts on screen stop being true: the hint of "Relatórios financeiros" and, in an employee's payment, "Quem vê Contas a pagar vê este pagamento.".

## Slices

Each is at most a day and can go live alone. None has a migration. The switch is the last, so it never promises what a place doesn't do yet.

| # | What goes live | Module | Depends on | With the others |
|---|---|---|---|---|
| 1 | The two codes, what they imply, who can give them (AC-1, AC-6). Nobody notices. **Built**, with the narrow code opening nothing until the last of 2 to 4 | `shared_kernel`, `party`, `auth`, `finance` (its list of permissions), `app`, one line in the frontend | nothing | integration task, alone |
| 2 | Contas a pagar, the bill, the categories (AC-7 without its notice, AC-8 for the bill, AC-11, AC-15). **Built:** also hidden are the bills between companies of a salary another company paid, and the payment to an employee from who only cancels them; who has `employee_payment:create` still gets the payroll categories, only for that form; an encontro de contas, "pago por outra pessoa", a customer's credit and the sócio's mark answer as for a bill that doesn't exist | `finance` | 1 | yes, except with `finance` |
| 3 | Baixas, Lançamentos, between companies, bank matching (AC-8 for the baixa and the entry, AC-9, AC-10, AC-14, AC-15). **Built:** a filter by category or by plantio doesn't find a hidden line, or it would tell which one is pay; the balances that differ between companies leave the payroll ones out, also for who may not see the pay in the other company; the card's bill keeps the line without the bill, the baixa and the payment between companies it opened | `finance` | 1 | yes, except with `finance` |
| 4 | Auditoria (AC-12, AC-14, AC-15). **Built:** a record of pay is found by its action, by its permission, or by any id in it, old ones included; the history of a note tied to a payroll bill follows it; the record stays in the list and in the count. The rule that keeps the narrow code closed is still there | `audit`, `app`, `finance` (one query) | 1 | yes |
| 5 | Only if Q2 is (b): the guides stay in the places of slices 2 to 4 | `finance`, `app` | 2, 3, 4 and Q2 | yes, except with `finance` |
| 6 | The switch for people and keys, the notice, the texts (AC-2 to AC-5, AC-13) | frontend | the others in production | yes |

## Out of scope

- An employee seeing his own pay; choosing employee by employee whose pay someone sees.
- Any change in Folha, in Pagamentos a funcionários, or in the totals of reports and dashboard.

## Open questions

- **Q1. Who sees the salary line in the field's cost?** Today only who has Folha. (a) keep it so; (b) whoever has this new permission. **Recommended: (a):** with (b) people who don't see it today would start to. Until the answer it stays.
- **Q2. Does who pays the bills without seeing salaries still see the FGTS, INSS and IRRF guides?** They are in a payroll category, so today's rule would hide them too. (a) no: they go with the salaries, and who pays the guides needs the permission; (b) yes: a guide shows a total and no name, which the owner already lets who registers the guides see, and a hidden guide may go unpaid. Only a bill whose payee has a CNPJ would stay, as in the list of guides to link. With a single employee the guide gives his salary away. **Recommended: (b)**, slice 5. Until the answer it is (a), and the switch says so (AC-2).
