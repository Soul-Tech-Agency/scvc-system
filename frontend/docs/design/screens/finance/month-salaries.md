# Salários do mês

**Route:** `/financeiro/pagamentos-a-funcionarios/salarios` · **Layout:** App · **Users:** the owner, the financial clerk · **Permission to open:** owner or `employee_payment:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/employee-payments.md` (Salary lines). Feature: `docs/product/features/employee-pay.md` (AC-22 to AC-24).

## Purpose

For one month, show what makes each employee's salary and let who has the accountant's numbers type what adds and what is taken off. The system computes and suggests no tax.

## Layout

- `PageHeader`, the `SectionNav` of `employee-payments.md`, and "Mês do salário" (`MonthInput`, the current month first).
- A `Table`, a row per salary, by name: Funcionário (link to the payment), Bruto, Acréscimos, Descontos, Vales, A pagar, and the action. Below the table's width it scrolls inside its container.
- **Vales of other months** (salary-advance-carry AC-15), under the value of "Vales": "do vale de 12/2026" (`advances_from_other_months`; its own month is named too when a vale of it also came off) and "Faltam R$ 800,01, no próximo salário" (`advances_waiting`, what no later salary took yet), "nos próximos salários" when it is more than the vales this salary took. With the fields empty, only the value.
- The action is "Editar" ("Acréscimos e descontos de {nome}") with `employee_payment:create`. A salary with a payment shows "Já tem pagamento: não muda"; a manual one, "Registrado à mão".
- A salary paid in part, automatic or manual, says under "A pagar" "Pago R$ 1.000,00, falta R$ 2.000,00" (`amount` less `open_amount`, and `open_amount`), in the place of "Já tem pagamento: não muda". The list is read again each time the page opens, because the payment is made on another page.

## Dialog "Acréscimos e descontos"

One line each: Nome, Soma ou desconta, Valor, Observação (optional), and remove; "Adicionar linha" up to 30. "A pagar" follows what is typed, in a `role="status"`. "Salvar" sends every line. A refusal (discounts above the salary, a payment made meanwhile) shows on top and the dialog stays open. When someone else changed the salary, nothing is saved: the dialog says so and shows the lines of now, to type again.

Lines that repeat are listed above, read only, as "De todo mês", with the calculation ("7,50% de R$ 3.000,00").

## Dialog "Acréscimos e descontos de todo mês"

Opened by "Todo mês" on each row, for who has `employee_payment:create`, and by the address `?mes=2026-09&todo_mes={employee}`: a month refused because the deductions leave nothing to pay has no row here, so the employee's page links to it ("Ajustar os descontos"). "Vale a partir de" (the month of the screen first) and one block per line: Nome, Soma ou desconta, Como calcular (Valor fixo or % do bruto), Valor or Percentual, Último mês and Observação (optional). Saving replaces what was set for that month and later. No percentage is suggested. A closed month is refused with the server's message (`period_closed`), and nothing is saved. A change made by someone else meanwhile is told as in the month's dialog.

## States

Loading: `LoadingState`. No salary: "Nenhum salário neste mês". Error: `ErrorAlert` with retry. Without the permission: `ForbiddenState`.
