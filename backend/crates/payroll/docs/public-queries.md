# payroll: public queries

Read-only functions of the crate, for another module through a port implemented in `app`. They check no permission: the caller does.

## Sector

`cost_center_exists(pool, company_id, cost_center_id)` → whether the company has it, not removed: `staff` checks an employee's sector with it, through `app`.

## Cost of each talhão

`find_field_costs(pool, employees, finance, company_id, from, to)` → for each talhão with a cost center and each month between the two, both included (each the first day of a month): `field_id`, `month`, `amount` (the employer cost of everyone together, with the center's removed ones) and `single_person`. A person hired twice in the month is one person, and who has no cost there isn't counted. With `single_person` the amount is that person's pay: whoever shows it hides it from who lacks `payroll:read`. It names no employee, `FieldCost` has no `Debug` so an amount never reaches a log, it only reads, and it checks no permission. It reads one month at a time. Nothing uses it yet: it is for `farming` (FAZ F8), through `app`.
