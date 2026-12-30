# Salários do mês

**Route:** `/financeiro/pagamentos-a-funcionarios/salarios` · **Layout:** App · **Users:** the owner, the financial clerk · **Permission to open:** owner or `employee_payment:read` · **Company kinds:** farm and grain merchant

Rules: `backend/crates/finance/docs/employee-payments.md` (Salary lines). Feature: `docs/product/features/employee-pay.md` (AC-22 to AC-24).

## Purpose

For one month, show what makes each employee's salary and let who has the accountant's numbers type what adds and what is taken off. The system computes and suggests no tax.

## Layout

- `PageHeader`, the `SectionNav` of `employee-payments.md`, and "Mês do salário" (`MonthInput`, the current month first).
- A `Table`, a row per salary, by name: Funcionário (link to the payment), Bruto, Acréscimos, Descontos, Vales, A pagar, and the action. Below the table's width it scrolls inside its container.
- The action is "Editar" ("Acréscimos e descontos de {nome}") with `employee_payment:create`. A salary with a payment shows "Já tem pagamento: não muda"; a manual one, "Registrado à mão".

## Dialog "Acréscimos e descontos"

One line each: Nome, Soma ou desconta, Valor, Observação (optional), and remove; "Adicionar linha" up to 30. "A pagar" follows what is typed, in a `role="status"`. "Salvar" sends every line. A refusal (discounts above the salary, a payment made meanwhile) shows on top and the dialog stays open. When someone else changed the salary, nothing is saved: the dialog says so and shows the lines of now, to type again.

## States

Loading: `LoadingState`. No salary: "Nenhum salário neste mês". Error: `ErrorAlert` with retry. Without the permission: `ForbiddenState`.
