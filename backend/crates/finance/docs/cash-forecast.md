# The cash forecast

"Previsão do caixa" (FIN-S4): what will come in and go out by date, so that the company knows how much it can spend before buying. **A future payment is only a forecast: it never moves today's balance** (FIN-P1). Computed on each read; it has no table and writes nothing.

## Usecase

| Usecase | Who can | Rules |
|---|---|---|
| forecast | owner, or `title:read` **and** `account:read`; closed to the assistants | `CashForecastUseCase`, `GET /finance/cash-forecast?from=&to=&group=day\|week\|month` (all required): see below |

"Today" is Brasília's date. `from` is today or later, `to` is `from` or later and at most 365 days from today; otherwise 422 `invalid` on the field.

## Figures

- **`balance`**: today's sum of the accounts not removed, without the credit cards (`find_account_balance_total`, as the dashboard).
- **`lines`**: the open part (amount less what was settled) of the installments of titles not removed, in and out, by due date, in days, weeks (Monday to Sunday) or months cut to `from` and `to`. A period with nothing due has no line. `payable` has the credit cards' bills by their due date, as the dashboard's totals. `balance` is what is expected at the end of the line.
- **`before`**: due from today until the day before `from`; already in every line's `balance`.
- **`lowest_balance`** and **`lowest_on`**: the lowest end of day from today to `to`, today's balance included, whatever the `group`.
- **`overdue`**: due before today, in no balance. The screen adds it with two switches: what is to pay starts on, what is to receive starts off (FIN-Q2's recommendation, the user still has to confirm).
- **`undone`** ("Conta de operação desfeita"): the open part, of any due date, of titles whose origin is canceled or reversed (purchase, sale or its allocation, withdrawal, input purchase and its carrier's freight, service statement, waiver shortfall charge). In no other figure. It leaves when those titles are corrected (FIN-S1; for a sale, returning the payment or keeping it as the customer's credit reverses its bill). With `UNDONE_LEFT_ZERO_ACTIVE` on, what is left of a bill partly paid before the undo is no longer here (`titles-and-settlements.md`).
- **`advances`** ("Adiantamentos a abater"): the balance of each contract's advances is taken off that contract's open bills (purchase, sale, part of a split sale, fixation), the first due first, the overdue ones included, never below zero; a bill that takes no deduction (undone, owed to who paid it) stays as it is. The lines, `before`, `overdue` and the balances come already lowered, and `advances` says by how much until `to`: `payable` for purchase contracts, `receivable` for sale ones. Without `contract:read` nothing is lowered and `advances` is absent, as every figure of an advance; it is absent at zero too.
- **`pending`** ("Ainda sem valor ou data"): how many, never a value: purchases and sales without a price, and open contracts still with a quantity or a value to deliver (sale) or to receive (purchase). A contract whose missing part was accepted by "Tolerar diferença" is out of the count while no more than that is missing; its tolerated percentage alone doesn't take it out, and its open bills count as any other (user, 2026-12-29). Each is `null` without `purchase:read`, `sale:read` or `contract:read`.
- Reversed ("Estornada") and "Não cobrado" amounts are settled, so they are never open. A scheduled salary counts when it has its title.

## Payroll

Who has no `payroll:read` gets no payroll amount in any figure (`sees_payroll`, `is_payroll_title!`), and `payroll_hidden: true` when something due until `to` was left out. The answer never says how much. The assistants never see the payroll, so the operation is `closed` to them.

## Left out

- Customer credits (`finance.partner_credits`): not foreseen, since no one knows if a credit will be returned or used. `pending.customer_credits` counts those with something left.
- To foresee an expense, the person registers a normal title with a future due date; there is no other record of a forecast.
