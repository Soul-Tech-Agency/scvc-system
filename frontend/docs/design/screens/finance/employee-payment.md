# Um pagamento a funcionário

**Route:** `/financeiro/pagamentos-a-funcionarios/{id}` · **Layout:** App · **Users:** the financial clerk (checks what was typed, cancels a mistake), the owner · **Permission to open:** owner or `employee_payment:read`; canceling needs `employee_payment:delete`; the links need `title:read` and `employee:read` · **Company kinds:** farm and grain merchant · Desktop first

Rules: `backend/crates/finance/docs/employee-payments.md` (Employee payments, EmployeePayment, Usecases: get, cancel, Routes, Errors), `backend/crates/finance/docs/titles-and-settlements.md` (Title, Settlement). Features: `docs/product/features/employee-pay.md` (AC-2a, AC-6, AC-7, AC-8), `docs/product/features/closed-month-payroll.md` (AC-6). Contract: the module's own, as documented; not in `openapi.json` yet (`finance_employee_payment_get`, `finance_employee_payment_cancel`). Patterns: `design-system.md` 3.5 (Detail), 6.5, 6.7, 6.9, 7.1, 8, 9. Model: `input-purchase.md`.

## Purpose

Show one payment as it was recorded and say where it stands: still to pay, partly paid, paid, or canceled. A payment is **never edited**: the amount, the type, the month, and the days are fixed by the conta they made (`title_total_fixed`). What the page offers is the way out of a mistake: cancel the payment (its conta is removed) and record it again.

## Layout

```
+------------------------------------------------------------------------------+
| Pagamentos a funcionários / Salário 09/2026                                  |
|                                                                              |
| Pagamento a José da Silva  [Registrado]                [Mais ações v]        |
| Salário · 09/2026                                                            |
|                                                                              |
| +--------------------------------------------------------------------------+ |
| | (v) Registrado                                                           | |
| |     R$ 2.500,00 a pagar a José da Silva, vence em 05/10/2026.            | |
| |     Ver a conta a pagar                                                  | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| O pagamento                                                                  |
|   Funcionário      José da Silva                                             |
|   Tipo             Salário                                                   |
|   Mês de referência 09/2026                                                  |
|   Valor            R$ 2.500,00                                               |
|   Categoria        Salários                                                  |
|   Observações      —                                                         |
|   Registrado em    05/10/2026                                                |
|                                                                              |
| A conta a pagar                                                              |
|   Situação         [Em aberto]                                               |
|   Em aberto        R$ 2.500,00                                               |
|   Vencimento       05/10/2026                                                |
|                                                                              |
| Como corrigir                                                                |
|   Se o valor, o tipo ou o mês estiverem errados, cancele o pagamento e       |
|   registre de novo.                                  [ Cancelar pagamento ]  |
+------------------------------------------------------------------------------+
```

A **Diária** adds two rows to "O pagamento": "Dias pagos" ("4,5 dias") and "Valor de um dia" ("R$ 100,00": the amount divided by the days, rounded to the cent, display only). Its title line reads "Diárias · 09/2026 (4,5 dias)", the same words as its conta.

`max-w-3xl`. Phone (360 px): the pairs stack; "Cancelar pagamento" is an `outline` button, full width at 44 px.

## Components

`PageHeader` with `Breadcrumb`, `Alert` (the status block), `Badge` (6.9), `LabeledValue` (`dl`), `Money`, `DateTime`, `Button`, `DropdownMenu`, `ConfirmDialog` (`simple`), `Skeleton`, `RequirePermission`.

## Header

| Part | Content |
|---|---|
| Breadcrumb | "Pagamentos a funcionários / {Tipo} {mm/aaaa}"; below 640 px a single link "Pagamentos a funcionários" |
| Title | "Pagamento a {nome}" ("Pagamento a uma pessoa removida" when `employee_name` is `null`) |
| Badge | the situation of the payment: **Registrado** (`success`, `CheckCircle2`) or **Cancelado** (`outline` neutral, `Ban`) |
| Description | "{Tipo} · {mm/aaaa}", and for a Diária "Diárias · {mm/aaaa} ({n} dias)" |
| Menu "Mais ações" | "Ver conta a pagar" (owner or `title:read`, while Registered); "Ver funcionário" (owner or `employee:read`; `/funcionarios?parceiro={employee_id}&situacao=all`); a `Separator`; "Cancelar pagamento" (owner or `employee_payment:delete`, `text-destructive`, while Registered) |

## The status block

One block, always first; its title is the situation in words with the hidden prefix "Situação: ".

