# Resumo dos pagamentos a funcionários

**Route:** `/financeiro/pagamentos-a-funcionarios/resumo` · **Layout:** App · **Users:** the owner and the manager (the payroll's weight), the financial clerk · **Permission to open:** owner or `employee_payment:read` · **Company kinds:** farm and grain merchant · Desktop first

Rules: `backend/crates/finance/docs/employee-payments.md` (Employee payments, Usecases: summary, Routes). Feature: `docs/product/features/employee-pay.md` (AC-2a, AC-5). Contract: the module's own, as documented; not in `openapi.json` yet (`finance_employee_payment_summary`, confirmed when the backend is built). Patterns: `design-system.md` 3.5 (`SectionNav`), 6.1 (a report scrolls inside its container), 6.2, 6.6, 7.1, 8, 9. Model: `category-report.md`.

## Purpose

For a range of months, show **how much each employee cost, month by month, and how much each type of payment weighs**, so the owner sees the payroll's weight without opening a spreadsheet. It is a reading page: the way to change a number is to record or cancel a payment (`employee-payments.md`).

The numbers are what was recorded as paid or to pay, by the month the payment **refers to** (not the month it was paid). Canceled payments are left out. Nothing is computed or deducted: this is a sum of records, not a payroll.

## Layout

Desktop:

```
+------------------------------------------------------------------------------+
| Resumo dos pagamentos a funcionários                                         |
| Quanto cada funcionário custou por mês e o peso de cada tipo de pagamento.   |
|                                                                              |
| Pagamentos   Resumo                                                          |
|              -------                                                         |
| [ Meses: Últimos 6 meses v ]                                                 |
|                                                                              |
| Por funcionário                                                              |
| +--------------------------------------------------------------------------+ |
| | Funcionário          05/2026   06/2026   07/2026   08/2026   09/2026   Total | |
| |--------------------------------------------------------------------------| |
| | > José da Silva      R$ 2.500  R$ 2.500  R$ 3.100  R$ 2.500  R$ 3.100  R$ 13.700 | |
| |   Salário            R$ 2.500  R$ 2.500  R$ 2.500  R$ 2.500  R$ 2.500  R$ 12.500 | |
| |   Hora extra            —         —      R$ 600       —      R$ 600   R$ 1.200 | |
| | > Maria Souza        R$ 3.100  R$ 3.100  R$ 3.100  R$ 3.100  R$ 3.100  R$ 15.500 | |
| |--------------------------------------------------------------------------| |
| | Total do mês         R$ 5.600  R$ 5.600  R$ 6.200  R$ 5.600  R$ 6.200  R$ 29.200 | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| Por tipo                                                                     |
| +--------------------------------------------------------------------------+ |
| | Tipo                 05/2026   06/2026   07/2026   08/2026   09/2026   Total | |
| | Salário              R$ 5.600  R$ 5.600  R$ 5.600  R$ 5.600  R$ 5.600  R$ 28.000 | |
| | Hora extra              —         —      R$ 600       —      R$ 600   R$ 1.200 | |
| |--------------------------------------------------------------------------| |
| | Total do mês         R$ 5.600  R$ 5.600  R$ 6.200  R$ 5.600  R$ 6.200  R$ 29.200 | |
| +--------------------------------------------------------------------------+ |
|                                                                              |
| Só entram os pagamentos registrados, pelo mês a que se referem. Nada é       |
| calculado nem descontado.                                                    |
+------------------------------------------------------------------------------+
```

(The wireframe drops the cents to fit; the screen shows them, "R$ 2.500,00".)

- **Two tables from one call.** "Por funcionário" has a row per employee and a column per month of the range, oldest at the left, with a "Total" column and a last row "Total do mês". Each employee's row opens (a disclosure button before the name) to the rows of the types he received in the range, with the same columns, so the owner sees where a month's cost came from. "Por tipo" has a row per type that has any value in the range (in the order of the glossary: Salário, Diária, Adiantamento (vale), Hora extra, Férias, 13º salário, Rescisão, Prêmio, Outros) and the same columns and totals.
- **Zero or no payment is "—"** in `text-muted-foreground`; a payment of R$ 0 cannot exist (the amount is above 0).
- **Days paid.** Where an employee's month includes Diária payments, the cell has a second line in `text-muted-foreground`, "4,5 dias" ("1 dia", "0,5 dia"), under the money; the employee's type row "Diária" shows the same, the "Total" column of an employee adds the days of the range ("22 dias"), and "Total do mês" adds the days of all employees. It is the days of the payments, not days worked by the clock: a diarista without an account has no other record of his days (`staff`, Diaristas), and one who punches has his days on his sheet. The days of a month are those of its Diária payments (a payment never spans two months).
- Example: a diarista's cell for 09/2026 with one Diária of 4,5 days and R$ 450,00 reads "R$ 450,00" over "4,5 dias".
- A month header is a link when the member may read the list: it goes to the payments of that month (`/financeiro/pagamentos-a-funcionarios?periodo=personalizado&mes_de=…&mes_ate=…`); an employee's name goes to the payments of that employee in the range (`funcionario`).
- **The range is limited by the table's width, not by a rule.** More months than fit scroll inside the container, with the employee/type column sticky and a visible scrollbar (the exception 6.1 allows for reports). On a phone the same: the first column is sticky, and a note under the title reads "Deslize a tabela para o lado para ver os outros meses."

## Components

`PageHeader`, `SectionNav`, `MonthRangeFilter` (6.2; see `employee-payments.md`), `Table` (not `DataTable`: no pager, with total rows), disclosure buttons (`Button` `ghost`, `ChevronRight` and `ChevronDown`), `Money`, `Empty`, `Alert`, `Skeleton`, `RequirePermission`.

## Filter and columns

| Control | Label | Options | URL | API parameter |
|---|---|---|---|---|
| Meses | "Meses: Últimos 6 meses" | the presets of `employee-payments.md` without "Todo o período" (the API requires both months): Este mês, Mês passado, Últimos 3 meses, Últimos 6 meses (default), Este ano, Personalizado | `periodo`, `mes_de`, `mes_ate` (`yyyy-MM`) | `from_month`, `to_month` (`yyyy-mm`), **both required**: the screen always sends them |

| Column | Content | Alignment | API field |
|---|---|---|---|
| Funcionário / Tipo | the name (a disclosure button and a link) or the type's word | left, sticky | `employee_name`, `kind` |
| Each month | `Money`, `mm/aaaa` in the header; under it, when there are Diária days, "4,5 dias" | right, `tabular-nums` | `total`, the total per kind of that employee and month, and `days` (the days of its Diária payments) |
| Total | `Money`: the sum of the row, computed on the screen; under it the sum of the days | right | derived |
| Total do mês (last row) | the sum of the column, and of its days | right | derived |

The API answers, for each employee and month, the total, the total per kind, and the days of the Diária payments (the module's docs). Every other figure on the page is a sum of those, computed in integer cents on the screen and in half days (an integer count of halves, shown with a decimal comma) for the days. The order of the employees is the API's.

## Actions

| Action | What it does | Call |
|---|---|---|
| Open the page; change the months | puts the months in the URL, then asks | `GET /employee-payments/summary?from_month=&to_month=` (`finance_employee_payment_summary`) |
| Open or close an employee's row | shows or hides his types | none |

## States and texts

| State | What the user sees |
|---|---|
| Loading, first | the real header and the filter; two skeleton tables of 4 rows |
| Loading, again | tables at `opacity-60`, `aria-busy` |
| Empty (the range has no payment) | `Empty` with icon `WalletCards`, title "Nenhum pagamento neste período", text "Nenhum pagamento foi registrado para estes meses. Escolha outro período.", button "Mudar o período" |
| Error | `Alert` destructive with the API's message and "Tentar de novo" |
| No permission | `ForbiddenState` |
| A value too large | "Valor muito grande" (7.12), in the cell |

## Responsive

360 px as above: a sticky first column, the months scroll sideways inside the table's own container with a visible scrollbar; the two tables stack. The disclosure buttons are 44 px.

## Accessibility

- `h1` "Resumo dos pagamentos a funcionários"; "Por funcionário" and "Por tipo" are `h2`; each table has a hidden `caption` ("Pagamentos por funcionário e mês", "Pagamentos por tipo e mês"); month headers are `th scope="col"`, the names `th scope="row"`; totals are in `tfoot`.
- The disclosure button is named "Mostrar os tipos de José da Silva" and "Ocultar os tipos de José da Silva", with `aria-expanded`.
- Every money value carries "R$"; an empty cell has the hidden text "sem pagamento". The result is announced politely after the months change ("Resumo atualizado para Últimos 6 meses").
- There is no chart: the tables already answer with exact numbers. A chart can be added later with the `--chart-*` tokens and a label on every bar.

## Acceptance criteria covered

| AC | Where |
|---|---|
| employee-pay AC-2a (the summary shows the month's days paid to Antônio) | the second line "4,5 dias" in the cells, the Diária row, and the totals |
| employee-pay AC-5 (the summary shows, per employee and month, the total and the total per type) | "Por funcionário" with its type rows; "Por tipo" |
| AC-8 (without `employee_payment:read`, 403) | `ForbiddenState` |

## Open points

- The shape of the answer (`employee_id`, `employee_name`, `month`, `total`, `by_kind`, `days`) is the proposal; whether `days` is given per employee and month or per kind is not in the docs (the screen needs it per employee and month, and for the Diária row of the type table); `frontend-dev` follows the real names when the module is built.
- The summary shows salaries per person, so the permission `employee_payment:read` should go to the owner and to few others.
