# ADR 0020: Expense report per company (`GET /finance/reports/expenses`)

**Status:** **Accepted** (2026-11-07). The user answered **(a)** to every question, Q-1 to Q-11 (`docs/delivery/decisions.md`, 2026-11-07). The text below is built on those answers; the alternatives were removed. History: proposed 2026-11-07 by the Software Architect; QA [Security] approved (Deltas 1 and 2); the DBA approved with adjustments (Deltas 3 and 4). Deltas 1 to 5 and Note 1 apply and rule over the decisions they name.
**Spec:** `docs/product/features/partner-expense-report.md` on `build/po-partner-expense-report` @ e7b0955d (AC-1 to AC-25, backlog #76; drafted on 00655aeb).
**Design:** `frontend/docs/design/screens/finance/expense-report.md` and `expense-report-print.md` on `build/design-partner-expense-report` @ 0d8310a5.
**Related:** ADR 0003 (barter offset), ADR 0004 (assistant operations), ADR 0016 Decision 9 (`categories.is_payroll`, `finance.payroll_titles`, `PAYROLL_READ`), ADR 0017 (`payroll_summary:read`, payroll titles).
**Topic docs (rules linked, not copied):** `backend/crates/finance/docs/categories-and-report.md`, `titles-and-settlements.md`, `accounts-and-transactions.md`.

## Context

The user wants, for each company, a report that shows the sócios how the company's expenses are going (spec, "The request"). `finance` already has the figures: payables, their installments and settlements, and manual `Out` transactions, all per company. The closest read today is the category report, which has no comparison, no personnel rule and no suppliers.

Facts from the code (`build/first-round` @ a22c9210) that shape the design:

1. **The category report** (`CategoryRepository::report`) gives, per category:
   - `due`: the installments due in the period;
   - `done`: the settlements in the period (`amount + interest − discount`) plus the manual transactions in the period.
   - The settlement subquery does **not** filter on `settlements.kind`, so **barter offsets (`Offset`) already count as done**.
   - It lists only categories that are not removed (`c.deleted_at IS NULL`).
2. **Transactions.** A settlement creates one `Out` transaction (origin `Settlement`), whose `category_id` column stays `NULL`. The transaction list resolves the title's category, so `GET /transactions?category_id=` **does** find settlement transactions (`accounts-and-transactions.md`). An offset creates **no** transaction (ADR 0003).
3. **Indexes that exist:**
   - `settlements (company_id, settled_on)`;
   - `transactions (company_id, occurred_on)`;
   - `titles (company_id, kind)`;
   - `installments (due_on)` (installments have no `company_id`; their key is `(title_id, number)`).
4. **System categories** are marked by `categories.system_key`, which includes `grain_purchase` and `withheld_tax`. A rename does not change the key.
5. **Payee.** `titles.partner_id` is `NOT NULL` today; #73 makes it optional on another branch. A manual transaction has only a `description`, so it has **no payee field**.
6. **Payroll titles** have a single definition (ADR 0016 Decision 9, ADR 0017): `origin = 'employee_payment' OR category.is_payroll`, in the view `finance.payroll_titles`. `is_payroll` and the view arrive with ADR 0016 S1 (`build/be-attachments-s1`, not merged yet). `payroll_summary:read` is exported by the `payroll` crate (ADR 0017, not built yet).

## Decision 1: one new read, not the category report extended

`GET /finance/reports/expenses?from=&to=` is a new route and a new use case, `ExpenseReportUseCase`, in `finance`.

- The category report keeps its contract and its consumers (screen, assistant). The new read differs in ways that would break it if added there:
  - comparisons;
  - removed categories;
  - payroll moved to one line;
  - two categories moved out of the total;
  - suppliers;
  - visibility by permission.
- **Shared code.** The SQL that sums `due` and `paid` is one repository method, `ExpenseReportRepository::sums`, over three date ranges at once (Decision 7). The category report is not changed.

## Decision 2: the API contract

```
GET /finance/reports/expenses?from=yyyy-MM-dd&to=yyyy-MM-dd
200 { data: ExpenseReport }
```

Both `from` and `to` are required.

| Check | Answer |
|---|---|
| `to < from` | 422 `invalid` on `to`, "A data final não pode ser antes da inicial." |
| more than 366 days, counting both ends | 422 `invalid` on `to`, "Escolha um período de até um ano." |
| a malformed date | 400 `bad_request` (the kernel's) |
| no `finance_report:read` and not the owner | 403 |

No parameter names a company or another record. The company is the `Actor`'s, so AC-2 cannot be broken through the request.

```
ExpenseReport = {
  period:      { from, to },
  previous:    { from, to },                 // Decision 4
  year_before: { from, to },
  compared_until: date | null,               // [Q-9] set when the period includes today (Decision 4)
  total: { paid, due, previous_paid, year_before_paid, offset_paid },
  categories: [ { category_id, category_name, removed,
                  paid, due, previous_paid, year_before_paid, offset_paid } ],
  personnel:  { paid, due, previous_paid, year_before_paid, offset_paid } | null,   // [Q-3] Decision 5
  outside: {                                                                        // [Q-2] Decision 6
    grain_purchase: { paid, due, previous_paid, year_before_paid } | null,
    withheld_taxes: { paid, due, previous_paid, year_before_paid } | null
  },
  suppliers: {                                                                      // [Q-4][Q-7] Decision 8
    top:    [ { payee_id, payee_name, paid, previous_paid } ],
    none:   { paid, previous_paid } | null,
    others: { count, paid, previous_paid } | null
  } | null
}
```

**Amounts.** Every amount is in cents. The API sends **amounts only**: the frontend computes the shares, the R$ change and the percent (one decimal, "—" when the base is zero, AC-3). This keeps one rounding rule, the screen's.

**`total`** is the sum of `categories` plus `personnel` when `personnel` is not `null`. Without the personnel permission, `total` leaves personnel out, which is the "Total sem pessoal" of AC-9. `outside` is never in `total` [Q-2]. QA checks the identity `Σ categories + personnel = total` (AC-15).

**`categories` rows:**
- one row per **expense** category with any non-zero amount in the period or a comparison period (AC-6), removed categories included, with `removed: true`;
- ordered by `paid` descending, then name;
- they exclude the payroll amounts (Decision 5) and the two outside categories (Decision 6).

**Comparisons are on the headline basis only** [Q-1]: `previous_paid` and `year_before_paid`. `due` has no comparison, as the design draws.

**Design alignment.** Moldura's proposal is adopted, with these changes:
- `outside.*` and `suppliers` take the shapes above;
- `offset_paid` is per row (Decision 3);
- the supplier `kind` is dropped (fact 5: no typed names);
- `compared_until` is added, as the design proposes for Q-9.

## Decision 3: Pago, by settlement date, and barter offsets (AC-4, AC-16)

**Pago** in a range is:
- the settlements not removed of expense titles not removed, with `settled_on` in the range, as `amount + interest − discount`;
- plus the manual `Out` transactions not removed with an expense category and `occurred_on` in the range.

This is the category report's `done`.

**Offsets count as paid.** They already do in the category report (fact 1). Changing that would break AC-15. The grain or input given in a barter is how that payable was paid.
- **Visible part.** Each row and the total carry `offset_paid`, the part of `paid` that came from offsets. The screen shows "Inclui R$ {valor} pagos em grão ou insumo (permuta)." when it is not zero (design, open point 5).

**Drill-down of "Pago" (AC-16, design open point 2).** No new filter is needed. A settlement's transaction carries its title's category in the transaction list (fact 2). So the link `/financeiro/lancamentos?categoria={id}&sentido=saida&de=&ate=` (`transaction:read`) lists every payment behind the row's `paid`, **except offsets**, which have no transaction.
- When `offset_paid > 0`, the link's menu adds "Permutas não aparecem no extrato: R$ {valor}." That way the list's sum and the row's figure can be reconciled.
- Rejected: `settled_from`/`settled_to` on `GET /titles`. The title list shows title totals, not the amount settled in the period, so its sum would not match the row either. It is a new filter for a gap the offset note already explains. It can be added later if the PO asks.
- The **"Pessoal"** row links to `/financeiro/pagamentos-a-funcionarios` only with `employee_payment:read` (design). Its categories are not linked from the report, because a category link would mix payroll and non-payroll entries.

**Due** in a range is the installments of expense titles not removed with `due_on` in the range, paid or not (AC-5). That is the category report's `due`.

## Decision 4: the period, the comparisons and the cut for a period in progress (AC-13, AC-14) [Q-5][Q-9]

The server computes every date. The screen never does (design).

- **Previous period:**
  - when `from..to` is exactly a calendar month, quarter or year, the previous one of the same unit (October for November; Q3 for Q4);
  - otherwise, the same number of days ending the day before `from`.
- **Year before:** the same dates one year earlier. A 29 February maps to 28 February.
  - For a calendar year, `previous` equals `year_before`. Both are sent, and the screen draws one.
- **Period in progress [Q-9 (a)].** "Today" is Brasília's date. When `from ≤ today ≤ to`:
  - `compared_until = today`, and `n = today − from` in days;
  - `previous.to = previous.from + n`, and `year_before.to = year_before.from + n`, each kept within its own period, with the 29 February rule;
  - the current period itself is **not** cut: `paid` is what was paid so far, and `due` is the whole period, including what will fall due later (AC-5).
  - Otherwise `compared_until` is `null` and the comparisons are whole periods.
- **Limit: 366 days.** It allows a leap year. Each request reads at most three ranges of at most 366 days each, about three years of rows (Decision 7).

## Decision 5: personnel, one line, by permission (AC-8 to AC-10) [Q-3]

- **What is personnel:**
  - every amount, on both bases, of a **payroll title**, using the single definition (`finance.payroll_titles`: `origin = 'employee_payment' OR category.is_payroll`), whatever its category;
  - plus the manual `Out` transactions whose category `is_payroll`. The flag belongs to the category, so a salary paid as a manual transaction is still personnel. ADR 0017 defines payroll titles only; this ADR applies the same category flag to manual transactions, so personnel never leaks into a visible category row.
- **Funrural** is in a non-payroll category by ADR 0017's guard (`guide_category_payroll`), so it stays a normal category (AC-10). Nothing is needed here.
- **Who sees it:** the owner, `payroll_summary:read`, or `PAYROLL_READ` (`payroll:read`). For anyone else `personnel` is `null`, not zero (AC-9).
  - Payroll amounts are left out of `categories` for **every** caller. For a caller without the permission they are also out of `total`, which gives "Total sem pessoal".
- **Permission constant.** `finance` must not depend on the `payroll` crate. `shared_kernel::value_objects::permission` gains `PAYROLL_SUMMARY_READ = "payroll_summary:read"` next to ADR 0016's `PAYROLL_READ`. This is a shared-file delta. The `payroll` crate exports it, as ADR 0017 says.
  - Until the `payroll` crate is built, neither permission can be granted, so only the owner sees "Pessoal". This is accepted.
- **Residual: the hiding can be undone exactly (QA [Security] MED-1, user question [Q-10]).** By AC-15, `Σ` of the category report's expense categories (outside left out) minus this report's `total` is **exactly** "Pessoal". Anyone with `finance_report:read` can compute it, on the screen or through the assistant's `finance_category_report`. `title:read` also shows payroll titles one by one (ADR 0017's accepted residual). See Delta 1, D1-1.

## Decision 6: outside the total (AC-7) [Q-2]

- `outside.grain_purchase` is the amounts of the category whose `system_key = 'grain_purchase'`, and `outside.withheld_taxes` those of `system_key = 'withheld_tax'`, on both bases and with comparisons.
- They are not in `categories` or `total`.
- Each is `null` when all its amounts are zero. A farm usually has neither, so the block disappears.
- **The key decides, not the name.** A renamed system category stays outside. A user category named "Compra de grão" without the key is an ordinary category.
- If a grain purchase payable is also a payroll title (it cannot be today), personnel wins: Decision 5 runs first.

## Decision 7: the query, its cost, and indexes (for the DBA)

**Shape.** Three aggregate statements per request:
- **installments** (due), joined to titles;
- **settlements** (paid, offset_paid), joined to titles;
- **manual transactions** (paid).

Each scans one company, one range at a time (superseded by Delta 3, D3-3: no `min..max` scan). Each groups by `(range bucket, category_id, payroll flag, partner_id)` with `CASE` buckets for current, previous and year before. The suppliers come from the same grouped rows. The use case assembles the answer in Rust. Categories are read once, removed included, for names and `system_key`.

**Volumes.** For one company and three years: thousands to tens of thousands of installments and settlements, and fewer manual transactions [assumption; the DBA is measuring]. **Candidate** plans, not yet verified (Delta 2, D2-4):
- settlements: `settlements_company_idx (company_id, settled_on)`, then the title by its primary key;
- transactions: `transactions_company_idx (company_id, occurred_on)`;
- installments: there is no company column. The intended plan is `titles_company_idx (company_id, kind)`, then installments by the `(title_id, number)` primary key, filtered on `due_on`. The risk is in D2-4.

**Superseded by Delta 3** (the DBA measured): `installments.company_id` plus an index, custom plans, and one scan per range.

**Limits.** The 366-day cap bounds the scan. No pagination: the answer has at most one row per expense category plus 10 suppliers. The request timeout is the default 30 s. No cache.

## Decision 8: suppliers (AC-11, AC-12) [Q-4][Q-7]

- **Rows:**
  - `top` is the 10 largest payees by `paid` in the period, among the **non-payroll** titles of expense categories, outside categories excluded. Each row has `payee_id`, `payee_name` (`PartnerDirectory.names`; `null` for a purged partner) and `previous_paid`.
  - `none` ("Sem favorecido") is titles with no payee (#73, once merged) **plus manual transactions**. A transaction has no payee field (fact 5), so the "name typed" of AC-11 does not exist. Showing the free-text `description` as a supplier name was rejected: it is not a name. **PO to adjust AC-11's wording** (open question P-2).
  - `others` is the count and sum of the remaining payees.
- **Payroll payees never appear**, for any caller: payroll titles are left out before the ranking (AC-11).
- **Who sees it:** the owner or `title:read` in addition to `finance_report:read`. Otherwise `suppliers` is `null` (AC-12).
- **Year-before comparison:** not sent for suppliers. The design draws one comparison only.

## Decision 9: permissions, audit, assistant (AC-1, AC-18, AC-19) [Q-7]

| Part | Needs |
|---|---|
| the route | owner or `finance_report:read` (existing; no new permission) [Q-7] |
| `personnel` | + owner, `payroll_summary:read` or `payroll:read` [Q-3] |
| `suppliers` | + owner or `title:read` [Q-7] |

- **Audit (AC-19): confirmed.** `finance` records no `ActionPerformed` for reads; the category report records none either. The audit middleware turns every request into a `RequestHandled` record, this one included, as for any `GET` (`app/docs/middleware.md`). That is the request log, not a change record.
- **Assistant (AC-18).** operationId `finance_expense_report_get`, class `read`, label "Relatório de gastos", in `backend/assistant-operations.txt`, like `finance_category_report`.
  - Through an assistant connection the same rules apply with the connection's scope. `payroll:` is never granted to the assistant (ADR 0017), so `personnel` is filled only when the member's scope includes `payroll_summary:read`. `suppliers` needs `title:read` in the scope.
  - One company per read, the connection's active company.
  - The assistant never gets payroll payees, because no answer carries them.
- **Company kinds:** farm and grain merchant, the same route.

## Validation expectations

Backend tests (`finance` use case and HTTP):

- **AC-15 agreement:** on one fixture, for each expense category not removed and not moved, `paid` equals the category report's `done` and `due` equals its `due`. Then: `Σ categories + personnel = total`, and outside stays out.
- **Offsets:** a barter offset counts in `paid` and in `offset_paid` of its category and of the total.
- **Removed:** a removed category with amounts is listed with `removed: true`. Removed titles, settlements and transactions do not count.
- **Personnel:**
  - a payroll title in a non-payroll category goes to `personnel`, not to its category;
  - a manual transaction in an `is_payroll` category does the same;
  - `personnel` is `null` without the permission, and `total` then leaves it out;
  - the owner, `payroll_summary:read` and `payroll:read` each see it.
- **Outside:** by `system_key`, also after a rename; a same-named user category stays an ordinary category; `null` when zero.
- **Suppliers:** top 10 + `none` + `others`; payroll payees never appear; `null` without `title:read`.
- **Dates:**
  - a month gives the previous month, a quarter the previous quarter, a year the previous year (equal to `year_before`), and other dates the same length;
  - 29 February;
  - a period in progress gives `compared_until` and the cut comparisons, with Brasília's date at a UTC day boundary;
  - 366 days are allowed and 367 are refused;
  - `to < from` is refused.
- **Isolation:** a second company's records never count.
- **Assistant:** the operation is classified `read`; there is no `personnel` without `payroll_summary:read` in the scope.

QA [Security]: Decision 5 (residual P-1) and Decision 8.

## Slices

| Slice | Content | Owner | After |
|---|---|---|---|
| **R0** | DBA: Decision 7 (production counts, `EXPLAIN`) | Database Architect | this ADR |
| **R1** | the read, the kernel constant (shared file), `assistant-operations.txt`, OpenAPI | backend `finance` | the user's answers; ADR 0016 S1 merged (`is_payroll`, `finance.payroll_titles`) |
| **R2** | screen | frontend | design; the API sketch above (MSW now) |
| **R3** | print (spec slice 2) | frontend | R2 [Q-6] |
| **R4** | document indicators (spec slice 3) | backend + frontend | ADR 0016 built; a delta to this ADR |

The frontend can start on MSW with the sketch above. A change to the sketch after R2 starts is recorded as a versioned delta.

## User answers (2026-11-07)

All (a): Q-1 paid as the headline, with due as a column; Q-2 grain purchase and withheld taxes outside the total; Q-3 one "Pessoal" line by permission; Q-4 top 10 suppliers; Q-5 month, quarter, year or dates, with two comparisons; Q-6 browser print; Q-7 `finance_report:read`, with suppliers needing `title:read`; Q-8 one company, no group total; Q-9 the same days for a period in progress (`compared_until`); Q-10 accept the residual (D1-1); Q-11 accept short windows (D1-3). The `[Q-n]` marks in the text show where each answer applies.

## Consequences

- One new read with no new table, column or migration. Only the kernel constant is shared.
- The category report is unchanged, and AC-15 holds by construction for categories that are not removed or moved. A removed category's amounts appear only in the new report, because the old one hides removed categories.
- Payroll hiding here is consistent with ADR 0017's accepted residual. It is not a new protection (P-1).

## Open questions

- **Q-10, Q-11:** answered (a) on 2026-11-07 (Delta 1).
- **P-2 (PO):** AC-11's "manual transactions show by the name typed" has no source field. Manual transactions go to "Sem favorecido".
- **DBA (R0):** production counts per company and `EXPLAIN` for Decision 7.
- **Q-1 to Q-9 (user):** built on (a).

## Delta 1 (2026-11-07): QA [Security] review of e62c1ea8

Input: QA [Security] review, changes required (0 critical, 0 high, 3 medium, 4 low). Each item is folded below. Two items become user questions, Q-10 and Q-11. The API sketch changes only in `personnel` (D1-3) and in what `total` holds (D1-4).

**D1-1. Pessoal can be computed exactly; user question Q-10 (MED-1).** With AC-15, `Σ` of the category report's expense categories (outside left out) minus this report's `total` equals "Pessoal". So, for a member with `finance_report:read`, Decision 5's `null` hides nothing. The same holds through the assistant's `finance_category_report`.

> **Q-10. Quem vê o "Resumo por categoria" consegue calcular o total do Pessoal subtraindo os números dos dois relatórios. O que fazemos?**
> - **(a) Aceitar.** O "sem permissão" do relatório de gastos é só apresentação. Quem precisa de proteção real fica sem "Resumo por categoria" e sem "Contas a pagar", que já mostram as contas da folha (risco que você já aceitou na folha). **Recomendo esta**: não muda nenhum relatório existente.

- **Answered (a)** (user, 2026-11-07). The category report is unchanged, and the hiding in this report is presentation only.
- **Permissions screen text (PO, AC-9, spec @ e7b0955d)** for "Relatórios financeiros" (`finance_report`): "Inclui o Resumo por categoria e o Relatório de gastos, com os totais das categorias da folha (salários e encargos). O que cada funcionário recebe só aparece com a permissão Folha." It belongs to the frontend's permission catalogue.

**D1-2. The owner shortcut never widens an assistant connection (MED-2).**
- **The check** is `actor.has(PAYROLL_SUMMARY_READ) || actor.has(PAYROLL_READ)` on the `Actor` that `app` built. There is no separate `is_owner()` branch and no lookup of the member's role. `has` is already true for an owner, and for an assistant `app` has already narrowed the `Actor` (`app/docs/middleware.md`, assistant token step 7):
  - **`read` and `partners_titles` scopes:** never owner; the permissions are the member's ∩ the scope's, and an owner's are the scope's. `payroll_summary:read` **can** be in those scopes: ADR 0017 Decision 12 puts it in `READ_PERMISSIONS`, while the `payroll:` prefix goes to `NEVER_GRANTED`, so `payroll:read` never reaches the assistant. Today neither is in `assistant_scope.rs`; ADR 0017 P1 adds them. Until then, a `read`-scope connection gets `personnel: null`, an owner's included.
  - **`full` scope:** the member's permissions and owner flag, by the user's decision of 2026-10-28 (full access, HR included; ADR 0017 R-7). A `full`-scope owner sees "Pessoal", as on the screen.
- **Tests (app, real tokens):**
  - an owner over a `read`-scope connection whose scope lacks `payroll_summary:read` gets `personnel: null`;
  - the same owner with a scope that has it gets `personnel` filled;
  - a member with `payroll:read` only, over a `read` scope, gets `null`, because `payroll:` is never granted;
  - an owner over a `full` scope gets it filled.

**D1-3. Short windows, user question Q-11 (MED-3): answered (a), accepted.** A short range can isolate one salary payment for a `payroll_summary:read` holder. The user accepted it, as R-3 for the payroll totals. No minimum window and no `limited` field.

**D1-4. Without the permission, `total` leaves personnel out of every field (LOW-1).** For a caller without the personnel right, **every** `total` field excludes the payroll amounts: `paid`, `due`, `previous_paid`, `year_before_paid` and `offset_paid`. A barter offset on a payroll title, if one ever exists, is not left in `total.offset_paid`.

**D1-5. Removed and canceled payroll rows never fall into a visible category (LOW-2).**
- The payroll classification uses the title's `origin` **or** the category's `is_payroll`, whatever the title's status. A title from a canceled employee payment keeps `origin = 'employee_payment'`, so it stays payroll.
- Its settlements and installments count only while not removed, as for any title.
- A manual transaction in an `is_payroll` category that was removed counts nowhere: removed rows are filtered **before** classification.
- The flag is read as it is now. If the owner turns `is_payroll` off on a category, its past amounts move back to that category. That is the owner's act, and it is audited in `finance`.

**D1-6. One fixed order for every row (LOW-3, LOW-4).** The use case and the SQL apply the steps in this order:
1. drop removed rows;
2. take payroll out, to `personnel` or to nowhere when the caller lacks the right;
3. take the outside categories out (by `system_key`), so `outside` never holds a payroll amount;
4. only then build `categories`, `total`, and the supplier buckets `top`, `none` and `others`.

So no payroll payee or amount can reach `top`, `others` or `none`.

**Tests added to "Validation expectations"** (in addition to D1-2's):
- **D1-1:**
  - a test pins that `Σ category report − total = personnel` (documented behaviour);
- **D1-4:** without the right, `total.offset_paid` excludes an offset on a payroll title, and so do all other `total` fields.
- **D1-5:**
  - a canceled employee payment's title, with its settlement reversed, appears in no category;
  - a removed manual transaction in an `is_payroll` category counts nowhere;
  - a non-removed one counts in `personnel` only.
- **D1-6:**
  - a payroll title in the `grain_purchase` category counts in `personnel`, not in `outside`;
  - a payroll payee who is also a large supplier is ranked only on its non-payroll titles;
  - a payee with only payroll titles appears in no bucket.

## Delta 2 (2026-11-07): QA [Security] re-review lows and the DBA's text items

Inputs: QA [Security] approved Delta 1 @ 071eabee (0 medium, 3 low); the DBA's text items, which do not depend on the measurement in progress. The API sketch is unchanged.

**D2-1. A removed `is_payroll` category is still payroll (T1).** The classification of D1-5 reads `is_payroll` from the category row **whether or not the category is removed**. A manual `Out` transaction (not removed) in a removed `is_payroll` category counts in `personnel`, or nowhere for a caller without the right. It never counts in the removed category's visible row (Decision 2 lists removed categories by name). The same holds for titles in such a category.
- Test: a manual `Out` in an `is_payroll` category that is then removed appears in no `categories` row, neither as removed nor otherwise, and in `personnel` only for a caller with the right.

**D2-2. Without the right, no payroll amount is in any field (T2).** For a caller without the personnel right, no payroll title and no payroll transaction contributes to **any** field of the answer: `categories`, `total` (all fields), `outside`, or `suppliers` (`top`, `none`, `others`). The only way to recover "Pessoal" is the subtraction across two reports that Q-10 (a) accepts (D1-1).
- Test: one fixture with payroll titles, payroll manual transactions and an offset on a payroll title. For a caller without the right, every field of the answer equals the same fixture with those payroll rows deleted.

**D2-3. (T3) Withdrawn:** it applied only under Q-11 (b), and the user chose (a).

**D2-4. Index statements: candidates, not facts (DBA (i) to (iii)).**
- **(i)** Decision 7 now calls the index plans **candidates**. Whether the existing indexes serve the three statements is known only after the DBA's measurement (R0) on a production-sized copy. The "no new index in v1" recommendation stands only if that measurement confirms it.
- **(ii) Risk: `installments_due_idx (due_on)` is global.** It has no company column. If the planner picks it for `due_on BETWEEN …`, it reads **every company's** installments in those dates before joining to titles to filter the company. The cost then grows with the whole installation, not with the company. R0 checks the plan. If it shows this path, the options are a company column on installments or a composite index through titles, which is a DBA decision and an additive change.
- **(iii) Filters on `titles` in the installments statement:** `t.company_id = $1`, `t.deleted_at IS NULL`, `t.kind = 'payable'`, and the title's category being an **expense** category (`categories.kind = 'expense'`, joined by `t.category_id`, removed categories included). Payroll (`finance.payroll_titles`) and `system_key` are then used for the D1-6 classification, not as filters. The settlements statement uses the same title filters plus `s.deleted_at IS NULL`. The transactions statement uses `x.company_id`, `x.deleted_at IS NULL`, `x.direction = 'out'`, `x.origin = 'manual'`, and an expense category.

**D2-5. For the R1 code reviewer.** Delta 1 D1-2 relies on two things in the **built** code. The reviewer confirms both before approving R1:
- `app`'s assistant token step 7 (`app/docs/middleware.md`): `read`/`partners_titles` scopes are never owner and have the permissions ∩ the scope, and `full` has the member's permissions and owner flag;
- ADR 0017 Decision 12 in `assistant_scope.rs`: `payroll_summary:read` is in `READ_PERMISSIONS`, and `payroll:` is in `NEVER_GRANTED`.

If either differs, R1 stops and the Architect is told.

## Delta 3 (2026-11-07): the DBA's measurement (R0)

Input: the DBA's measurement R0 on a disposable cluster with a synthetic company at **twice the pessimistic volume**. It supersedes Decision 7's volume and plan statements and Delta 2's D2-4 candidates. The API sketch is unchanged.

**Measured (worst case):**
- **settlements:** 1.1 to 1.6 s with a custom plan, and **up to 7.6 s with a generic plan**. The primary-key joins to `titles` and `categories` dominate, not the date scan.
- **installments:** `installments_due_idx (due_on)` is global, and the plan **does** read every company's installments in the dates (D2-4 (ii) confirmed). It took 95 to 140 ms for a **small** company. With a company column and index it took 26 to 31 ms.
- **The whole report:** 2 to 3 s in the worst case. That is not "milliseconds", and Decision 7's wording is withdrawn.
- **A partial covering index on `titles` did not help.** It is not used.

**D3-1. `installments.company_id`, denormalized (decided).**
- **Schema** (`finance`):
  - `finance.titles` gains `UNIQUE (id, company_id)`;
  - `finance.installments` gains `company_id UUID`, `NOT NULL` after the backfill, with a composite foreign key `(title_id, company_id)` → `finance.titles (id, company_id)`, so an installment can never name another company than its title;
  - index `installments_company_due_idx (company_id, due_on)`.
- **Writes:** the one production `INSERT` into `finance.installments` (Delta 4, D4-1, as corrected) fills `company_id` from its title. The foreign key rejects a mismatch.
- **Owner:** the `finance` backend dev of slice **R1**, in R1's migration, reviewed by the DBA. `installments` is a `finance` table, so no other module is touched.
- **Order (expand, backfill, contract), across deploys:**
  1. **Expand** (migration, no table rewrite):
     - `ADD COLUMN company_id UUID NULL`;
     - `CREATE UNIQUE INDEX CONCURRENTLY` on `titles (id, company_id)`, then `ADD CONSTRAINT … UNIQUE USING INDEX`;
     - the composite foreign key `NOT VALID`.
     - `CONCURRENTLY` runs outside a transaction, so it is its own migration file.
  2. **Deploy the code** that writes `company_id` on every insert. From then on, new rows are filled.
  3. **Backfill** in batches by `title_id`: `UPDATE finance.installments i SET company_id = t.company_id FROM finance.titles t WHERE i.title_id = t.id AND i.company_id IS NULL`. It is idempotent and can be re-run.
  4. **Contract:**
     - `ADD CONSTRAINT installments_company_id_not_null CHECK (company_id IS NOT NULL) NOT VALID`, then `VALIDATE`, then `SET NOT NULL` (which uses the validated check, so there is no long lock), then drop the check;
     - `VALIDATE` the foreign key;
     - `CREATE INDEX CONCURRENTLY installments_company_due_idx`.
  5. `installments_due_idx` stays until the DBA confirms no other query needs it. Dropping it is a later, separate step.
- The report's slice R1 ships after step 4. The down path of each step is guarded, and the DBA owns the final migration text.
- **Purge and export:** unchanged. Installments still go with their titles.

**D3-2. Custom plans for the three statements.** The three report statements are run with `sqlx` `persistent(false)`, so Postgres plans each execution with its real parameters (company and dates). This avoids the generic plan that measured up to 7.6 s. They run three times per request at most, so there is no plan cache to keep.

**D3-3. Each range scans only its own window.** Instead of one scan over `min(from)..max(to)` bucketed by `CASE`, each statement runs **once per range**: current, previous and year before. That is at most 3 scans of at most 366 days each, with the same filters (D2-4 (iii)). When `previous` equals `year_before` (a calendar year), it runs once. The supplier ranking uses the current range's rows, and `previous_paid` for the top payees comes from the previous range's.

**D3-4. Timeout.** The default 30 s request timeout stays. The measured worst case, 2 to 3 s, is well inside it. No cache, no pagination.

**Tests (R1):**
- the repository fills `company_id` on every insert path;
- an installment with another company's id is refused by the foreign key;
- the backfill is idempotent;
- the report's figures are equal before and after D3-3, using one scan per range against the previous single scan on one fixture.

The DBA re-runs R0's measurement on the final R1 statements before merge.

## Delta 4 (2026-11-07): DBA review of Delta 3 (approved with adjustments)

This delta rules over D3-1 where they differ.

**D4-1. The writers (DBA M1; corrected in Delta 5, D5-2).** There is **one** production `INSERT` into `finance.installments`: `backend/crates/finance/src/infra/database/unit_of_work.rs:357`. It writes `company_id` from the title in the same statement. The other two places first listed (`queries.rs`, `app/src/adapters/finance_operation_directory.rs`) are inside `#[cfg(test)]` / `mod tests`, so they are fixtures, as are `finance` `tests.rs` and `export/tests/*`. All of them are updated.
- **Tests:** the production writer stores `company_id` equal to the title's.
- **Gate test:** a test greps the workspace sources, tests included, for `INSERT INTO finance.installments` and fails when the column list lacks `company_id`. After the contract step, `NOT NULL` is the database backstop.

**D4-2. The backfill is a job, not a migration (DBA M2).**
- It runs as a separate one-off job (`app` jobs, or a DevOps script reviewed by the DBA), **outside** any migration transaction.
- **Keyset by `title_id`**, in batches of 5,000 to 10,000 rows, **one transaction per batch**, with a pause between batches.
- It stops while WAL or replica lag is above the DBA's threshold, and resumes afterwards.
- Idempotent: `… WHERE i.company_id IS NULL`, so it can be stopped and re-run.
- **Gate before the contract:** `SELECT count(*) FROM finance.installments WHERE company_id IS NULL` is `0`.
- **Production row count before planning the run:** counting production needs the **user's authorization** (production is not read without it). DevOps asks through the Maestro.

**D4-3. Migration safety (DBA L1 to L3).**
- **L1.** Every DDL step sets `lock_timeout = '5s'`. The `CONCURRENTLY` steps are their own `-- no-transaction` migration files, and they are retried on a lock timeout.
- **L2.** Before each `CREATE … CONCURRENTLY`, a `DROP INDEX CONCURRENTLY IF EXISTS` of the same name removes an invalid leftover from an interrupted run. After the create, a gate checks `pg_index.indisvalid` for that index, and the next step does not run otherwise.
- **L3.** The composite foreign key states `ON DELETE NO ACTION` explicitly.
- **The contract step** (`SET NOT NULL`, `VALIDATE`) runs only when **no old instance** (code that inserts without `company_id`) is still running. DevOps confirms this at deploy.
- **`installments_due_idx` is dropped only after** the other `due_on` queries also filter by `company_id`, with a new measurement and the DBA's approval. Those queries are `category_repository.rs:273` (the category report), `queries.rs:248` and `title_repository.rs:30-34`. Until then it stays.

## Delta 5 (2026-11-07): R1 findings (backend dev)

**D5-1. D2-5 stop: the assistant scope has no payroll permissions yet. Decision: R1 goes on without them.**
- **Found in the code:**
  - `auth`'s `assistant_scope.rs` has neither `payroll_summary:read` in `READ_PERMISSIONS` nor `payroll:` in `NEVER_GRANTED`;
  - there is no `payroll` crate, and the permission does not exist in the backend.
  - So ADR 0017 Decision 12 is not built.
- **Decision:**
  - R1 keeps `actor.has(PAYROLL_SUMMARY_READ) || actor.has(PAYROLL_READ)` with the kernel constant.
  - Of D1-2's tests, R1 ships 1 (an owner over a `read` scope → `null`) and 4 (a `full`-scope owner → filled) with real tokens.
  - Test 3 (`payroll:read` only over `read` → `null`) is covered in `finance` with built `Actor`s (unit and HTTP), because `PAYROLL_READ` is in no catalogue yet, so no real token can carry it. Its real-token version moves to ADR 0017 P1 with test 2.
  - Test 2 (a scope that has `payroll_summary:read` → filled) moves to **ADR 0017 P1**, whose writer adds `payroll_summary:read` to `READ_PERMISSIONS` and `payroll:` to `NEVER_GRANTED` together with the `payroll` crate that exports the permission. Owner: the ADR 0017 P1 backend dev (`auth` `assistant_scope.rs`, a shared file through the Maestro).
- **Why R1 does not add it to `auth`:** a scope must not list a permission that no module exports. The catalogue and the `every_read_permission_is_in_an_assistant_scope_or_never_granted` test assume the reverse direction, and an orphan entry would be granted the day a module with that name appears, without review.
- **Effect today:** "Pessoal" reaches the assistant only on a `full` scope (the member's own rights). On the screen, only the owner sees it until P1 makes the permissions grantable (Decision 5). This is accepted and fail-closed.

**D5-2. D4-1 corrected.** The only production writer is `unit_of_work.rs:357`. The rest are test fixtures, which the gate test also covers. `app`'s adapter is not touched by R1, so the shared-file owner entry for `finance_operation_directory.rs` is no longer needed for #76.

**D5-3. Release decoupled from the backfill. Decision: filter installments through `titles.company_id` in R1.**
- With `i.company_id = $1`, old installments are invisible until the backfill and the contract run (D3-1 steps 3 and 4). The backfill needs the user's authorization for the production count (D4-2). So the route could not ship with R1 without a feature gate.
- **Decision:**
  - R1's due statement filters by the **join**, `t.company_id = $1`, with the title filters of D2-4 (iii).
  - R1 still ships the expand step and the writer, so new rows get `company_id`.
  - After the contract (D3-1 step 4), a small follow-up switches the statement to `i.company_id = $1` and uses `installments_company_due_idx`. The DBA re-measures and approves it.
  - No feature gate and no route switched off.
- **Why:**
  - The report's worst case is dominated by settlements (1.1 to 1.6 s with custom plans, D3-2). R0 measured the installments statement at 95 to 140 ms before the company index (small company). The DBA confirms the join path for the large synthetic company in the R1 re-measurement; it is expected well inside the 30 s budget.
  - The report ships with R1, and the backfill runs on its own schedule.
- **Rejected:** keeping `i.company_id` with a gate or a dark route. It ties a user-facing release to a production operation that waits on an authorization.
- **Test:** the due figures are equal with the join filter and, after the backfill, with `i.company_id`, on one fixture.


## Note 1 (2026-11-08): D3-1, the unique key on `titles (id, company_id)` already exists

**Source:** R1 backend dev, `inbox/reports/rebite-76-r1.md` (`build/be-expense-report` @ 2dfe4040, migrations at a5b1a008).
**Status:** accepted. It amends D3-1 step 1 and D4-3 L2 for this key only. The rest of D3-1 and Delta 4 is unchanged.

**Fact (checked at 2dfe4040).**
- `20261105130000_add_documents.up.sql:10` (ADR 0016) already adds `finance.titles` `titles_id_company_key UNIQUE (id, company_id)`.
- Its down migration drops that constraint (`:47`).
- D3-1 step 1 planned to build this key a second time: `CREATE UNIQUE INDEX CONCURRENTLY` plus `ADD CONSTRAINT … UNIQUE USING INDEX`. The two migration files that did this (20261107130100 and 20261107130200, WIP e68c2ecf only) failed every migrate with `2BP01 cannot drop index … constraint requires it`. They never reached a shared branch.

**Ruling.**
- **20261107130100 and 20261107130200 are removed, and their numbers are not reused.** Neither file ever ran anywhere else, so removing them is safe and no forward-fix migration is needed.
- **R1's expand step is now two migrations:**
  1. `20261107130000_add_installments_company_id`: `ADD COLUMN company_id UUID NULL`. Its down refuses to run once the column is `NOT NULL`.
  2. `20261107130300_add_installments_title_company_fkey`, with `lock_timeout = '5s'` (L1):
     - a gate raises an exception unless `titles_id_company_key` exists as a unique constraint with a valid index (`pg_index.indisvalid`), which stands in for L2's check for this key;
     - then it adds `installments_title_company_fkey (title_id, company_id) → finance.titles (id, company_id) ON DELETE NO ACTION NOT VALID` (L3);
     - its down drops only the foreign key.
- **D4-3 L2** (drop an invalid leftover, then check `indisvalid`) applies only to the `CONCURRENTLY` index that is still planned, `installments_company_due_idx`, in the contract step. No `CONCURRENTLY` file is left in R1.
- **Ownership of the key.** `titles_id_company_key` belongs to ADR 0016's migration. ADR 0020 depends on it and does not create it.
- **Rollback order.** Reverting 20261105130000 now needs 20261107130300's down first, because the foreign key depends on the key. The down sequence is reverse order anyway, so this holds by construction. `document_tests::the_migration_goes_down_and_up_again` reverts 130300 first and reapplies it, and it stays that way. The production rule stands: forward-fix only.
- **Deploy.** In any environment where 20261105130000 has run, the gate passes. If it has not run, the gate fails 130300 with a clear message instead of building a duplicate key.

**DBA:** Alicerce reviews 20261107130000, 20261107130300 and the removal of 130100/130200 on 2dfe4040, as R1's migration gate already requires.
