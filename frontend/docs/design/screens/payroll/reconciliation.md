# Conciliação com o salário lançado (#74)

**Route:** `/folha/conciliacao` (`?competencia=yyyy-mm`) · **Layout:** App · **Users:** the owner, the manager with Folha · **Permission to open:** owner or `payroll:read`; "Ajustar conta ao líquido" needs `payroll:update` · **Company kinds:** farm and grain merchant · Desktop first, works at 360 px

Feature: `payroll.md` AC-32, AC-34 and "Overlap with #74". Salary of #74: `staff/employee-salary.md`, `finance/employee-payments.md`. Frame: `overview.md`. Patterns: 6.4, 6.5, 6.9, 6.16, 7.1, 8, 9.

## As built (FOL F12, user 2026-12-29)

One table for the month's monthly run: Funcionário, Líquido do contador, Lançado, Pago, Diferença, Situação. "Usar o líquido do contador", after a confirmation with both amounts, shows only on one salary with a difference and no payment, to who has `employee_payment:read` and `employee_payment:create`. It writes the difference as the line "Ajuste ao líquido do contador" of that month's salary (`PUT /employee-payments/{id}/salary-lines`), so the gross, the typed lines and the advances stay and finance applies its own rules and audit; doing it again replaces that line. A salary registered by hand is refused, and the window says "Este salário foi registrado à mão: cancele o pagamento e registre de novo com o valor certo."; who can't cancel and register again (`employee_payment:delete`, `partner:read`, `category:read`) reads "… peça a quem pode cancelar o pagamento e registrar de novo com o valor certo." Reached from the menu Folha and from "Ver conciliação" of a monthly run.

**A vale of another month (salary-advance-carry AC-15).** Under a positive difference of a salary that took one (`advances_from_other_months`): "Já descontado: R$ 800,01 do vale de 12/2026" (several months: "do vale de 11/2026 e de 12/2026"). The situation stays "Diferença". The window of "Usar o líquido do contador" adds, as a `warning`, "O funcionário vai receber de volta os R$ 800,01 do vale."; when the difference is smaller than what was taken, "… de volta R$ 500,00 do vale." Any other difference shows no reason. It comes from `GET /employee-payments` of the month (`kind=salary`, by `payments[].id`), asked only with `employee_payment:read` and when some difference is positive. The confirmation reads that one salary again, and this reading decides, never the list. When it took a vale that the window didn't say, nothing is saved, the window now says how much goes back, with "Nada foi salvo ainda. Confira quanto do vale volta para o funcionário e confirme de novo.", and the next confirmation saves; an amount that changed still says "O salário mudou enquanto você conferia. Confira os valores de novo." **When the list fails**, `ErrorAlert` "Não foi possível conferir os vales." with "Tentar de novo" above the table, and in the window of a positive difference, which adds "Pode confirmar assim mesmo: o vale deste salário é conferido antes de salvar." The confirm button stays enabled however many times the list fails.

Not built: the filters, the totals, adjusting several rows at once, and the people with a salary who are not in the run. The rest of this file is the original design.

## Purpose

#74 launches each month's **Salário** of a fixed-salary employee as a conta a pagar (the forecast). The payroll run records what the accountant calculated. They count the same pay from two angles, and this screen **reconciles, never replaces** (AC-32): for each employee and month it shows the accountant's **líquido** next to the **salary payable** and the difference. The líquido is a **reference** (AC-34); nothing is paid from the run. The only thing the screen can change is one payable's amount, through "Ajustar conta ao líquido", after a preview and a confirmation; nothing is ever adjusted automatically; a payable already settled is not changed and its difference stays flagged; the change is audited.

Reconciliation covers the competência's **monthly** run. For other run types the page says "A conciliação com a conta do salário vale só para a folha mensal." (assumption Q-PF7 for the PO: férias, 13º and rescisão are paid by their own payables, not by the scheduled salary).

## Layout

