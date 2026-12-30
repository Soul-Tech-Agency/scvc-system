# payroll: public queries

Read-only functions of the crate, for another module through a port implemented in `app`. They check no permission: the caller does.

## Sector

`cost_center_exists(pool, company_id, cost_center_id)` → whether the company has it, not removed: `staff` checks an employee's sector with it, through `app`.

## Cost of each talhão

`find_field_costs(pool, employees, finance, company_id, from, to)` → for each talhão with a cost center and each month between the two, both included (each the first day of a month, 24 months at most, or `invalid` on `to`): `field_id`, `month` and `amount`, the employer cost of everyone together, with the center's removed ones. A person hired twice in the month is one person, and who has no cost there isn't counted. It reads one month at a time, names no employee, only reads, and its types have no `Debug`, so an amount never reaches a log. Nothing uses it yet: it is for `farming` (FAZ F8), through `app`.

`amount` is a `FieldAmount`: `People(cents)`, or `OnePerson(cents)` when the whole cost is one person's, which is his pay. The caller owes:

- **`OnePerson` only to who has `payroll:read`.** Hiding that line is not enough: a total that includes it gives it by subtraction, and so do the comparison with another month, the other sectors (`GET /payroll/reports/cost-centers`) and the company's charges. Leave it out of every total shown to who lacks the permission, and don't promise that it can't be found.
- **Not to the assistant.** It never sees the payroll, but its gate closes only `payroll_*`, `staff_*` and `finance_employee_payment_*`, and its `read` scope has `field_cost:read` and `payroll_summary:read`: a `farming_*` route with this cost needs its own block.
- **The permission.** The payroll expenses of a plantio already ask for `payroll:read`; `payroll_summary:read` is not enough there.
