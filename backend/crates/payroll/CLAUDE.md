# Module: payroll

## Responsibility

Records each employer's payroll as the accountant (Contábil Gelamo) reports it, per company and competência, and derives management figures from it: totals, estimated charges, provisions, employer cost and allocation to cost centers. It never recalculates the payroll.

**Not this module's responsibility:** the employment record and the time clock (`staff`), the scheduled salary payable (#74, `staff` + `finance`), guides as payables (`finance`), talhões and plantios (`farming`).

The design is ADR 0017 (`docs/adr/0017-payroll-and-employer-charges.md`) with Amendments 1 to 5, which rule over the body. Read the decision the task touches there; the rules every task needs are below.

## Rules every task needs

- **Derive, don't store.** Totals, `valid_to`, RAT×FAP, the terceiros total, charges, divergence, provisions, cost, allocation and "pendente" are computed. The views `payroll.run_totals`, `payroll.run_version_totals`, `payroll.run_employee_totals`, `payroll.current_run_versions` and `payroll.provision_bases` are the derived reads.
- **Recorded facts are append-only.** Runs, versions, employee and rubric lines are never updated or deleted: a correction is version n+1 (a full snapshot), a reversal is a version with no lines. The triggers of `backend/docs/production-data.md` ("Payroll history guard") enforce it.
- **Effective-dated rates.** A charge profile version applies from `valid_from` until the next live version; a new vigência starts after the latest one; an unconfirmed version is corrected by supersession (same `valid_from`); a confirmed one never changes.
- **Company isolation.** Every table has `company_id`, and every in-schema reference is a composite FK `(company_id, x_id)`. References to other modules (`employee_id`, `partner_id`, `title_id`, `field_id`) are plain UUIDs read through ports.
- **Money** is integer cents capped at R$ 100 bilhões; rates are hundredths of a percent, the FAP ten-thousandths. Charges are computed in `i128` with one rounding at the end (`enterprise/services/charges.rs`).
- **Defaults are lazy.** `EnsurePayrollDefaultsUseCase` seeds, on a company's first payroll access, the profile by company kind, the farm's October/2026 rubrics and the "Administrativo" cost center, each only once (A3-S). The router layer calls it before every payroll handler.
- **Router.** `payroll::router(pool, Ports)` runs `EnsurePayrollDefaults` as a route layer before every handler, so `app` must mount it inside its auth and module (company kind) gates. Uploads: the PDF route takes up to 21 MB, the import 6 MB.
- **Purge.** `PurgeCompanyPayrollUseCase` (System only, the `CompanyPurged` subscriber) deletes `payroll/<company>/` files first, then every row through `authorize_purge`, once per event (`payroll.inbox`).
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
payroll:create  payroll:read  payroll:update  payroll_summary:read
```

`payroll:read` ("Folha") is ADR 0016's kernel constant `PAYROLL_READ`. Until ADR 0016 S0a merges, `src/adr0016_stub.rs` defines it; at the merge, delete the stub and import the kernel constant. Every write needs `payroll:read` as well.

## Ports

| Port | Methods | `app` implements it with |
|---|---|---|
| `CompanyDirectory` | `kind(company_id)` | `party` company kind |
| `EmployeeDirectory` | `find_many(company_id, ids)`, `all(company_id)` → id, partner id, registered, job title, admission, termination (not removed); `count_with_cost_center` (0 until P8) | `staff` employee query |
| `PartnerDirectory` | `find_by_documents(company_id, cpfs)` → id, document, name | `party` partners |
| `FarmingDirectory` | `find_field(company_id, field_id)` → id, name | `farming` fields |
| `FileStorage` | the kernel's storage, keys `payroll/<company_id>/<document_id>` | `app`'s storage |

## Topics

| File | What it covers | Read it when |
|---|---|---|
| `docs/import-template.md` | the CSV template, detection, limits, mapping and problems | changing the import |

## Pending (do not implement until defined)

1. The DCTFWeb/DARF and FGTS Digital revenue codes: seeded empty until the PO brings the October/2026 guide composition (A3-S).
2. The farm's code for the 13th advance (A5-1).
