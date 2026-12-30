# Module: payroll

## Responsibility

Records each employer's payroll as the accountant (Contábil Exemplo) reports it, per company and competência, and derives management figures from it: totals, estimated charges, provisions, employer cost and allocation to cost centers. It never recalculates the payroll.

**Not this module's responsibility:** the employment record and the time clock (`staff`), the scheduled salary payable (#74, `staff` + `finance`), guides as payables (`finance`), talhões and plantios (`farming`).

The design is ADR 0017 (`docs/adr/0017-payroll-and-employer-charges.md`) with Amendments 1 to 5, which rule over the body. Read the decision the task touches there; the rules every task needs are below.

## Rules every task needs

- **Derive, don't store.** Totals, `valid_to`, RAT×FAP, the terceiros total, charges, divergence, provisions, cost, allocation and "pendente" are computed. The views `payroll.run_totals`, `payroll.run_version_totals`, `payroll.run_employee_totals`, `payroll.current_run_versions` and `payroll.provision_bases` are the derived reads.
- **Recorded facts are append-only.** Runs, versions, employee and rubric lines are never updated or deleted: a correction is version n+1 (a full snapshot), a reversal is a version with no lines. The triggers of `backend/docs/production-data.md` ("Payroll history guard") enforce it.
- **Effective-dated rates.** A charge profile version applies from `valid_from` until the next live version; a new vigência starts after the latest one; an unconfirmed version is corrected by supersession (same `valid_from`); a confirmed one never changes.
- **Company isolation.** Every table has `company_id`, and every in-schema reference is a composite FK `(company_id, x_id)`. References to other modules (`employee_id`, `partner_id`, `title_id`, `field_id`) are plain UUIDs read through ports.
- **Money** is integer cents capped at R$ 100 bilhões; rates are hundredths of a percent, the FAP ten-thousandths. Charges are computed in `i128` with one rounding at the end (`enterprise/services/charges.rs`).
- **Defaults are lazy.** `EnsurePayrollDefaultsUseCase` seeds, on a company's first payroll access, the profile by company kind, the farm's October/2026 rubrics and the "Administrativo" cost center, each only once (A3-S). The router layer calls it before every payroll handler.
- **Router.** `payroll::router(pool, Ports)` runs `EnsurePayrollDefaults` as a route layer before every handler, so `app` must mount it inside its auth and module (company kind) gates. Uploads: the PDF route takes up to 21 MB, the import 6 MB. `router_with_uploads(pool, Ports, StagedUploads)` is the same router with the PDF also sent in parts (ADR 0029, `docs/run-documents.md`); with `router`, an `upload_id` answers 404.
- **Purge.** `PurgeCompanyPayrollUseCase` (System only, the `CompanyPurged` subscriber) deletes `payroll/<company>/` files first, then every row through `authorize_purge`, once per event (`payroll.inbox`).
- **Accountant's PDF file** is stored before its rows. Until the commit is known it is guarded (`usecases/document/unsaved.rs`): after an error or an interrupted request, it is deleted only when `DocumentRepository::is_saved`, under the run's lock, finds no document. A document found is a success; when that can't be read, the file stays, a warning is logged and the error is answered.
- **Accountant's PDF date** (`document_date`, the start of its 5-year retention) is bounded to the run's competência through today (Brasília); it defaults to the competência's last day, or today if earlier.
- **`superseded_by`** on `charge_profiles` is the **replacement profile's id**, not a user; the user who superseded is that replacement's `created_by`. `confirmed_by` is a user id.
- **Audit.** Every write records `payroll.<entity>.<action>`; amounts, job titles, labels and reasons are personal fields with `read_permission payroll:read`, and partners are the subjects.

## Glossary

| Business term (pt-BR) | Code name |
|---|---|
| Folha (de pagamento) | `Run`, `RunVersion` |
| Competência | `Competence` |
| Perfil de encargos | `ChargeProfile` |
| Terceiros | `ThirdPartyRate` |
| Rubrica | `Rubric` |
| Centro de custo | `CostCenter` |
| Saldo inicial de provisão | `ProvisionOpening` |

## This module's permissions

```
payroll:create  payroll:read  payroll:update  payroll_guide:manage  payroll_summary:read
```

`payroll:read` ("Folha") and `payroll_summary:read` are ADR 0016's kernel constants `PAYROLL_READ` and `PAYROLL_SUMMARY_READ`. Every write needs `payroll:read` as well. Linking finance titles to a guide also needs `title:read` (no title oracle). `payroll_guide:manage` (FOL F13, only an owner grants it) is the accountant's: he records, edits and removes guides, lists and registers revenue codes and reads the month's charges (never `fgts_by_employee`), with no other access; without `title:read` and `payroll:read` together he links only the bills `GET /payroll/guides/payables` offers him, those of a payee with a CNPJ, and any other id answers 404. The salary due date (`enterprise/services/calendar.rs`) is the 5th business day from `shared_kernel::calendar`, Monday to Saturday without national holidays, as #74.

## Ports