```
Conciliação                              Competência  < 10/2026 >
Folha mensal de 10/2026 (versão 2) × salário lançado em Contas a pagar.
[ Situação: Com diferença v ] [ (lupa) Buscar funcionário ]            [ Ajustar contas selecionadas (2) ]

[ ] Funcionário    Líquido do contador   Conta do salário   Diferença    Situação                  Ação
[ ] Ana Souza      R$ 2.760,00           R$ 2.500,00        +R$ 260,00   [Diferença] Em aberto     [ Ajustar conta ao líquido ]
[ ] José Lima      R$ 2.200,00           R$ 2.200,00        R$ 0,00      [Confere]
[ ] Maria Souza    R$ 3.100,00           R$ 2.900,00        +R$ 200,00   [Conta paga] Paga 07/11   Ver a conta
[ ] Pedro Alves    R$ 1.980,00           —                  —            Sem conta do salário      
Total              R$ 12.040,00          R$ 11.580,00       +R$ 460,00
```

Header summary (`FiguresRow`): "Líquido do contador R$ …" · "Contas do salário R$ …" · "Diferença R$ …" · "{n} com diferença". Phone: each employee is a block (name; líquido and conta side by side; difference; badge; the action as a 44 px outline button full width); selection is by a checkbox at the block's start.

## Components

`PageHeader`, `CompetenceSelect`, `FilterBar` (search + 1 filter, no "Mais filtros"), `FiguresRow`, `Table` with row checkboxes, `Badge` (`ReconcileBadge`, finance status), `PayrollMoney`, `Dialog` (preview), `Button`, `Alert`, `Empty`.

## Rows and situations

One row per employee that is in the monthly run **or** has a salary payable for that month. The líquido is that of the latest version of the run; the conta is the #74 payable of the **month worked** (reference month; the employee-salary rule: due 07/11 pays 10/2026).

