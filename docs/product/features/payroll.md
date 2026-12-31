# Payroll and employer charges per company (folha e encargos)

**Status:** ready for the Architect's schema proposal (the user's brief is canonical; Q-1..Q-7 answered 2026-11-05) · **Backlog:** to be numbered by the Maestro · **Modules:** a new payroll area (placement is the Architect's call; it links to the existing person/partner model of [employees](employees.md)), `finance` (guides as payables, categories), `audit`, `data_export`, `app` (permissions); the assistant ([mcp-assistant](mcp-assistant.md)) reads only · **Company kinds:** `Farm` and `GrainMerchant`

Source: the user's brief of 2026-11-05 (`inbox/specs/user-payroll-spec-2026-11-05.md`) and its decisions in `docs/delivery/decisions.md` ("2026-11-05 - Payroll and employer charges per company"). Overlap with backlog #74: [employees](employees.md) and [employee-pay](employee-pay.md) on `build/po-finance-employees`. Related: [document-attachments](document-attachments.md) (the accountant's PDF and the guides' files), [drying-cost](drying-cost.md) is kept (the ADR 0007 removal was REVOKED by the user on 2026-11-26, R6; confirmed 2026-11-27, Phase 0 review); its slice 3 (the dryer staff's share of the salaries) reads employee pay (#37), and whether it should read payroll instead is for the Architect, not decided here.

## Problem

- The group has two employers with very different charge rules: the **farm**, whose employer is the farm's owner (individual rural producer, FPAS 604): no employer INSS (20%) and no RAT on payroll, because Funrural is paid on crop sales; on payroll only "terceiros" at 2.7% (salario-educacao 2.5% + INCRA 0.2%) and FGTS 8%. The **grain merchant**, a company under Lucro Real: employer INSS 20%, RAT x FAP (rate by CNAE), terceiros by FPAS (expected FPAS 515, about 5.8%) and FGTS 8%.
- Payroll is **calculated by the external accountant**. The system must **not recalculate** it: it records the accountant's numbers and turns them into management information: the real cost per employee, the cost per cost center (talhao, machine, silo, administrative), provisions, and reconciliation against the tax guides actually paid.
- Not to be confused with the Funrural that the grain merchant withholds when buying from individual producers (the producer's tax, out of scope here).

## Goals

- Record each month's payroll run as the accountant reports it, with history, per company.
- Estimate the employer charges from an effective-dated profile and compare them with the guides actually paid (the guide prevails).
- Accrue vacation and 13th provisions per employee and consume them when paid.
- Show employer cost per employee and per cost center, feeding the existing cost-per-talhao / cost-per-machine reports.
- Keep individual salaries visible only to the owner and a dedicated "Folha" permission.

## Principles (from the brief, binding)

- **Derive, don't store:** totals, employer cost, estimated charges and divergence flags are computed, never stored columns.
- **Append-only payroll facts:** a correction is a new version of the run (or a reversal), never an in-place edit; the history stays.
- **Rates in effective-dated configuration** (valid_from / valid_to) per company, never hardcoded.
- **Satellite tables** for type-specific data; **tenant isolation** on every table.
- Employees link to the existing person/partner model, not to a parallel one.

## User stories

- As the farm's owner, I want to enter the accountant's October payroll and see it match the accountant's totals, so that I trust the figures.
- As the owner, I want the estimated charges next to the guides I actually paid, so that I see divergences over R$ 1,00.
- As the owner, I want the real cost of each employee (pay + charges + provisions), so that I know what a person costs.
- As the owner, I want the cost per talhao, machine and silo to include the people's cost, so that the cost reports are complete.
- As the owner, I want to compare farm and grain merchant side by side.
- As a clerk without the Folha permission, I want to see only totals per cost center, never individual salaries (for now the totals per cost center need Folha too: AC-22).

## Acceptance criteria

**1. Employer charge profile (effective-dated)**
- **AC-1.** Per company, a profile with: employer type (rural individual / company), tax regime, FPAS, employer INSS %, RAT %, FAP factor, terceiros % (with breakdown by entity), FGTS %, and whether employer INSS is replaced by a revenue-based contribution (Funrural for the farm). Each version has valid_from / valid_to; the one in effect on the competencia applies.
- **AC-2.** Seeded, editable, each flagged **"confirmar com contador"** until the accountant confirms. Farm: individual rural producer, FPAS 604, INSS 0%, RAT 0%, terceiros 2.7% (2.5 + 0.2), FGTS 8%, INSS replaced by Funrural. Grain merchant: Lucro Real, FPAS 515 (to confirm), INSS 20%, RAT and FAP (to confirm by CNAE), terceiros 5.8% (to confirm), FGTS 8%.
- **AC-3.** Changing a rate with a new valid_from does not alter past competencias (each run uses the profile in effect for its month).

**2. Rubric catalog (per company)**
- **AC-4.** Per company, each rubric has: code, description, nature (provento / desconto / informativa), and whether it is part of the INSS, FGTS and IRRF bases, plus a management category: salario, hora extra, DSR, ferias, 1/3 ferias, adiantamento, gratificacao, INSS empregado, outros. Codes are the accountant's, so the catalog is per company.
- **AC-5.** The farm's catalog is seeded with the October/2026 codes: 150 Horas extras 50%, 250 Reflexo extras DSR, 512 Gratificacao de funcao, 807 Vantagens ferias, 931 1/3 das ferias, 8781 Dias normais, 8783 Dias ferias, 812 INSS ferias, 821 INSS diferenca ferias, 937 Adiantamento de ferias, 998 INSS.

**3. Payroll run per company and month**
- **AC-6.** A run has: company, competencia, run type (mensal, ferias, 13o 1a parcela, 13o 2a parcela, rescisao, adiantamento), source (manual, imported file), and the accountant's PDF attached (the document-attachments feature).
- **AC-7.** Per employee in the run: position, base salary, hours per month, cost center, and rubric lines (rubric, reference quantity or hours, amount), plus the bases and values the accountant reports: INSS base, FGTS base, FGTS value, IRRF base.
- **AC-8.** Run totals (proventos, descontos, liquido) are derived and compared with the accountant's reported totals; a mismatch shows a warning (not a block).
- **AC-9.** A correction is a **new version** of the run (or a reversal); earlier versions stay visible to the permitted; reports use the latest version.

**4. Data entry**
- **AC-10.** Phase 1: a manual entry form, and CSV/Excel import with a documented template and column mapping; a bad row is reported with its line and reason and never half-imports a run. An `.xlsx` follows the CSV's template, limits and row errors; only its first visible sheet is read, and no formula or macro is run (user, 2026-12-29, FOL-C5).
- **AC-11.** Phase 2 (designed for, **not built**): import of the accountant's export layout and extraction from the PDF.

**5. Employer charges: estimated vs actual**
- **AC-12.** Estimated, derived from the run and the profile in effect: FGTS (per employee, then summed, because the accountant rounds per employee), employer INSS, RAT x FAP, terceiros. Nothing is stored as a column.
- **AC-13.** Actual: the guides (FGTS Digital, DCTFWeb/DARF previdenciario) are recorded as payables in `finance`, linked to company + competencia, with the guide attached.
- **AC-14.** Divergence is shown when estimated and actual differ by more than R$ 1,00; the **actual guide always prevails** for cost reporting.

**6. Provisions**
- **AC-15.** Each month and per employee: a vacation provision (1/12 + 1/3) and a 13th-salary provision (1/12), each plus the employer charges of the company's profile. The provision balance per employee is shown.
- **AC-16.** When vacation or 13th is paid (a run of that type), the payment consumes the provision.

**7. Employer cost and allocation**
- **AC-17.** Monthly employer cost per employee = proventos + actual employer charges (pro-rated by each employee's base) + provisions. Employee INSS and IRRF are **not** employer cost.
- **AC-18.** Allocation to cost centers (talhao, machine, silo, administrative): a default percentage split per employee, overridable per month; each split must sum to 100%. Phase 2 (not built): from work logs or machine hours.
- **AC-19.** The allocation feeds the existing cost-per-talhao / cost-per-machine reports.

**8. Reports**
- **AC-20.** Monthly summary per company: proventos, descontos, liquido, employer charges (estimated and actual), provisions, total employer cost, charges as % of payroll.
- **AC-21.** Cost per employee over time, cost per cost center, and a farm vs grain merchant side-by-side comparison.

**9. Permissions, LGPD, assistant**
- **AC-22.** Individual values are restricted to the owner and a dedicated "Folha" permission **[AC-33]**; everyone else sees only aggregated totals per cost center. For now the totals per cost center open only with `payroll:read` (the safe default while the owner's answer is open: question 5 of 2026-12-30): a center of one person gives that person's pay, and hiding it doesn't protect it, because the company's totals give it by subtraction.
- **AC-23.** The assistant reads aggregated figures (by company, competencia, cost center; the cost per cost center never reaches it: `mcp-assistant.md` AC-8c); individual salaries only for users with the Folha permission; it never writes payroll data.
- **AC-24.** Every change is recorded in the audit log (who, when, what; salary values are never in a log line).

**Brief acceptance criteria (fixture: the farm's real October/2026 run)**
- **AC-25.** Farm, competencia 10/2026, 5 employees: proventos **15.149,70**; descontos **1.952,49**; liquido **13.197,21**; INSS base 15.149,70; FGTS **1.211,94** (the sum of the per-employee values 296,66 + 312,58 + 58,52 + 191,60 + 352,58); terceiros **409,03** (2.7%, within a R$ 0,01 tolerance; the straight 2.7% is 409,04); employer INSS 0,00; RAT 0,00.
- **AC-26.** The same base under the grain merchant's profile yields INSS 20% (3.029,94 on 15.149,70) + RAT x FAP + terceiros 5.8% (about 878,68) + FGTS 8%, using the rates in effect (the RAT x FAP rate depends on the CNAE, to confirm).
- **AC-27.** Changing a rate with a new valid_from does not alter past competencias (as AC-3).
- **AC-28.** A guide recorded with a different value shows divergence, and the cost reports use the guide's value.
- **AC-29.** Paying vacation consumes the vacation provision.
- **AC-30.** A user without Folha cannot see individual salaries in the UI, the API, the exports or the assistant.
- **AC-31.** Tests cover: rate effective dating, derived totals, provision accrual and consumption, allocation summing to 100%, permissions.

## Overlap with #74 (scheduled salary, employee-pay)

#74 (`employees.md`, `employee-pay.md`, still on `build/po-finance-employees`) launches each month's "Salario" of a fixed-salary employee as a payable (`EmployeePayment`) and restricts the list to `employee_payment:read`. This spec records the accountant's payroll. They count the same salary from two angles; AC-32 to AC-34 settle how they meet: reconcile, never replace.

## Out of scope

- Calculating payroll, eSocial, generating guides, payslips.
- The Funrural withheld from grain purchases.
- PDF/OCR extraction and the accountant's file layout (phase 2); allocation from work logs or machine hours (phase 2).
- Paying employees from the payroll run (a run records; payments stay in `finance`).

## Open questions

None open. Q-1..Q-7 were **answered by the user on 2026-11-05** and are AC-32 to AC-39 below. Technical points are raised separately by the Architect.

## Answered questions (user, 2026-11-05)

- **AC-32 (was Q-1, #74 overlap: reconcile).** The payroll run **does not create or replace** salary payables; #74's scheduled salary stays as the forecast. For each employee and month the screen shows the difference between the accountant's net pay and the month's salary payable, with an **"Ajustar conta ao liquido"** action: it shows a **preview** (payable, current amount, new amount, difference) and changes the payable only **after the member confirms**; nothing is ever adjusted automatically, a payable already settled is not changed by it (a difference there stays flagged), and the change is audited. Rejected: the run replaces the launcher; ignoring.
- **AC-33 (was Q-2, permission).** "Folha" is a **new, separate permission** (the payroll shows rubrics, bases, advances, absences, vacations). It is not `employee_payment:read`; known consequence: `employee_payment:read` still shows the scheduled salary amount. Refines AC-22 and AC-30. Rejected: the same permission.
- **AC-34 (was Q-3, net pay).** The accountant's net pay is a **reference** shown next to what was paid; the difference is flagged; nothing is paid from the run (the only change of a payable is AC-32, with confirmation).
- **AC-35 (was Q-4, who records).** The owner and members with "Folha" record and correct payroll runs (new versions, AC-9).
- **AC-36 (was Q-5, retention).** Payroll data is kept while the company exists and is included in the company export (labor and social-security evidence); it is **never purged by a deadline**. The accountant's PDF follows the 5-year retention of [document-attachments](document-attachments.md) (AC-43).
- **AC-37 (was Q-6, allocation of a new employee).** A new employee's cost goes by the employee's registered area; with none, to "administrative". Either way the split is marked **"rateio pendente de revisao"** until a member with Folha confirms it; the marker is derived (a split not yet confirmed), shows in the reports as a warning, and does not block them. Refines AC-18.
- **AC-38 (was Q-7, rounding).** Estimated charges are shown to the cent on the total (FGTS stays per employee, AC-12); the **R$ 1,00 tolerance absorbs the accountant's truncation** (checked on Oct/2026: terceiros 409,04 computed vs 409,03 reported); the guide's value prevails (AC-14).
- **AC-39 (documents of payroll accounts).** Documents attached to accounts of the payroll category (guides, payslips) follow the Folha permission ([document-attachments](document-attachments.md) AC-48).

## Answered questions from the Architect's ADR 0017 (user, 2026-11-05: U-1..U-9 = 1a 2a 3a 4a 5b 6a 7b 8a 9a)

- **AC-40 (U-1, salary already paid).** When the accountant's net is **higher** than a salary payable already settled, the screen offers **"Lancar complemento"** (a new payable for the difference, after preview and confirmation, as AC-32); when it is **lower**, only a warning, nothing changes. Refines AC-32.
- **AC-41 (U-2, aggregates permission).** A new permission **"Custos de pessoal (totais)"** shows the aggregated figures (totals per cost center, company totals) without individual values; "Folha" (AC-33) shows individual values. Refines AC-22: members with neither see nothing; the assistant's aggregate reads (AC-23) follow this permission. For now it shows the company totals only: the totals per cost center follow AC-22.
- **AC-42 (U-3, DCTFWeb DARF).** The member **types the breakdown of the guide by revenue code** (reading it from the PDF comes later); without the breakdown, the guide is booked deducting the withheld employee INSS and IRRF, and marked **"guia sem discriminacao"**. The **Funrural part is not personnel cost**: it is a tax on the sale of production and goes to **its own category**, outside employer cost and outside the payroll reports. Refines AC-13 and AC-17.
- **AC-43 (U-4, accrual basis).** Employer cost is on an **accrual basis**: the monthly provisions (vacation, 13th) are the cost, and the payments of vacation and 13th **consume the provision** and are not counted again as cost. Replaces the brief's formula of AC-17 (proventos + charges + provisions), which would count vacation and 13th twice.
- **AC-44 (U-5, provision base).** The provision base is **salary + the average of variable pay** (overtime, DSR reflex, bonuses) over the **last 12 months**, or the months available while fewer than 12 exist in the system (legal basis; e.g. the 48 h of overtime in Oct/2026 enter the average). Refines AC-15. Rejected: base salary only.
- **AC-45 (U-6, opening balances).** Opening provision balances can be entered per employee (from the accountant: vacation due and proportional, proportional 13th) at the start of use, audited.
- **AC-46 (U-7, "area cadastrada").** The employee record has a new field **"Area cadastrada"** (a cost center of the registered list, AC-48). When empty, the employee's cost goes to **Administrativo** and is marked **"rateio pendente de revisao"** (AC-37); the payroll file's own placement (CC 1 / Depto 1 / Filial 1 for everyone) is **not** used. Refines AC-37. Rejected: the payroll placement.
- **AC-47 (U-9, talhao share to the planting).** A talhao's share of salaries goes to the **planting (plantio) of the season covering the month**; if two seasons cover the month, the share is **split equally**; a talhao without a planting appears **only in the cost-center report** and not in the cost per saca. This feeds [fields](fields.md) F11 (amended: salaries shared among talhoes through this allocation).
- **AC-48 (U-8, cost-center list).** Cost centers are a **registered list per company with a type** (machine, silo, talhao, administrative), not free text per entry, ready to link to a future machines register; allocation lines (AC-18) pick from it; a center used in any allocation is deactivated, not deleted.