| Port | Methods | `app` implements it with |
|---|---|---|
| `CompanyDirectory` | `kind(company_id)` | `party` company kind |
| `EmployeeDirectory` | `find_many(company_id, ids)`, `all(company_id)` → id, partner id, registered, job title, admission, termination (not removed); the sector (`cost_center_id`); `count_with_cost_center` | `staff` employee query |
| `PartnerDirectory` | `find_by_documents(company_id, cpfs)` → id, document, name; `names(ids)`; `company_names(ids)`, only partners with a CNPJ | `party` partners |
| `FarmingDirectory` | `find_field(company_id, field_id)` → id, name | `farming` fields |
| `FinanceDirectory` | `titles_by_ids` (total, `is_payroll` category, payee, due date, removed); `employee_payments(partners, months)` (kind, reference month, amount, paid, canceled, adjustment origin); `unlinked_payroll_titles(partners, window)`; `payroll_payables(window)`, the bills a guide can be, never an employee's pay | `finance` titles and employee payments (partner ids, never staff ids) |
| `ClosedMonths` | `closed(company_id, months)`, which of these months are closed in the financeiro; asked inside the write's transaction | `finance` month closes, on connections of its own |
| `FileStorage` | the kernel's storage, keys `payroll/<company_id>/<document_id>` | `app`'s storage |
| `StagedUploads` | the kernel's staging area: `claim`, `settle`, `release` (passed to `router_with_uploads`) | `app`'s upload sessions (ADR 0029 S1-A) |

## Derived figures (P4)

- **Charges** (`GET /payroll/charges`, E1-2): groups `fgts` (every run), `social_security` (runs other than the 13th, `period = monthly` guides) and, in December, `social_security_thirteenth` (the `thirteenth_second` run, `period = thirteenth` guides; `period` is fixed at creation); estimate from the profile in effect; actual from the guides' lines by revenue-code component (FGTS Digital without lines counts its personnel title; a DCTFWeb without employer lines = Σ such personnel totals − the group's non-itemized employee INSS and IRRF, once per group, "sem discriminação"); divergence > R$ 1,00; the Funrural and other-tax titles never count.
- **Provisions**: accrual per monthly line = (base + 12-month variable average) × 4/36 and × 1/12, plus the profile's FGTS + INSS (0 with Funrural) + RAT×FAP + terceiros rates, half up; consumption = earnings of `vacation`/`vacation_third` and `thirteenth` rubrics in any run type (so the 13th 1st installment paid with vacation consumes the 13th); openings replace the earlier months of their own kind and are booked at their own `as_of`. The statement (E1-3) adds Consumo / Ajuste do consumo / Estorno do consumo rows from the version history; its rows always sum to the balance of current versions.
- **Employer cost** (accrual, A1-4): earnings − consumed + the prorated charges on that remainder + the month's provisions with charges; FGTS and previdenciário are the guide's when linked, else the estimate; allocated by the effective split (month → default → staff field → Administrativo pending), the last center taking the remainder.
- **Cost by sector** (FOL F14, `GET /payroll/reports/cost-centers?competence=`): the month's employer cost of each cost center, removed ones included. Only with `payroll:read` (the safe default while the owner's answer is open: question 5 of 2026-12-30). It names no employee; `single_person` marks a sector whose whole cost is one person's: it gives that person's pay. Hiding it from who has only `payroll_summary:read` doesn't protect it: the company's charges (`GET /payroll/charges`), the other sectors and other months give it by subtraction.
- **Changing a division** (`PUT /payroll/allocations/{employee_id}`): the list gives `allocation_id` (in effect in the month) and `default_allocation_id` (the default, also in a month with its own division); a `month` save sends the first back in `expected_allocation_id`, a `default` save the second (`null` included), and another one now answers 409 `allocation_changed`. Without the field nothing is checked and the last save wins: it is optional because an integration key can hold `payroll:create`. The bulk never checks: it needs its own check before it gets a screen. The employee's sector is not covered. In the audit the percentages show only with `payroll:read`; the records made before this rule show them to whoever reads the audit.
- **Sector in use:** a sector isn't removed while a current employee has it, in his record or in a division in effect now or later; who ended or was removed doesn't count. If his termination is undone, a default that still has the removed sector is pending from the month of the removal on. The check and the removal aren't one transaction with `staff`: a sector chosen at that moment can end up removed, and the cost goes to Administrativo, for review.
- **Allocation snapshot** (A4-3): recording a run of a month up to the current one writes a month allocation per employee without one (`employee_field` or `fallback`), `ON CONFLICT … DO NOTHING RETURNING`, shares only when inserted.
- **Reconciliation** (A4-2, A5): monthly vs `salary` payments of the month; `thirteenth_first` = the 13th run lines of Jan–Nov plus `thirteenth` lines paid with vacation/advance/monthly runs vs `thirteenth_salary` payments of Jan–Nov (both sources → `warn_only`); `thirteenth_second` vs December. `NetPayQuery` / `payroll::net_pay(pool, actor, partner, line, purpose)` is the read finance's P5 adjustment uses; it requires `payroll:read` from the actor. A monthly line with `thirteenth` lines has two purposes (E1-4): `salary` = net − 13th (key = the line id) and `thirteenth_first` (key = `thirteenth_first_key(line)`, a UUIDv5 in `PAYROLL_ADJUSTMENT_NAMESPACE`).

## Topics

| File | What it covers | Read it when |
|---|---|---|
| `docs/public-queries.md` | what other modules read through `app`: whether a sector exists, the cost of each talhão | changing or using `cost_center_exists` or `find_field_costs` |
| `docs/import-template.md` | the CSV and Excel template, detection, limits, mapping and problems | changing the import |
| `docs/run-documents.md` | the accountant's PDF: the single request, the file sent in parts, the same bytes twice | changing `POST /payroll/runs/{id}/documents` or its precheck |
| `docs/data-export.md` | the `folha/` files of the company export | changing a table or the export |
| `docs/period-close.md` | what a month closed in the financeiro (#129) locks here | recording or importing a run or a version, a guide, or an allocation of a past competência |

## Pending (do not implement until defined)

Both items wait on the accountant (user, 2026-11-27): the user asks; no code is guessed.

1. The DCTFWeb/DARF and FGTS Digital revenue codes: seeded empty until the PO brings the October/2026 guide composition (A3-S).
2. The farm's code for the 13th advance (A5-1).