| Situation | Variant | Sentence |
|---|---|---|
| Registered, the conta open or partly paid | `success` | "{valor} a pagar a {nome}, vence em {data}." and the link "Ver a conta a pagar" (with `title:read`) |
| Registered, the conta paid | `success` | "{valor} pago a {nome} em {data}." and the link "Ver a conta a pagar" |
| Registered, the conta overdue | `warning` | "{valor} a pagar a {nome}, venceu em {data}." |
| Canceled | neutral (`Alert` default) | "Este pagamento foi cancelado e não gera conta a pagar." |

The due date and the overdue mark come from the conta (`title_next_due_on`, `title_overdue`, proposed); until the API sends them, from the payment's `due_on` (see the open points).

## Content

### O pagamento

| Label | Content | API field |
|---|---|---|
| Funcionário | the name as a link to `/funcionarios?parceiro={employee_id}&situacao=all` (with `employee:read`; plain text otherwise); "Pessoa removida" in `text-muted-foreground` when `employee_name` is `null` | `employee_id`, `employee_name` |
| Tipo | the word of the type (Salário, Diária, Adiantamento (vale), Hora extra, Férias, 13º salário, Rescisão, Prêmio, Outros) | `kind` |
| Dias pagos (Diária only) | "4,5 dias" ("1 dia", "0,5 dia") | `days` |
| Valor de um dia (Diária only) | `Money` per day, display only | derived |
| Mês de referência | `mm/aaaa` | `reference_month` |
| Salário bruto, the salary lines (each by its name, a discount as a negative), Vale | the automatic salary before the vales and what they took off, as a negative; only when something was deducted. The same two lines are on the conta a pagar (`title.md`), above "Total", for who has `employee_payment:read` | `gross_amount`, `amount` |
| Valor | `Money` | `amount` |
| Vale de 12/2026 | in the place of "Vale", one line for each month a vale came from, its own month too, when one came from another month; the same on the conta a pagar | `advances_from_other_months` |
| Descontado do salário | on a vale that came off the salary | `deducted_amount` |
| Descontado do salário de 12/2026 | in its place on a vale that goes on to other months, one line for each salary, with "Ver o salário de 12/2026" | `advance_carry.deductions` |
| Categoria | the category's name | `category_id`, `category_name` |
| Observações | the text, or "—" | `notes` |
| Registrado em | `DateTime` (date only) | `created_at` |

An alert above it: "Há vale não descontado: R$ 500,00." (never "deste mês": it may come from an earlier one) with the button "Descontar" (`POST /employee-payments/{id}/deduct-advances`, `employee_payment:create`), or, when the salary has a payment, the amount to settle by hand and no button. On a vale that passed the salary: "R$ 500,01 deste vale passaram do salário do mês e não foram descontados. Decida com o funcionário como acertar."

**A vale that goes on to other months** (`advance_carry`, salary-advance-carry AC-10, AC-13, AC-15) has, in the place of the alert about what passed the salary:

| Case | Text |
|---|---|
| something waits | "Falta descontar: R$ 800,01, do próximo salário." (`info`); "dos próximos salários" when it is more than the largest part a salary took, "a partir do próximo salário" when none took any |
| a Salário typed by hand stopped it | "O salário de 01/2027 foi lançado à mão. Os R$ 800,01 que faltavam não serão descontados de outro mês: confira se já saíram dele." (`info`) |
| canceled, with salaries already paid | "R$ 2.999,99 foram descontados do salário de 12/2026, que já foi pago e não muda. Acerte esse valor com o funcionário." (`warning`) |
| canceled, with an unpaid salary of a closed month (`month_closed`) | the same, with "que está em mês fechado e não muda"; with both cases, "que já foram pagos ou estão em mês fechado e não mudam" |

**"Há vale não descontado" while such a vale waits.** `undeducted_advances` comes whole on every open salary that could take it, so the page reads the employee's vales up to that month (`meta.totals.waiting_advances`) and, with something waiting, adds "É um valor só, mesmo que apareça em outro salário deste funcionário: ele sai uma vez, do salário mais antigo que ainda pode mudar." While it reads again, or if that fails, the addition isn't shown. A salary with a payment never counts a vale that goes on, so it keeps "acerte esse valor à mão".

### A conta a pagar

Shown while the payment is Registered. The situation badge (6.9: Em aberto, Parcial, Paga, and the mark Vencida), "Em aberto" (`open_amount`), and the due date. The link "Ver a conta a pagar" (owner or `title:read`) goes to `/financeiro/contas-a-pagar/{title_id}`, where the baixa is given. The employee's PIX and the rest of "Como pagar" are on the conta's page (`title.md`).

### Como corrigir