| Situation | Badge | Row text | Action |
|---|---|---|---|
| Net equals the payable | **Confere** | difference "R$ 0,00" | none |
| Differs, payable open (Em aberto, Vencida, Parcial) | **Diferença** + the payable's finance badge | the signed difference | "Ajustar conta ao líquido" (`payroll:update`) |
| Differs, payable **settled** (Paga) | **Conta paga** (`Lock`), "paga em {data}" | the difference stays flagged: line "A conta já foi paga; ela não pode ser ajustada por aqui." | none; "Ver a conta" (`title:read`) |
| In the run, no salary payable (a PJ with no scheduled salary, a month before #74 started, a canceled month) | `outline` "Sem conta do salário" | líquido only | none; with `employee_payment:create`, a link "Registrar pagamento" (to `employee-payment-form.md` with the employee and month) |
| Payable exists, employee not in the run | `warning` "Fora da folha" | conta only | none |
| Payable canceled (employee terminated) | `secondary` "Conta cancelada" | muted | none |

Differences are signed against the payable ("+R$ 260,00" = the líquido is larger than the conta). The default filter is "Com diferença" (the work to do); "Todos" shows every row.

| Filter | Options | URL | API |
|---|---|---|---|
| Situação | Com diferença (default), Todos, Confere, Conta paga, Sem conta, Fora da folha | `situacao` | `status` |
| Buscar | employee name | `busca` | `search` |

The competência is in the header (`CompetenceSelect`, `competencia` in the URL), not in the filter bar.

## "Ajustar conta ao líquido" (AC-32)

From the row, or for the selected rows ("Ajustar contas selecionadas (n)", only rows with the action). Both open the same `Dialog` with the **preview** first; the member confirms; nothing happens before.

```
Ajustar a conta de Ana Souza ao líquido?
Conta                        Valor atual     Novo valor      Diferença
Salário 10/2026 · Em aberto  R$ 2.500,00     R$ 2.760,00     +R$ 260,00
Só o valor da conta muda. Nada é pago por aqui, e o vencimento continua o mesmo.
                                         [ Voltar ]  [ Ajustar conta ]
```

- For several rows, the same table with one line per employee ("Ana Souza", "Pedro Alves", …) and a total line; the title is "Ajustar {n} contas ao líquido?" and the button "Ajustar {n} contas".
- The preview is **fetched** when the dialog opens (`POST ... /preview`, no write) so the "Valor atual" is the payable's current amount; a row whose payable was settled or changed since the list loaded shows "Não pode ser ajustada: {motivo}" and is excluded from the confirm, which is then for the others.
- Buttons: "Voltar" (dismiss) and "Ajustar conta" (primary). The pending state is "Ajustando…", both disabled.
- Success: toast "Conta ajustada ao líquido." (for several: "{n} contas ajustadas ao líquido."), the dialog closes, the list reloads, the row becomes **Confere**, and focus goes to the row (or the next row to adjust). The change is audited (AC-32, AC-24): the dialog's footer line "A mudança fica registrada no histórico." is shown.
- Errors, inside the dialog (it stays open, 6.5): 409 `title_settled` "A conta já foi paga e não pode ser ajustada." (the row turns **Conta paga** after the list reloads), 409 `conflict` "A conta mudou enquanto você conferia." with "Atualizar" (reloads the preview), 422 `no_run`; any other code is a toast.
- If the payable has a **partial settlement** (Parcial), the new amount cannot be below what was already paid: the preview marks it "Não pode ser ajustada: a conta já tem baixa maior que o novo valor." (API rule, `title_below_settled`).

## Banner

When the competência has differences, an `Alert` (`warning`, `role="status"`, 6.16) above the table: "{n} funcionários com diferença entre o líquido do contador e a conta do salário." with the button "Ver só as diferenças" (hidden when the filter is already that). It never offers to fix anything by itself.

## Actions and calls

| Action | Call |
|---|---|
| Open, change competência, filter | `GET /payroll/reconciliation?competence=yyyy-mm&status=&search=` → `{ run_id, version_number, rows: [{ employee_id, employee_name, net, payable: { title_id, amount, status, settled_on }|null, difference, status }], totals }` (all derived; nothing stored) |
| Preview | `POST /payroll/reconciliation/adjustments/preview` with `{ competence, employee_ids }` → rows with `current_amount`, `new_amount`, `difference`, `blocked_reason` |
| Confirm | `POST /payroll/reconciliation/adjustments` (`payroll_adjust_payables`) with the same body plus the `new_amount` of each row the member saw (so the API refuses if the payable moved: 409) |

## States and texts

| State | What the user sees |
|---|---|
| Loading | header, figures skeleton, 6 rows |
| Empty, no monthly run | `Empty` icon `Scale`, "Nenhuma folha mensal em {mm/aaaa}", "Registre a folha do mês para comparar o líquido com as contas do salário." + "Registrar folha" |
| Empty, filtered "Com diferença" | `Empty` icon `CheckCircle2`, "Tudo confere", "O líquido do contador é igual à conta do salário de todos os funcionários." + "Ver todos" |
| Error | `Alert` destructive + "Tentar de novo" |
| No permission | `ForbiddenState` |
| Read-only | no checkboxes, no "Ajustar" |
| Salary payables hidden | none: with `payroll:read` the API returns the conta's amount even without `employee_payment:read` (Folha is the stronger permission; Q-PF12 asks the Architect to confirm) |

## Accessibility

Table `caption` "Conciliação do líquido com o salário de {mm/aaaa}"; the row checkbox is named "Selecionar {nome}"; the "Ajustar conta ao líquido" button is named "Ajustar conta de {nome} ao líquido"; a settled difference says "Conta paga, não pode ser ajustada" in text; the dialog's preview table has a `caption`; the status announcement after the preview loads says "{n} contas para ajustar" (counts only, no values).

## Acceptance criteria covered

AC-32 (difference per employee, the action with preview and confirmation, not automatic, settled not changed and flagged, audited), AC-34 (the líquido as a reference, nothing paid from the run), AC-22/AC-30 (Folha only).

## Open points

- Q-PF7 (PO): reconciliation only for the monthly run (assumed).
- Q-PF12 (Architect): permission to change the payable (here `payroll:update` with the API acting on the payable, and not requiring `employee_payment:update` or `title:update`).
