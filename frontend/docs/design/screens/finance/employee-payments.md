# Pagamentos a funcionários

**Route:** `/financeiro/pagamentos-a-funcionarios` · **Layout:** App · **Users:** the financial clerk (records what is paid), the owner (the payroll's weight) · **Permission to open:** owner or `employee_payment:read`; the actions need `employee_payment:create` and `employee_payment:delete`; the link to the conta needs `title:read` · **Company kinds:** farm and grain merchant · Desktop first

Rules: `backend/crates/finance/docs/employee-payments.md` (Employee payments, EmployeePayment, Usecases, Routes, Errors), `backend/crates/finance/docs/titles-and-settlements.md` (Title). Features: `docs/product/features/employee-pay.md` (AC-2a, AC-5, AC-6, AC-8), `docs/product/features/closed-month-payroll.md` (AC-6). Contract: the module's own, as documented; it is not in `openapi.json` yet, so the operation ids follow the module's pattern (`finance_employee_payment_list`) and are confirmed when the backend is built. Patterns: `design-system.md` 3.5 (List, `SectionNav`), 6.1, 6.2, 6.5, 6.6, 6.9, 7.1, 8, 9.

## Purpose

Show what the company paid each employee, by type and by month, as recorded: a salary, a diária (a diarista's days worked, with the number of days), an advance (vale), overtime, vacation, the 13th, a termination, a bonus, or something else. The system **only records what is paid**: it computes no payroll and deducts nothing, so the number here is the number that left (or will leave) the account. Each payment has its conta a pagar, which is where it is paid and settled.

It is the home of the area: the clerk opens it to register the month's payments and to see which are still open; the owner opens "Resumo" (`employee-payments-summary.md`) to see the weight per month, and "Salários do mês" (`month-salaries.md`) to type what adds and what is taken off.

**Who sees the pay.** The user's rule: only who can see the finance. The list needs `employee_payment:read`. The conta a pagar of each payment, its baixas, and the account's lançamentos are visible to whoever reads them, as any conta (the screens do not hide them). The staff screens (`screens/staff/`) show no money.

## Layout

```
+------------------------------------------------------------------------------+
| Pagamentos a funcionários                          [ + Registrar pagamento ] |
| O que a companhia pagou a cada funcionário, por tipo e mês. Cada pagamento   |
| gera uma conta a pagar.                                                      |
|                                                                              |
| Pagamentos   Salários do mês   Resumo                                        |
| ----------                                                                   |
| [ Meses: Últimos 3 meses v ] [ Funcionário: Todos v ] [ Tipo: Todos v ]      |
| [ Situação: Registrados v ]                                  Limpar filtros  |
| Total no filtro: R$ 14.650,00 (nos 6 pagamentos registrados)                 |
| +--------------------------------------------------------------------------+ |
| | Pagamento                    Mês       Valor        Situação          [..]| |
| |--------------------------------------------------------------------------| |
| | José da Silva                09/2026   R$ 2.500,00  [Paga]                [..]| |
| | Salário                                                                  | |
| | José da Silva                10/2026   R$ 600,00    [Em aberto]           [..]| |
| | Adiantamento (vale)                                 vence 20/10/2026      | |
| | Antônio Lima                 09/2026   R$ 450,00    [Paga]                [..]| |
| | Diária · 4,5 dias                      R$ 100,00 / dia  paga em 12/09/2026 | |
| | Maria Souza                  09/2026   R$ 3.100,00  [Parcial] [Vencida]   [..]| |
| | Salário                                                                  | |
| +--------------------------------------------------------------------------+ |
| 1–6 de 6                                                                     |
+------------------------------------------------------------------------------+
```

Phone (360 px): the "Meses" and "Situação" filters inline, "Funcionário" and "Tipo" in the "Filtros" sheet; each payment is a list item: the employee's name as the link and the menu at the top right, "{Tipo} · {mm/aaaa}" below, the value, then the conta's badges.

`SectionNav` ("Pagamentos" is current, `aria-current="page"`; "Salários do mês" goes to `/financeiro/pagamentos-a-funcionarios/salarios`; "Resumo" goes to `/financeiro/pagamentos-a-funcionarios/resumo`).

The first column has two lines: the employee's name as the link to the payment (`/financeiro/pagamentos-a-funcionarios/{id}`; "Funcionário removido" when `employee_name` is `null`), and under it the type of the payment in `text-muted-foreground`. A canceled payment is listed in `text-muted-foreground` with its badge.

**The total line** (under the filters, `text-sm`, `tabular-nums`, `Money`): "Total no filtro: R$ 14.650,00 (nos 6 pagamentos registrados)" ("no único pagamento registrado" for one), read from `meta.totals.amount` of the list call, which sums the whole filtered set of the payments **Registered**, not the page. It follows the same rules as the totals line of `titles.md`: hidden when the situation is "Cancelados", and the old number stays at `opacity-60` while a new filter loads.

## Components

`PageHeader`, `SectionNav`, `FilterBar` (`MonthRangeFilter`, `PartnerCombobox`, `Select`, "Limpar filtros", and the "Filtros" `Sheet` on phones), `DataTable` with `mobileRow` and the pager, `Badge` (6.9), `Money`, `DropdownMenu`, `ConfirmDialog` (`simple`), `Empty`, `Alert`, `Skeleton`, `Button`, `RequirePermission`. `MonthRangeFilter` (6.2) is the period filter of months: the presets and the two `MonthInput`s (7.5).

## Filters

The default view is the last 3 months by reference month, only Registered payments, newest month first (the API's order: `reference_month DESC, created_at DESC, id DESC`), 20 per page.

| Control | Label (the closed control says it) | Options | URL | API parameter |
|---|---|---|---|---|
| Meses | "Meses: Últimos 3 meses" | Este mês, Mês passado, Últimos 3 meses (default), Últimos 6 meses, Este ano, Todo o período, Personalizado (two `MonthInput`s "De" and "Até") | `periodo` (`mes`, `mes-passado`, `3m`, `6m`, `ano`, `todos`, `personalizado`), `mes_de`, `mes_ate` (`yyyy-MM`) | `from_month`, `to_month` (`yyyy-mm`), both optional; "Todo o período" sends neither |
| Funcionário | "Funcionário: Todos" | `PartnerCombobox` fixed to the type `employee` (a former employee is listed too); first option "Todos os funcionários" | `funcionario` (the partner's id) | `employee_id` |
| Tipo | "Tipo: Todos" | Todos os tipos; Salário (`salary`), Diária (`daily_wage`), Adiantamento (vale) (`advance`), Hora extra (`overtime`), Férias (`vacation`), 13º salário (`thirteenth_salary`), Rescisão (`termination`), Prêmio (`bonus`), Outros (`other`) | `tipo` (the API's value) | `kind` |
| Situação | "Situação: Registrados" | Registrados (default, `registered`), Cancelados (`canceled`), Todos | `situacao` (the API's value; "Todos" is `todas` and sends no `status`) | `status` |

A change in any filter goes back to page 1. "Limpar filtros" puts the months back on Últimos 3 meses and the situation on Registrados. A page opened from an employee ("Ver pagamentos") has `funcionario` set and the months on "Todo o período".

## Columns

| Column | Content | Alignment | API field |
|---|---|---|---|
| Pagamento | the employee's name as a link; under it the type ("Adiantamento (vale)"); for a Diária, the type with its days: "Diária · 4,5 dias" ("1 dia", "0,5 dia") | left | `employee_name`, `kind`, `days` |
| Mês | the reference month, `mm/aaaa` | left, `tabular-nums` | `reference_month` |
| Valor | `Money`; for a Diária, under it in `text-muted-foreground` the value of a day, "R$ 100,00 / dia" (the amount divided by the days, rounded to the cent, display only; the API stores no rate) | right, `tabular-nums` | `amount`, `days` |
| Situação | for a Registered payment, the conta's situation (6.9: **Em aberto**, **Parcial**, **Paga**) and the mark **Vencida** when it applies, and under it "vence em {data}" while open; for a canceled one, the badge **Cancelado** (`outline` neutral, `Ban`) | left | `title_status`, `due_on`, `status` |
| (Ações) | `MoreHorizontal` menu | right | — |

"vence em" uses the conta's current due date (`title_next_due_on`) because the clerk can move it in Contas a pagar; until the API sends it, the screen shows the payment's `due_on` (see the open points). A payment already paid says "paga em {data}" in the same place.

## Row actions

The menu button is named "Ações do pagamento de {tipo} de {nome}".

| Item | Visible when | What it does |
|---|---|---|
| Ver pagamento | always | goes to `/financeiro/pagamentos-a-funcionarios/{id}` |
| Ver conta a pagar | owner or `title:read`, and the payment is Registered | goes to `/financeiro/contas-a-pagar/{title_id}` |
| Ver funcionário | owner or `employee:read` | goes to `/funcionarios?parceiro={employee_id}&situacao=all` |
| Cancelar pagamento | owner or `employee_payment:delete`, and the payment is Registered; separated by a `Separator`, `text-destructive` | the confirmation below |

**Cancelar pagamento (`simple`):** title "Cancelar o pagamento de {tipo} de {nome}?"; text "O pagamento fica como Cancelado e a conta a pagar dele é removida. Se o mês estiver fechado, o dono precisa reabrir antes. Depois, se a conta já tem baixa, estorne a baixa e cancele o pagamento."; the dismiss button is "Voltar" (the confirm is "Cancelar pagamento", so the two words are never side by side, 6.5); success: toast "Pagamento cancelado." and the list reloads. If the API refuses with 422 `title_has_settlements`, its message, "A conta já tem baixas. Estorne as baixas antes.", shows in an `Alert` inside the dialog, which stays open, with the link "Ver a conta a pagar" and the button "Fechar". A closed month (422 `period_closed`) is refused the same way, and the owner's link is "Ir para o fechamento".

## Actions

| Action | What it does | Call |
|---|---|---|
| Registrar pagamento (`employee_payment:create`) | goes to `/financeiro/pagamentos-a-funcionarios/novo` | none |
| Open the list; filter; page | changes the URL, then the query | `GET /employee-payments?page=&per_page=&employee_id=&kind=&status=&from_month=&to_month=` (`finance_employee_payment_list`) → `{ data: [EmployeePaymentData], meta: { page, per_page, total, totals: { amount } } }` |
| Cancelar pagamento | the confirmation above | `POST /employee-payments/{id}/cancel` (`finance_employee_payment_cancel`); 422 `invalid` on `status` ("Este pagamento já foi cancelado."): info toast "Esse pagamento já tinha sido cancelado." and the list reloads |
| Limpar filtros | as above | same list call |

`EmployeePaymentData`: `id`, `employee_id`, `employee_name`, `kind`, `reference_month`, `amount`, `days` (a decimal such as `4.5`, only for `daily_wage`), `due_on`, `category_id`, `category_name`, `notes`, `status`, `title_id`, `title_status`, `open_amount`, `version`, `created_at` (the module's docs).

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and filter bar; 8 skeleton rows (5 list items on a phone) |
| Loading, again | rows at `opacity-60`, `aria-busy` |
| Empty, default filters | `Empty` with icon `WalletCards`, title "Nenhum pagamento neste período", text "Registre aqui o salário, as diárias, o vale, as horas extras e o que mais a companhia paga a cada funcionário. Cada pagamento gera uma conta a pagar.", buttons "Mudar o período" and (only with `employee_payment:create`) "Registrar pagamento" |
| Empty, filtered | `Empty` with icon `SearchX`, title "Nada encontrado", text "Nenhum pagamento corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.", button "Limpar filtros" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A picker without permission | "Funcionário" is replaced by "Você não tem permissão para ver os parceiros."; the other filters keep working |
| Canceling | the dialog's button "Cancelando…" |
| Success | the toast above and the refreshed list |

## Responsive

360 px as above; the primary button goes under the title, full width at 44 px. From 768 px the table shows its columns; between 768 and 1023 px "Mês" goes under the employee's name.

## Accessibility

- Table `caption` "Lista de pagamentos a funcionários"; the first column is the link; the actions column header is the hidden text "Ações".
- The situation is a word with an icon; "Vencida" is a badge and the date is written. Every money value carries "R$".
- The result count and the total are announced politely after a filter changes ("6 pagamentos, total R$ 14.650,00"). The `SectionNav` is a `nav` named "Pagamentos a funcionários".

## Acceptance criteria covered

| AC | Where |
|---|---|
| employee-pay AC-2a (a "Diária" of 09/2026, 4,5 days, R$ 450,00, paid: the payment shows R$ 100,00 per day; the conta reads "Diárias 09/2026 (4,5 dias)") | the Pagamento and Valor columns of a Diária |
| employee-pay AC-5 (list by employee, a range of months, and type; each line shows the employee, type, month, amount, and its conta's status, with the total of the filter) | the filters, the columns, the total line; the per-employee summary is `employee-payments-summary.md` |
| AC-6 (cancel an unpaid payment: "Cancelado", its conta removed; one already paid: `title_has_settlements`) | "Cancelar pagamento" and its `Alert` |
| AC-8 (without `employee_payment:read` no list; without `:create` or `:delete` no recording or cancel) | `ForbiddenState`; the buttons and the menu item are hidden |

## Open points

- **The conta's due date and situation.** The payment carries `due_on`, but the clerk can move the conta's due date, and the conta can become overdue. Recommendation: the payment's response also carries `title_next_due_on` and `title_overdue`, as a purchase of supplies does (`title_*`); until then "Vencida" is worked out from `due_on` and `open_amount`, and may differ from the conta.
- Someone with `title:read` and not `employee_payment:read` sees these payments in Contas a pagar, with the employee's name (user's decision: "only who can see the finance").