| The payment | Text | Action |
|---|---|---|
| Registered, the conta without baixa | "Se o valor, o tipo ou o mês estiverem errados, cancele o pagamento e registre de novo. Só o vencimento pode ser mudado direto na conta a pagar." Who can't cancel and register again sees "…peça a quem pode cancelar e registrar de novo." | "Cancelar pagamento" |
| Registered, the conta with a baixa | the text above and an `Alert` (`warning`): "A conta a pagar tem baixa. Se o mês estiver fechado, o dono precisa reabrir antes. Depois, estorne a baixa e cancele o pagamento." | the button stays available; the API refuses with `title_has_settlements` and the dialog says it |
| Canceled | "Nada a corrigir: este pagamento não vale." | none |

## Cancelar pagamento

`simple` `ConfirmDialog`: title "Cancelar o pagamento de {tipo} de {nome}?" (for a Diária, "Cancelar as diárias de {mm/aaaa} de {nome}?"); text "O pagamento fica como Cancelado e a conta a pagar dele é removida. Se o mês estiver fechado, o dono precisa reabrir antes. Depois, se a conta já tem baixa, estorne a baixa e cancele o pagamento."; the dismiss button is "Voltar" and the confirm is "Cancelar pagamento" (`destructive`), so the two words are never side by side (6.5). Pending "Cancelando…". On success: toast "Pagamento cancelado.", and the page reads the payment again.

For a vale that goes on to other months, in the place of the sentence about the salary, the window reads the payment again and lists "Muda" ("01/2027: R$ 800,01 voltam para o salário") and "Não muda" ("12/2026, já pago: R$ 2.999,99 a acertar com o funcionário", or "12/2026, mês fechado: …" with `month_closed`); an empty list is not drawn. While it reads: `Skeleton`, confirm disabled. It failed: "Não foi possível ver os meses deste vale." with "Tentar de novo", confirm disabled.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page | loads the payment with its conta (`title_id`, `title_status`, `open_amount`) | `GET /employee-payments/{id}` (`finance_employee_payment_get`) |
| Cancelar pagamento | the confirmation above | `POST /employee-payments/{id}/cancel` (`finance_employee_payment_cancel`) → 200 |
| Ver conta a pagar; Ver funcionário | navigate | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading | the breadcrumb and the title area at once; skeleton of the block and two `dl`s |
| Loaded | as in the layout |
| Not found | `Not found` state (6.7): "Registro não encontrado", button "Voltar para pagamentos a funcionários" |
| Error loading | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| 422 `title_has_settlements` (canceling) | `Alert` destructive inside the dialog: the API's message, "A conta já tem baixas. Estorne as baixas antes."; the link "Ver a conta a pagar"; the dialog stays open and the confirm button becomes "Fechar" |
| 422 `period_closed` (canceling a payment of a closed month, or whose unpaid conta is due in one) | the same `Alert` with the API's message, before any word about the baixa; for the owner, the link "Ir para o fechamento" to that month; the confirm button becomes "Fechar" |
| 422 `invalid` on `status` (already canceled) | info toast "Esse pagamento já tinha sido cancelado."; the page reads the payment again |
| 409 `conflict` | toast with the API's message; the page reads the payment again |
| 403 | toast with the API's message |
| Network failure | toast "Sem conexão com o servidor. Confira a internet e tente de novo." |
| Success | the toast above and the new state of the page (the badge becomes Cancelado) |

## Responsive

360 px as above. The dialog is full width at the bottom, with rounded top corners and a stacked footer.

## Accessibility

- `h1` "Pagamento a {nome}" (`<title>` "Pagamento a {nome} · {APP_NAME}"); the status block title and the sections are `h2`; the pairs are `dl`.
- The situation is a word with an icon; the money values carry "R$". Focus returns to the button that opened the dialog, or to the status block's heading when that button is gone.

## Acceptance criteria covered

| AC | Where |
|---|---|
| employee-pay AC-2a (a Diária shows its days and R$ 100,00 per day; the conta "Diárias 09/2026 (4,5 dias)") | the Diária rows and the title line |
| AC-6 (canceling an unpaid payment: "Cancelado", its conta gone; one already paid: `title_has_settlements`) | "Cancelar pagamento" and its `Alert` |
| closed-month-payroll AC-6 (a payment of a closed month isn't canceled) | the dialog's `Alert` |
| AC-7 (the generated conta's total is fixed; the due date can be changed while unpaid) | "Como corrigir" |
| AC-8 (without `:delete` no cancel; without `:read` no page) | the menu item is hidden; `ForbiddenState` |

## Open points

- The conta's current due date and overdue mark are not in the payment's response (only `due_on`, which the clerk can move on the conta). Recommendation: add `title_next_due_on` and `title_overdue`, as a purchase of supplies carries `title_*`.
- A canceled payment has no conta, so "A conta a pagar" is not drawn for it.
