# ADR 0017: Payroll and employer charges per company (recorded from the accountant, never recalculated)

**Status:** **Accepted** (2026-11-05, user approval, `docs/delivery/decisions.md`). Amendments 1 to 5 apply and rule over the decisions they name, so implement from the decisions as amended. Proposed 2026-11-05 by the Software Architect (second instance); Database Architect review approved with conditions, all adopted in Amendment 3.
**Number:** 0017, assigned by the Maestro (0015 salary, 0016 document attachments, 0018 invoice import).
**Spec:** [payroll](../product/features/payroll.md) AC-1 to AC-31 (`build/po-payroll` `ff0fdcc1`). **User brief:** `inbox/specs/user-payroll-spec-2026-11-05.md`. **User decisions:** `docs/delivery/decisions.md`, "2026-11-05 — Payroll and employer charges per company", payroll Q1 to Q7.
**Overlaps:** ADR 0015 with Errata 1–5 (`build/arch-employee-salary`, backlog #74, in final review on `build/be-salary-s4`); ADR 0016 document attachments (`build/arch-attachments` `defd6a65`, Decision 9: the shared payroll interface `finance.categories.is_payroll`, `Title::is_payroll()`, view `finance.payroll_titles`, kernel constant `PAYROLL_READ`).
**Exploration report:** `inbox/reports/arch-payroll-exploration.md`.

## Context

- The accountant (Contábil Exemplo) calculates each employer's payroll. The system records the accountant's numbers per company and competência and derives management information from them: real cost per employee, cost per cost center, provisions, and reconciliation with the guides actually paid. It never recalculates the payroll.
- The two employers differ. The farm (rural individual producer, FPAS 604) pays terceiros 2.7% and FGTS 8%, with no employer INSS and no RAT. The grain merchant (Lucro Real, FPAS 515 to confirm) pays INSS 20%, RAT×FAP, terceiros about 5.8% and FGTS 8%.
- Binding principles from the brief:
  - Derive, don't store.
  - Recorded facts are append-only.
  - Rates are effective-dated per company.
  - Satellite tables hold kind-specific data.
  - Every table is isolated by company.
- What exists today (details and paths in the exploration report):
  - **Employees.** `staff.employees` holds the employment record and links to `party.partners` (type `employee`) through `partner_id`. Employees are already linked to the person/partner model, so no parallel entity is needed.
  - **#74, in final review.** `staff.employee_salaries` (the fixed salary terms), `staff.salary_launches` (the launcher's ledger), and `finance.employee_payments` (origin `scheduled_salary`) create a payable for each month's salary. The payable's amount is fixed (employee-pay AC-7, `title_total_fixed`). The only exception is the termination month (AC-31).
  - **Finance.** Titles, installments, settlements and categories exist (`finance.categories` with a unique `system_key`). Expenses can be linked to a talhão: `finance.titles.planting_id` and `finance.transactions.planting_id`, on manual payables and outgoing transactions only. `finance.withholding_taxes` models the Funrural withheld on grain purchases, which is out of scope here.
  - **Farming.** The talhão is `farming.fields`, and the costs are per plantio, `farming.plantings` (field × safra). Plantio cost reports exist: `GET /plantings/{id}/costs` and `GET /farming/reports/harvest`. They count applications plus finance expenses, and labor is explicitly excluded ("salaries aren't shared among talhões", `crates/farming/docs/costs-and-yield.md`, fields.md F11).
  - **Missing.** There is no machine entity and no cost-per-machine report. There is no cost center or allocation structure. Silos exist only in `drying`, which ADR 0007 deletes.
- Module rules (`backend/CLAUDE.md`):
  - A module depends only on `shared_kernel`.
  - Changes travel by events and reads go through ports.
  - Each module owns its schema, and there are no FKs or JOINs across modules.

## Decision 1: a new `payroll` module (crate `backend/crates/payroll`, schema `payroll`)

- `payroll` owns:
  - the charge profiles
  - the rubric catalog
  - runs, versions and lines
  - imports
  - the guide links
  - the cost centers and allocations
  - every derived figure (estimated charges, divergence, provisions, employer cost, allocation)
- `COMPANY_KINDS = [Farm, GrainMerchant]`.
- **Why not `staff`:**
  - `staff` holds the employment record, the time clock and #74's launcher.
  - Payroll is a large, separately permissioned (Folha), separately retained and separately exported body of accountant facts.
  - Putting it in `staff` would mix `payroll:read` checks into every staff table and make #74's crate, still in review, the owner of a second salary concept.
  - A new crate also allows parallel work without touching #74's files.
- **Rejected:**
  - Placing it in `staff`, for the reasons above.
  - Placing it in `finance`: finance records money owed and paid, not labor facts, and it "doesn't read staff".
- **Files:** the accountant's PDF and the import files are stored by `payroll` itself in `payroll.documents`, following the kernel pattern (`FileStorage` key `payroll/<company_id>/<file_id>`, `MediaPolicy`, upload middleware), as ADR 0016 Decision 9 requires (no cross-module FK). Guides are finance payables and carry their PDFs as finance documents (ADR 0016).
- **Links:**
  - Each payroll line references the `staff` employee record (`employee_id`) and the `party` partner (`partner_id`), as UUIDs without FKs.
  - Names and CPF are read through ports.
  - A rehire is a new staff record, so it gets new lines (as in ADR 0015).

### Ports (read-only, implemented in `app`)

| Port (in `payroll`) | Implemented over | Used for |
|---|---|---|
| `EmployeeDirectory` | `staff` public query | employees of the company (record id, partner id, kind, job title, admission, termination, removed); the importer's match by CPF goes partner → employee record active in the competência |
| `PartnerDirectory` | `party` | name and CPF for display, import matching, export |
| `FinanceDirectory` | `finance` | (a) titles by id: total, installments, settlements, category (guides); (b) employee payments by partner and reference month (#74 reconciliation); (c) categories with the payroll flag |
| `FarmingDirectory` | `farming` | fields (talhões) of the company; plantings of a field whose safra covers a month (allocation to plantio) |

Ports exposed by `payroll` (public queries, implemented in `app` for others):

- `planting_labor_costs(company_id, planting_ids)`: for `farming` (Decision 10).
- `payroll_net_pay(company_id, partner_id, competence)`: for `finance`'s adjust action (Decision 11).
- `export_company(company_id, with_individual: bool)`: for `data_export`.

## Decision 2: employer charge profile, effective-dated, with a terceiros breakdown

```sql
CREATE TABLE payroll.charge_profiles (           -- one row per version; never updated except supersession and confirmation
  id                    UUID PRIMARY KEY,
  company_id            UUID NOT NULL,
  valid_from            DATE NOT NULL CHECK (valid_from = date_trunc('month', valid_from)::date),
  employer_type         TEXT NOT NULL CHECK (employer_type IN ('rural_individual', 'company')),
  tax_regime            TEXT NOT NULL CHECK (tax_regime IN ('rural_individual', 'simples', 'lucro_presumido', 'lucro_real')),
  fpas                  TEXT NOT NULL CHECK (fpas ~ '^[0-9]{3}$'),
  employer_inss_rate    INT  NOT NULL CHECK (employer_inss_rate BETWEEN 0 AND 10000),   -- hundredths of a percent (20,00% = 2000), as finance.withholding_taxes.rate
  rat_rate              INT  NOT NULL CHECK (rat_rate BETWEEN 0 AND 10000),
  fap_factor            INT  NOT NULL CHECK (fap_factor BETWEEN 0 AND 20000),          -- ten-thousandths (1,0000 = 10000; legal range 0,5000–2,0000)
  fgts_rate             INT  NOT NULL CHECK (fgts_rate BETWEEN 0 AND 10000),
  fgts_rounding         TEXT NOT NULL CHECK (fgts_rounding IN ('truncate', 'half_up')),  -- per employee (Decision 6)
  inss_substitution     TEXT CHECK (inss_substitution IN ('funrural')),                 -- NULL: employer INSS on payroll
  pending_confirmation  BOOLEAN NOT NULL,                                               -- "confirmar com contador"
  confirmed_at          TIMESTAMPTZ,
  confirmed_by          UUID,
  notes                 TEXT,
  created_by            UUID NOT NULL,
  created_at            TIMESTAMPTZ NOT NULL,
  superseded_at         TIMESTAMPTZ,                                                    -- a corrected version (same valid_from) replaced it
  superseded_by         UUID,
  CONSTRAINT charge_profiles_confirm_check CHECK ((confirmed_at IS NULL) = (confirmed_by IS NULL) AND (pending_confirmation = (confirmed_at IS NULL))),
  CONSTRAINT charge_profiles_substitution_check CHECK (inss_substitution IS NULL OR employer_inss_rate = 0)
);
CREATE UNIQUE INDEX charge_profiles_month_key ON payroll.charge_profiles (company_id, valid_from) WHERE superseded_at IS NULL;

CREATE TABLE payroll.charge_profile_third_parties (   -- terceiros breakdown; terceiros % = the sum (derived)
  profile_id UUID NOT NULL REFERENCES payroll.charge_profiles (id),
  company_id UUID NOT NULL,
  entity     TEXT NOT NULL CHECK (entity IN ('salario_educacao', 'incra', 'senai', 'sesi', 'senac', 'sesc', 'sebrae',
                                             'senar', 'sest', 'senat', 'dpc', 'fundo_aeroviario', 'other')),
  rate       INT  NOT NULL CHECK (rate BETWEEN 0 AND 10000),
  PRIMARY KEY (profile_id, entity)
);
```

- **`valid_to` is derived**, never stored. It is the next version's `valid_from` minus one day (`lead()` in the query). This makes overlaps impossible without an exclusion constraint. The API still returns `valid_from` and `valid_to`, as the brief asks.
- **The profile in effect for competência M** is the latest non-superseded version with `valid_from <= M`. A run with no profile in effect shows the estimate as "Sem perfil de encargos para mm/aaaa" and is not blocked.
- **Changing a rate from a month on** creates a new version. Past competências keep reading their own version, which covers AC-3 and AC-27.
- **Correcting a version that was wrong from its start** (same `valid_from`) supersedes it. The old row keeps `superseded_*`, so history stays and the audit shows both.
- **Confirming with the accountant** sets `confirmed_*`. That is the only in-place change besides supersession, and it is audited.
- **Seed** (migration, per company, by kind; `pending_confirmation = true`, `valid_from = 2026-01-01`, adjustable):
  - Farm: `rural_individual`, FPAS 604, INSS 0, RAT 0, FAP 10000, terceiros `salario_educacao` 250 + `incra` 20, FGTS 800, `inss_substitution = 'funrural'`.
  - Grain merchant: `company`, `lucro_real`, FPAS 515, INSS 2000, RAT 0 and FAP 10000 (to confirm by CNAE; the screen shows "RAT/FAP a confirmar"), terceiros per FPAS 515 totalling 580 (salário-educação 250, INCRA 20, SENAC 100, SESC 150, SEBRAE 60), FGTS 800.
  - The seed is per company **kind**. The group's real companies are matched by kind, so a grain-merchant company that is in fact another employer type is edited by the owner. The Database Architect confirms whether the seed runs in the migration or in a "company created" subscriber. New companies need the profile too.

## Decision 3: rubric catalog per company

```sql
CREATE TABLE payroll.rubrics (
  id                  UUID PRIMARY KEY,
  company_id          UUID NOT NULL,
  code                TEXT NOT NULL CHECK (code ~ '^[0-9A-Za-z.-]{1,12}$'),
  description         TEXT NOT NULL,
  nature              TEXT NOT NULL CHECK (nature IN ('earning', 'deduction', 'informative')),     -- provento / desconto / informativa
  in_inss_base        BOOLEAN NOT NULL,
  in_fgts_base        BOOLEAN NOT NULL,
  in_irrf_base        BOOLEAN NOT NULL,
  management_category TEXT NOT NULL CHECK (management_category IN (
      'salary', 'overtime', 'dsr', 'vacation', 'vacation_third', 'advance', 'bonus',
      'employee_inss', 'irrf', 'thirteenth', 'termination', 'other')),
  version             BIGINT NOT NULL CHECK (version > 0),
  created_at          TIMESTAMPTZ NOT NULL,
  deleted_at          TIMESTAMPTZ
);
CREATE UNIQUE INDEX rubrics_code_key ON payroll.rubrics (company_id, code) WHERE deleted_at IS NULL;
```

- **Categories added beyond the brief's list:** `irrf`, `thirteenth` and `termination`. Provisions need them: 13th is consumed by `thirteenth` (Decision 7), and IRRF must be kept out of employer cost. This is flagged in the report, and the PO confirms the labels.
- **A rubric is mutable reference data** (description, flags, category), with `version` and an audit record. Its **nature is copied onto each rubric line** (Decision 4), so editing a rubric never changes a past run's totals. Its management category is *not* copied: reclassifying a rubric reclassifies past reports on purpose, which is a derived view. The screen warns about this.
- **Seed for the farm** (AC-5): 8781 Dias normais (earning, salary), 8783 Dias férias (earning, vacation), 150 Horas extras 50% (earning, overtime), 250 Reflexo extras DSR (earning, dsr), 512 Gratificação de função (earning, bonus), 807 Vantagens férias (earning, vacation), 931 1/3 das férias (earning, vacation_third), 937 Adiantamento de férias (deduction, advance), 812 INSS férias, 821 INSS diferença férias and 998 INSS (deduction, employee_inss). The base flags follow the usual incidence and are `pending_confirmation` in the screen, because the accountant's PDF is the source.
- An import that finds an unknown code stops with "Rubrica 1234 não cadastrada" on that line. The screen offers "Cadastrar rubrica" and then a retry. Nothing is created silently.

## Decision 4: payroll runs, append-only versions, satellite lines

> **Amendment 1 applies:** A1-7 (no reported cost center on the line).

```sql
CREATE TABLE payroll.runs (                       -- identity of a run; immutable
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  competence  DATE NOT NULL CHECK (competence = date_trunc('month', competence)::date),
  run_type    TEXT NOT NULL CHECK (run_type IN ('monthly', 'vacation', 'thirteenth_first', 'thirteenth_second', 'termination', 'advance')),
  label       TEXT,                              -- distinguishes two runs of one type in a month (two rescisões); NULL for the usual one
  created_by  UUID NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL
);
CREATE UNIQUE INDEX runs_key ON payroll.runs (company_id, competence, run_type, coalesce(label, ''));

CREATE TABLE payroll.run_versions (               -- append-only
  id                  UUID PRIMARY KEY,
  company_id          UUID NOT NULL,
  run_id              UUID NOT NULL REFERENCES payroll.runs (id),
  number              INT  NOT NULL CHECK (number > 0),
  kind                TEXT NOT NULL CHECK (kind IN ('recorded', 'reversal')),   -- reversal: the run is void from this version on, no lines
  source              TEXT NOT NULL CHECK (source IN ('manual', 'file_import', 'accountant_layout', 'pdf_extraction')),  -- last two: phase 2
  import_id           UUID REFERENCES payroll.imports (id),
  reported_earnings   BIGINT,                    -- the accountant's totals (facts, cents); NULL on a reversal
  reported_deductions BIGINT,
  reported_net        BIGINT,
  document_id         UUID REFERENCES payroll.documents (id),   -- the accountant's PDF
  reason              TEXT,                      -- required from number 2 on
  created_by          UUID NOT NULL,
  created_at          TIMESTAMPTZ NOT NULL,
  CONSTRAINT run_versions_reported_check CHECK ((kind = 'reversal') = (reported_earnings IS NULL)
                                                AND (reported_earnings IS NULL) = (reported_deductions IS NULL)
                                                AND (reported_earnings IS NULL) = (reported_net IS NULL)),
  CONSTRAINT run_versions_reason_check CHECK (number = 1 OR reason IS NOT NULL),
  CONSTRAINT run_versions_import_check CHECK ((source = 'manual') = (import_id IS NULL)),
  UNIQUE (run_id, number)
);

CREATE TABLE payroll.run_employees (              -- append-only; one per employee per version
  id               UUID PRIMARY KEY,
  company_id       UUID NOT NULL,
  run_version_id   UUID NOT NULL REFERENCES payroll.run_versions (id),
  employee_id      UUID NOT NULL,                -- staff record, no FK
  partner_id       UUID NOT NULL,                -- party partner, no FK
  job_title        TEXT NOT NULL,                -- as reported (may differ from staff's)
  base_salary      BIGINT NOT NULL CHECK (base_salary >= 0),
  monthly_hours    INT    NOT NULL CHECK (monthly_hours > 0),     -- hundredths of an hour (220,00 = 22000)
  cost_center_id   UUID REFERENCES payroll.cost_centers (id),     -- as reported on the line ("lotação"); optional
  inss_base        BIGINT NOT NULL CHECK (inss_base >= 0),
  fgts_base        BIGINT NOT NULL CHECK (fgts_base >= 0),
  fgts_amount      BIGINT NOT NULL CHECK (fgts_amount >= 0),      -- the accountant's per-employee FGTS
  irrf_base        BIGINT NOT NULL CHECK (irrf_base >= 0),
  UNIQUE (run_version_id, employee_id)
);

CREATE TABLE payroll.run_rubric_lines (           -- append-only
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  run_employee_id UUID NOT NULL REFERENCES payroll.run_employees (id),
  rubric_id       UUID NOT NULL REFERENCES payroll.rubrics (id),
  nature          TEXT NOT NULL CHECK (nature IN ('earning', 'deduction', 'informative')),  -- copied from the rubric at entry
  reference       BIGINT,                       -- quantity/hours/days/% as printed, thousandths; NULL when none
  amount          BIGINT NOT NULL CHECK (amount >= 0),
  position        SMALLINT NOT NULL             -- order as printed
);
CREATE INDEX run_rubric_lines_employee_idx ON payroll.run_rubric_lines (run_employee_id);
CREATE INDEX run_employees_employee_idx ON payroll.run_employees (company_id, employee_id);
CREATE INDEX run_versions_run_idx ON payroll.run_versions (run_id, number DESC);
CREATE INDEX runs_company_idx ON payroll.runs (company_id, competence DESC);
```

- **The current version of a run is derived:** the highest `number`. A run whose current version is a `reversal` is void and counts for nothing in reports. "Corrigir" copies the current version into the form, and saving writes version n+1 with its full set of lines (a new snapshot, not a diff). Earlier versions stay readable with `payroll:read` (AC-9).
- **Append-only is enforced twice.** The repository has no update or delete path for these four tables. A trigger (`payroll.forbid_change()`) raises on `UPDATE`/`DELETE`, except inside the company purge, which sets `SET LOCAL payroll.purging = 'on'`. The Database Architect decides the trigger form.
- **Derived totals** (AC-8), in the `payroll.run_totals` view over the current version:
  - `earnings = Σ amount where nature = 'earning'`
  - `deductions = Σ deduction`
  - `net = earnings − deductions`
  - **Warning:** shown when any of the three differs from the reported value (to the cent: "Totais diferentes do contador: proventos R$ x calculado, R$ y informado"). A mismatch warns and never blocks saving.
- **Per employee:** proventos, descontos and líquido are derived the same way.
- The employee's line references its cost center as *reported*. Allocation is a separate decision (Decision 8).

## Decision 5: guides are finance payables linked to a company and competência

> **Amendment 1 applies:** A1-3 (guides by revenue code, the Funrural split, actual charges).

```sql
CREATE TABLE payroll.guides (                     -- a link, not the money: the amount is the finance title's
  id            UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  competence    DATE NOT NULL CHECK (competence = date_trunc('month', competence)::date),
  guide_kind    TEXT NOT NULL CHECK (guide_kind IN ('fgts_digital', 'dctfweb_darf', 'darf_irrf', 'other')),
  title_id      UUID NOT NULL,                   -- finance payable, no FK
  linked_by     UUID NOT NULL,
  linked_at     TIMESTAMPTZ NOT NULL,
  unlinked_at   TIMESTAMPTZ,
  unlinked_by   UUID,
  CONSTRAINT guides_unlink_check CHECK ((unlinked_at IS NULL) = (unlinked_by IS NULL))
);
CREATE UNIQUE INDEX guides_title_key ON payroll.guides (company_id, title_id) WHERE unlinked_at IS NULL;

CREATE TABLE payroll.guide_components (           -- optional breakdown copied from the guide's report (facts)
  guide_id   UUID NOT NULL REFERENCES payroll.guides (id),
  company_id UUID NOT NULL,
  component  TEXT NOT NULL CHECK (component IN ('employer_inss', 'rat', 'third_parties', 'employee_inss', 'irrf',
                                                'fgts', 'out_of_scope')),   -- out_of_scope: Funrural, retentions, others in the same DARF
  amount     BIGINT NOT NULL CHECK (amount >= 0),
  PRIMARY KEY (guide_id, component)
);
```

- **The guide is created in `finance`** as a manual payable (payee Receita Federal / Caixa), with the guide file attached as a finance document (ADR 0016) and a category with `is_payroll = true`. Linking a title whose category is not `is_payroll` answers 422 `guide_category_not_payroll` ("A guia precisa estar numa categoria de folha."), so the guide's documents follow `payroll:read` (ADR 0016 Decision 9). `payroll` only **links** it to a company and competência ("Vincular guia"), and later unlinks it if needed. There is no cross-module write, no finance schema change for the link, and no stored amount: the amount is the title's total, read through `FinanceDirectory`. A guide whose title was removed in finance shows "Guia removida no financeiro" and counts as zero.
- A convenience "Lançar guia" button on the payroll screen opens finance's payable form prefilled, then links the new title. That is frontend only.
- **Actual charges** per competência, derived:
  - FGTS actual = Σ `fgts_digital` guides.
  - Previdenciário actual: the DCTFWeb DARF also carries **employee INSS withheld** and, since 2025, **IRRF**. For the farm it can carry the **Funrural on its own sales** (S-1260), and for the grain merchant the **Funrural withheld from producers** (S-1250). Out of scope, but in the same DARF.
    - With components recorded: actual employer previdenciário = `employer_inss + rat + third_parties`.
    - Without components: actual employer previdenciário = guide total − Σ the run's `employee_inss` deductions − Σ `irrf` deductions (when the guide is `dctfweb_darf`), marked "Guia sem discriminação". **User decision U-3.**
  - Interest and fines paid on the guide (settlement fields) are not charges. The title's total is used, not the effective paid amount.
- **Divergence** (AC-14) = |estimated − actual| > R$ 1,00, per charge (FGTS, previdenciário), derived. **Cost reporting uses the actual guide when one is linked; otherwise the estimate, marked "estimado"** (AC-28).

## Decision 6: estimated charges (derived; `payroll.estimated_charges` query)

For competência M, the run's current version, and the profile P in effect in M:

| Figure | Formula |
|---|---|
| FGTS estimated | Σ over employees of `round_P(fgts_base_i × fgts_rate)`, where `round_P` is `fgts_rounding` per employee (AC-12) |
| Employer INSS | `round_half_up(Σ inss_base × employer_inss_rate)`, which is 0 with `inss_substitution` |
| RAT×FAP | `round_half_up(Σ inss_base × rat_rate × fap_factor / 10000)` |
| Terceiros | `round_half_up(Σ inss_base × Σ third_party rates)` |
| Charges % of payroll | `(estimated or actual charges) / earnings` |

- All arithmetic is in `i128` with rates as integers, and a single rounding at the end (user Q7: "to the cent on the total"; the R$ 1,00 tolerance absorbs the accountant's truncation). Overflow answers 422 `payroll_overflow`, as `planting_cost_overflow` does.
- **Which runs count** in M: every non-void run with competence M, all types. The 13th runs carry their own bases, which the accountant reports. A competência with a `thirteenth_second` run shows FGTS and INSS for it separately, because the guides (13th DCTFWeb) are separate. The screen groups by run type.
- **Fixture check (AC-25, AC-26):**
  - Farm terceiros: 15.149,70 × 2,70% = 409,0419 → **409,04** estimated vs **409,03** reported. Δ R$ 0,01 is inside the R$ 1,00 tolerance (user Q7).
  - Farm INSS and RAT are 0,00.
  - Grain-merchant profile on the same base: INSS **3.029,94**, terceiros 5,8% **878,68**, RAT×FAP = 15.149,70 × RAT × FAP (to confirm), FGTS = the same per-employee sum.
- **FGTS rounding.** The five reported FGTS values (296,66, 312,58, 58,52, 191,60 and 352,58; Σ **1.211,94**) imply bases of ≥ 3.708,25, 3.907,25, 731,50, 2.395,00 and 4.407,25 (Σ ≥ 15.149,25).
  - If the FGTS bases sum to the INSS base 15.149,70, the values are consistent with **truncation** per employee. Half-up would allow at most Σ 15.149,56.
  - So the seed is `fgts_rounding = 'truncate'`, flagged "confirmar com contador".
  - The fixture's per-employee bases must be typed from the accountant's PDF. QA does not have them in the brief: **risk R-2**.

## Decision 7: provisions (accrual and consumption, derived; `payroll.provisions` query)

> **Amendment 1 applies:** A1-5 (base + variable average) and A1-6 (opening balances).

- **Accrual** per employee per competência M in which he has a non-void `monthly` run line:
  - vacation = `base_salary / 12 × 4/3`, plus charges.
  - 13th = `base_salary / 12`, plus charges.
  - Charges = the profile's FGTS + employer INSS + RAT×FAP + terceiros rates applied to the provision. For the farm that is FGTS 8% + terceiros 2.7%.
  - The base is **the line's base salary** (user decision U-5: base vs base + variable averages).
  - Rounded half up per employee per month.
- **Consumption** happens in any run type, because the farm's October monthly run already pays vacation:
  - vacation = Σ earnings of rubrics `vacation` + `vacation_third`, plus the same charge rates.
  - 13th = Σ earnings of rubric `thirteenth`, plus charges.
  - `advance` deductions (937 Adiantamento de férias) don't consume anything, because the advance was the earlier payment. **Termination** consumes the remaining balances by its `vacation`, `vacation_third` and `thirteenth` rubrics.
- **Balance** per employee = Σ accrual − Σ consumption up to M, which can be negative (shown in red: "Pago além do provisionado"). Nothing is stored, and a corrected run changes the balance at once (AC-15, AC-16, AC-29).
- No opening balance: the balance starts at the first recorded competência. An opening-balance fact table, `payroll.provision_openings` (company, employee, kind, amount, as_of, created_by), is part of the phase-1 schema because a mid-year start (November 2026) would otherwise show every vacation paid in 2027 as a negative balance. **User decision U-6.**

## Decision 8: cost centers and allocation (defaults + monthly overrides)

> **Amendment 1 applies:** A1-7 (staff field, allocation order) and A1-8 (cost-center registry).

No cost center exists in the system. `payroll` introduces the minimal one, designed so it can later move to a shared `costing` module (backlog #51/#52) without a data change:

```sql
CREATE TABLE payroll.cost_centers (
  id         UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  kind       TEXT NOT NULL CHECK (kind IN ('field', 'machine', 'silo', 'administrative', 'other')),
  field_id   UUID,                                -- farming.fields id when kind = 'field', no FK
  name       TEXT NOT NULL,                       -- for field: copied at creation, refreshed through the port on display
  created_at TIMESTAMPTZ NOT NULL,
  deleted_at TIMESTAMPTZ,
  CONSTRAINT cost_centers_field_check CHECK ((kind = 'field') = (field_id IS NOT NULL))
);
CREATE UNIQUE INDEX cost_centers_name_key ON payroll.cost_centers (company_id, lower(name)) WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX cost_centers_field_key ON payroll.cost_centers (company_id, field_id) WHERE field_id IS NOT NULL AND deleted_at IS NULL;
-- seed per company: one 'administrative' ("Administrativo")

CREATE TABLE payroll.allocations (                -- append-only versions of a split
  id            UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  employee_id   UUID NOT NULL,
  scope         TEXT NOT NULL CHECK (scope IN ('default', 'month')),
  valid_from    DATE NOT NULL CHECK (valid_from = date_trunc('month', valid_from)::date),   -- 'month': the overridden competência
  origin        TEXT NOT NULL CHECK (origin IN ('user', 'auto_reported_cost_center', 'auto_administrative')),
  confirmed_at  TIMESTAMPTZ,                      -- NULL: "rateio pendente de revisão" (user Q6)
  confirmed_by  UUID,
  created_by    UUID NOT NULL,                    -- System for the auto ones
  created_at    TIMESTAMPTZ NOT NULL,
  superseded_at TIMESTAMPTZ,
  CONSTRAINT allocations_confirm_check CHECK ((confirmed_at IS NULL) = (confirmed_by IS NULL)),
  CONSTRAINT allocations_auto_check CHECK (origin = 'user' OR confirmed_at IS NULL OR confirmed_by IS NOT NULL)
);
CREATE UNIQUE INDEX allocations_key ON payroll.allocations (company_id, employee_id, scope, valid_from) WHERE superseded_at IS NULL;

CREATE TABLE payroll.allocation_shares (
  allocation_id  UUID NOT NULL REFERENCES payroll.allocations (id),
  company_id     UUID NOT NULL,
  cost_center_id UUID NOT NULL REFERENCES payroll.cost_centers (id),
  share          INT  NOT NULL CHECK (share BETWEEN 1 AND 10000),    -- hundredths of a percent
  PRIMARY KEY (allocation_id, cost_center_id)
);
-- Σ share = 10000 per allocation: domain rule + a DEFERRABLE constraint trigger (DBA)
```

- **The allocation in effect** for (employee, M) is the month override for M if one exists. Otherwise it is the latest default with `valid_from <= M`. Otherwise it is "não rateado", which the reports show as Administrativo, marked. This is derived.
- **User Q6, new employee.** The first time an employee appears on a recorded run without any default, the use case creates a default in the same transaction:
  - 100% to the line's reported cost center (`auto_reported_cost_center`), else 100% Administrativo (`auto_administrative`).
  - It is unconfirmed, so it shows "Rateio pendente de revisão" until the owner or a Folha holder confirms or replaces it.
  - **Interpretation flagged (U-7):** the system has no "registered area" of an employee. `staff.employees` has none, and `tasks.areas` are places for routines, not cost objects. This ADR reads "registered area" as the cost center reported on the accountant's line (lotação).
- **Sum to 100%** (AC-18, AC-31): enforced in the domain (`AllocationSplit::new`) and again in the DB at commit.
- **Allocated cost** = employer cost (Decision 9) × share, rounded half up per center. The last center absorbs the rounding remainder, so Σ equals the employee's cost to the cent. This is derived.
- **Machines and silos:**
  - There is no machine entity at all.
  - `drying.silos` is being deleted (ADR 0007).
  - So `machine` and `silo` cost centers are **named cost centers** with no reference ("Colheitadeira JD S680", "Silo 3"). When a machine registry exists, a `machine_id` column is added the same way as `field_id`. **User decision U-8.**
- **Phase 2 extension point:** `origin` gains `'work_log'` and `'machine_hours'`. A future `AllocationSource` trait computes month splits from apontamentos and writes `scope = 'month'` versions. Nothing else changes.

## Decision 9: employer cost per employee (derived; `payroll.employer_costs` query)

> **Amendment 1 applies:** A1-4 (accrual basis).

For employee i, competência M (user decision U-4 on the formula):

- `earnings_i`: Σ earnings of the non-void runs of M.
- `charges_i`, prorated by base:
  - FGTS: per-employee reported `fgts_amount`, scaled when an FGTS guide is linked (`guide × fgts_amount_i / Σ fgts_amount`, last employee absorbs the remainder).
  - Previdenciário: actual employer previdenciário (Decision 5) × `inss_base_i / Σ inss_base`, or the estimate when no guide is linked.
- `provisions_i`: the month's accrual (Decision 7).
- **Recommended (accrual, U-4a):** `cost_i = earnings_i − provision-consumed earnings_i + charges on the non-consumed part + provisions_i`. Paid vacation and 13th were already costed month by month through the provision, so they are not counted again.
- **Literal brief (U-4b):** `earnings_i + charges_i + provisions_i`, which counts vacation and 13th twice in the month they are paid.
- Employee INSS and IRRF are deductions and are never in the cost (AC-17).

## Decision 10: feeding the existing cost reports (talhão; machine is new)

- **Plantio cost.** `farming`'s `PlantingCostsUseCase` and `HarvestComparisonUseCase` gain a third component, `labor_total`, from a new port `PayrollLaborCosts::planting_labor_costs(company_id, planting_ids)`. `app` implements it over `payroll`'s public query. Then `total = applications_total + expenses_total + labor_total`. This is an additive response field, and the existing figures keep their formulas.
- **Talhão → plantio:** a `field` cost center's monthly allocated cost goes to that field's plantio whose safra (`inventory.harvests.starts_on..ends_on`, through `farming`) covers the competência. When two safras overlap (soja and safrinha), it is split equally. When none covers the month, it stays on the talhão and appears only in payroll's "custo por centro de custo" ("Sem plantio no mês"). **User decision U-9.**
- This **changes a confirmed farming rule** (fields.md F11: "salaries aren't shared among talhões"). The user's brief overrides it, and the PO updates fields.md and costs-and-yield.md. `labor_total` respects permissions: it is an aggregate (Decision 12), shown to whoever has `field_cost:read`.
- **Machine, silo, administrative:** no report exists. Payroll's own report "Custo por centro de custo" (`GET /payroll/reports/cost-centers`) is the cost-per-machine and cost-per-silo report in phase 1.
- **Double counting with finance:** labor paid through payables (#74 salaries, guides) never carries `planting_id` (generated titles can't), so `expenses_total` doesn't already include it. A manual payable for labor with a plantio would be double counted. This is documented in the screen help as a known limitation.

## Decision 11: relation with #74 (scheduled salary), as the user decided (Q1, Q3)

> **Amendment 1 applies:** A1-1 (the adjustment key and routes).

- **The two stay separate.** #74's launcher remains the **forecast** and the payable for each month's salary (ADR 0015 unchanged). The payroll run is the accountant's record. Neither replaces the other, and nothing changes automatically.
- **Reconciliation** (derived, `GET /payroll/runs/{id}/reconciliation`, `payroll:read`). For each employee of a `monthly` run of competência M:
  - The accountant's net for M is the per-employee net of that run.
  - It is compared with the Σ of `finance` employee payments of kind `salary`, `reference_month = M`, not canceled (`FinanceDirectory`). Under U-2 (ADR 0015 E1-M3), the salary due in November has reference October, so it reconciles with competência 10.
  - The difference is shown and flagged when it is non-zero. The net is a reference only (Q3).
- **"Ajustar conta ao líquido"** (Q1) acts on the gap between the accountant's net and the month's salary payable. #74 makes the payable's amount fixed (employee-pay AC-7, `title_total_fixed`; only the termination month is editable, AC-31), and the documented route is "cancel and record a manual payment". The action is that route made atomic, as **one new `finance` use case**. This is a finance rule addition, flagged:
  - `POST /employee-payments/{id}/replace-with-net` with `{ payroll_run_version_id }`. The preview is `GET` with the same parameter and writes nothing. The client never sends an amount: finance reads the net through a new port `PayrollNetPay::net_pay(company, partner, competence, run_version_id)` (read-only, allowed) and refuses with 409 `payroll_changed` if that version is no longer current.
  - **Unpaid payment (no settlements):** in one finance transaction, cancel the payment and its payable (as `CancelEmployeePaymentUseCase`), then register a new `EmployeePayment` with kind `salary`, the same reference month, due date, category and payee, amount = the net, and **new origin `payroll_adjustment`** with `origin_id` = the canceled payment's id. Migration: widen `employee_payments_origin_kind_check` to include `payroll_adjustment`. The `(company_id, origin_id)` unique index also makes the action idempotent: a second confirm answers 409 `already_adjusted`.
  - **Paid payment, net above the paid amount:** the same action offers **"Lançar complemento"**, a new payment of the difference (kind `salary`, origin `payroll_adjustment`, `origin_id` = the paid payment's id).
  - **Paid payment, net below:** only flagged ("Pago acima do líquido do contador"). Nothing is reversed (AC-16 style). **User decision U-1.**
  - **No payment for the month:** the action offers "Lançar salário pelo líquido" (a manual payment with origin `payroll_adjustment`, `origin_id` = the run version id).
  - **#74 ledger effect:** staff's ledger row stays `launched` and shows `payment_status: canceled` (E2-1). It is never relaunched (ADR 0015 Decision 2). No `staff` change, and no event is needed: finance writes only its own tables.
  - **Permissions:** `employee_payment:read` + `:create` + `:delete` (finance's own, because it cancels and registers) **and** `payroll:read` (to see the net). This is the same accepted convention exception as ADR 0015 Decision 7, in the other direction: finance checks `payroll`'s string through `app`'s catalog test. The owner passes all.
  - **Audit:** `finance.employee_payment.cancel` + `.register` as today (`/amount` personal, `read_permission employee_payment:read`, E2-2), plus one `finance.employee_payment.replace_with_net` linking both ids and the run version.
  - **Assistant:** `closed`, like the other employee-payment writes.

## Decision 12: permissions, LGPD, assistant (user Q2, Q4)

| Permission | Label (pt-BR) | Grants |
|---|---|---|
| `payroll:read` | "Folha" | individual values: runs and lines, rubric lines, bases, per-employee reconciliation, provisions and cost per employee, earlier versions, imports and their files, guide components; also the **documents of titles whose category is flagged payroll** (attachments AC-48, the definition agreed with the Maestro) |
| `payroll:create` | "Folha: lançar e corrigir" | record a run, a new version or a reversal, imports, link guides, create profile versions, rubrics, cost centers and allocations; **requires `payroll:read` as well** |
| `payroll:update` | (same checkbox) | edit a rubric or a cost center, confirm a pending allocation or profile, unlink a guide |
| `payroll_summary:read` | "Custos de pessoal (totais)" | aggregates only: per company and competência (totals, charges estimated and actual, provisions, employer cost), per cost center (for now `payroll:read`, A1-2), farm vs grain merchant comparison (**user decision U-2** on who sees aggregates) |

- **Where it is defined.** `PAYROLL_READ` is ADR 0016's kernel constant (`shared_kernel::value_objects::permission`). The **`payroll` crate exports it** in its `PERMISSIONS` (with `payroll:create`, `payroll:update` and `payroll_summary:read`), which makes it grantable, and checks it as `actor.has(PAYROLL_READ)` (the owner passes). Actions are fixed to CRUD (`permission.rs` `ACTIONS`), so the aggregate permission is a separate resource. Wiring: `app` `permission_catalog()` and its count test; `auth` `assistant_scope.rs` puts `payroll:` in `NEVER_GRANTED` and `payroll_summary:read` in `READ_PERMISSIONS`; frontend `lib/permissions.ts` labels.
- **Folha in the permissions screen.** "Folha" is one checkbox that grants `payroll:read` + `payroll:create` + `payroll:update` together (Q4: Folha holders record and correct). A read-only variant is possible later without a migration. The owner has everything.
- **Payroll titles** follow ADR 0016's single definition: `origin = 'employee_payment' OR category.is_payroll` (`Title::is_payroll()`, view `finance.payroll_titles`). ADR 0016's migration adds the flag column, not this one. Their documents and audit values follow `PAYROLL_READ`, and the titles themselves stay visible to `title:read` (accepted residual).
- **Aggregation guarantee.** The aggregate endpoints never return a row per employee. **Residual risk (documented to the user):** a cost center or month with a single employee reveals that person's cost to `payroll_summary:read` and `field_cost:read` holders. For now the cost per cost center is closed to `payroll_summary:read` (A1-2).
- **Residuals the user accepted (Q2):**
  - `employee_payment:read` still shows the #74 scheduled salary amount.
  - `title:read` still shows salary payables and guide payables (#37).
- **API.** Every individual route requires `payroll:read` and answers 403 without it. AC-30 is tested per route, per export file and per assistant operation.
- **Assistant (MCP)** (AC-23):
  - Aggregate read operations (`payroll_summary_get`, `payroll_cost_centers_get`, `payroll_comparison_get`) are in the `read` and `full` scopes and require `payroll_summary:read` (cost centers: for now `payroll:read`, A1-2).
  - Individual reads (`payroll_run_get`, `payroll_employee_costs_list`, `payroll_provisions_list`) are `full_read` only and require `payroll:read` on the member.
  - Every `payroll_*` write and the finance `replace-with-net` are `closed`, so the assistant never writes payroll data. The gate refuses them before any preview with "Folha de pagamento não pode ser lançada nem alterada pelo assistente. Use a tela Folha."
  - *Amendment (2026-12-10, #111 AC-8c, user decision P-016):* every `payroll_*` operation, reads included, is now `closed` for the assistant in every scope, except `payroll_charge_profile_list` and `payroll_cost_center_list`; the gate refuses them with "Dados de funcionários, ponto e folha de pagamento ficam fora do assistente: ele não lê nem altera. Use as telas do sistema." (text by the user, 2026-12-12). The two bullets above stand as history.
  - The catalog test is extended so that a new `/payroll*` write route fails the build unless it is classified.
- **Audit** (AC-24): every write records `payroll.<entity>.<action>`:
  - `charge_profile.create`, `.supersede`, `.confirm`
  - `rubric.create`, `.update`, `.remove`
  - `run.record`, `.correct`, `.reverse`
  - `import.run`
  - `guide.link`, `.unlink`
  - `cost_center.*`
  - `allocation.set`, `.confirm`
  
  Amounts in before/after are `personal_fields`, with `read_permission = payroll:read`. Employees are listed in `subject_ids`. Log lines never carry values (as ADR 0015 Decision 11). Profile and rubric records are not personal (rates and codes).
- **Retention (Q5).** Payroll rows are kept while the company exists. There is no purge by deadline.
  - `PartnerPurged`: lines keep `partner_id` and the amounts, as labor and social-security evidence. The name disappears with the partner, as titles do.
  - `CompanyPurged`: everything is deleted after the export (`delete_prefix("payroll/<company_id>/")`, then the rows, with the append-only trigger bypass).
  - The accountant's PDF and the import files get `retain_until` = 5 years. A daily `app` job (like ADR 0016's "expired documents" job, under its own advisory lock) deletes each expired file and sets `purged_at`. The version keeps its numbers and shows "Arquivo descartado (prazo legal)".

## Decision 13: data entry: manual form, CSV/Excel import with a template and mapping

> **Amendment 1 applies:** A1-7 (no `centro_custo` column).

- **Manual:** `POST /payroll/runs` (new run, version 1) and `POST /payroll/runs/{id}/versions` (correction or reversal). Each carries the header, the reported totals, the PDF document id, and the employees with their rubric lines. Validation is all or nothing.
- **Import** (`POST /payroll/imports`, multipart, CSV `;`/`,` UTF-8 or Latin-1, or `.xlsx`):

```sql
CREATE TABLE payroll.documents (              -- kernel FileStorage pattern (as finance.contract_attachments / ADR 0016)
  id            UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  purpose       TEXT NOT NULL CHECK (purpose IN ('accountant_report', 'import_file')),
  storage_key   TEXT NOT NULL,                 -- payroll/<company_id>/<id>
  media_type    TEXT NOT NULL,
  size_bytes    BIGINT NOT NULL CHECK (size_bytes > 0),
  sha256        TEXT NOT NULL,
  document_date DATE,                          -- last day of the competência for a report; NULL for an import file
  uploaded_by   UUID NOT NULL,
  uploaded_at   TIMESTAMPTZ NOT NULL,
  retain_until  DATE NOT NULL,                 -- 5 years from document_date, else from upload (user Q5 + attachments Q-1)
  purged_at     TIMESTAMPTZ                    -- file deleted after retention; the row stays so the version history stays readable
);

CREATE TABLE payroll.imports (
  id           UUID PRIMARY KEY,
  company_id   UUID NOT NULL,
  format       TEXT NOT NULL CHECK (format IN ('csv', 'xlsx', 'accountant_layout', 'pdf')),   -- last two: phase 2
  file_id      UUID NOT NULL REFERENCES payroll.documents (id),
  mapping_id   UUID REFERENCES payroll.import_mappings (id),
  status       TEXT NOT NULL CHECK (status IN ('failed', 'recorded')),
  errors       JSONB,                          -- [{line, field, message}], only when failed; no amounts in messages
  created_by   UUID NOT NULL,
  created_at   TIMESTAMPTZ NOT NULL,
  CONSTRAINT imports_errors_check CHECK ((status = 'failed') = (errors IS NOT NULL))
);
CREATE TABLE payroll.import_mappings (         -- saved per company: source column -> template field
  id         UUID PRIMARY KEY,
  company_id UUID NOT NULL,
  name       TEXT NOT NULL,
  columns    JSONB NOT NULL,                   -- {"competencia": "Competência", "cpf": "CPF", ...}
  version    BIGINT NOT NULL CHECK (version > 0),
  created_at TIMESTAMPTZ NOT NULL,
  deleted_at TIMESTAMPTZ
);
```

- **Template** (one row per rubric line; employee fields repeated and required to agree; documented in `crates/payroll/docs/import-template.md` with a downloadable `modelo-folha.csv` and `.xlsx`):

  `competencia (mm/aaaa); tipo_folha (mensal|ferias|13_1|13_2|rescisao|adiantamento); cpf; nome (checked against the partner, warning only); cargo; salario_base; horas_mes; centro_custo (name, optional); codigo_rubrica; referencia; valor; base_inss; base_fgts; valor_fgts; base_irrf`

  Header totals (proventos, descontos, líquido) and the PDF are entered in the confirmation step.
- **Flow:** upload → map columns (saved mapping preselected) → preview (employees, totals derived vs typed, warnings, errors by line) → confirm, which records version n of the run with `source = file_import`. A file with any error records nothing (AC-10), and a `failed` import keeps the error list.
- **Matching:**
  - CPF → partner (`PartnerDirectory`) → the staff employee record active in the competência (`EmployeeDirectory`). If none matches, the error is "CPF 123.***.***-09 sem funcionário cadastrado nesta empresa em 10/2026". CPFs are masked in errors.
  - The code → `payroll.rubrics`.
  - The cost center name → `payroll.cost_centers`, case-insensitive. An unknown name is an error.
- **Excel parsing:** ~~`calamine`~~ `zip` and `roxmltree`, which the workspace already had (2026-12-30, FOL F19: no new dependency; see `crates/payroll/docs/import-template.md`). Limits: 5 MB, 5.000 rows, formulas read as cached values.
- **Phase 2 extension point** (designed, not built): a trait `RunSourceParser { fn parse(&self, bytes, mapping) -> Result<RunDraft, Vec<LineError>> }` with `CsvTemplateParser` and `XlsxTemplateParser` now, and `ExemploLayoutParser` and `PdfExtractionParser` later. Every parser produces the same `RunDraft`, and the same preview and confirm path records it, with `source` and `imports.format` already allowing the phase-2 values. PDF extraction always ends in the preview and never records directly.

## Decision 14: reports (all derived queries; no materialized views in phase 1)

| Route | Permission | Content |
|---|---|---|
| `GET /payroll/reports/monthly?competence=` | `payroll_summary:read` | per company: proventos, descontos, líquido, charges estimated and actual (+ divergence), provisions, total employer cost, charges % of payroll (AC-20) |
| `GET /payroll/reports/cost-centers?from=&to=` | for now `payroll:read` (A1-2) | cost per cost center per month (AC-21) |
| `GET /payroll/reports/comparison?from=&to=` | `payroll_summary:read` in **each** company | farm vs grain merchant side by side; only the companies of the member's session where he has the permission (multi-company read uses the existing company links; DBA/Architect check of the cross-company read path in S6) |
| `GET /payroll/reports/employees?from=&to=` | `payroll:read` | cost per employee over time (AC-21) |
| `GET /payroll/employees/{id}/provisions` | `payroll:read` | provision balances (AC-15) |

- Performance: a company has tens of employees, so 12 months is hundreds of lines. Plain queries with the indexes above are enough. A materialized view is a later option, not a column.

## Data export (Q5)

- The company export exists only as the owner's pre-purge export (`crates/data_export/CLAUDE.md`: no permissions, requester only), so everything goes in, in a `folha/` folder.
- Adapter: `app/src/adapters/payroll_company_data.rs`, registered in `company_data_sources()`.
- Files: `perfis_encargos.csv` (+ `perfis_encargos_terceiros.csv`), `rubricas.csv`, `centros_custo.csv`, `folhas.csv`, `folha_versoes.csv`, `folha_funcionarios.csv`, `folha_rubricas.csv`, `guias_folha.csv` (+ `guias_folha_componentes.csv`), `rateios.csv` (+ `rateios_percentuais.csv`), `importacoes_folha.csv`, and the stored PDFs not yet purged under `folha/arquivos/`. Format per `contents-and-format.md`.
- AC-30's "exports" are therefore the screens' report downloads. Each download uses its route's permission, so an individual report needs `payroll:read`. An on-demand export (ADR 0016 D-6, later) applies the same filter.

## Slices and file ownership (contract-first, parallel)

| Slice | Owner | Files | Depends on |
|---|---|---|---|
| **P0 contract** | Software Architect | `docs/adr/0017-*`, OpenAPI sketch in `crates/payroll/docs/api.md`, `shared_kernel` event names (`PayrollRunRecorded` for later, not needed now) | approval |
| **P1 foundation** | Backend A (top tier: effective dating) | new crate `backend/crates/payroll/**` (skeleton, `sqlx.toml`, migrations for profiles, rubrics, cost centers and `payroll.documents`), `Cargo.toml` workspace member (**shared file; DevOps names the wave's owner**), `app` wiring (migrate, router mount, `permission_catalog()`), `auth` `assistant_scope.rs`; uses ADR 0016 S0's `PAYROLL_READ` (if S0 isn't integrated yet, one writer adds it, coordinated through the Maestro) | P0 |
| **P2 runs** | Backend A | `payroll` runs/versions/lines, append-only trigger, totals view, manual record/correct/reverse, audit | P1 |
| **P3 import** | Backend B | `payroll/src/application/import/**`, `infra/import/**`, template docs, `calamine` dependency (lockfile: the wave's owner) | P2 contract (`RunDraft`), in parallel with P2's persistence |
| **P4 charges, guides, provisions, cost** | Backend C (top tier: financial logic) | `payroll/src/application/queries/**` (estimated charges, divergence, provisions, employer cost, allocation), guides link; `app/src/adapters/payroll_*` for `FinanceDirectory`/`FarmingDirectory` | P2 schema |
| **P5 finance additions** | Backend D (finance owner) | `crates/finance/**`: origin `payroll_adjustment` migration, `replace-with-net` use case + preview, `PayrollNetPay` port; **after #74 and ADR 0016 S1 are integrated** (it edits files they own) | #74, ADR 0016 S1, P2 |
| **P6 farming labor + reports + export** | Backend E | `crates/farming/**` (`labor_total`, port), `app` adapter, `payroll` report routes, `data_export` wiring | P4 |
| **P7 assistant** | Backend D or E | `app/src/assistant_operations.rs`, `assistant_gate.rs`, MCP catalog test (**shared: one writer per wave**) | P4, P5 |
| **F1–F4 frontend** | Frontend (with the designer's specs) | `frontend/src/app/(app)/folha/**`: profile, rubrics, run form and import wizard, reports, reconciliation with "Ajustar conta ao líquido"; plantio cost page adds "Mão de obra" | contract P0, built against MSW in parallel with P1–P6 |

Gates: QA [Backend] and Code Reviewer on each slice. QA [Security] on P1/P2 (permissions, company isolation), P3 (file parsing, new dependency), P5 and P7. Database Architect on every migration. QA [Integration & E2E] on the October fixture journey (record → guides → divergence → provisions → plantio cost).

## Migration plan

All migrations are additive and nothing existing is moved or reinterpreted (`backend/docs/production-data.md`):

1. `payroll` schema (new crate, `create-schemas = ["payroll"]`):
   1. `create_payroll_config`: charge profiles, terceiros, rubrics, cost centers (+ seed of Administrativo, profiles by company kind, the farm rubric codes).
   2. `create_payroll_runs`: runs, versions, run_employees, run_rubric_lines, imports, import_mappings, the append-only trigger.
   3. `create_payroll_guides_allocations`: guides, guide_components, allocations, shares (+ the sum-100% deferred trigger), provision_openings.
2. `finance` (P5, after #74 and after ADR 0016's S1, which adds `categories.is_payroll`): widen `employee_payments_origin_kind_check` with `payroll_adjustment`. This only widens and affects no existing row. No category seed: the owner flags the categories (ADR 0016: "set by the owner"), and the payroll screen's "Vincular guia" explains the rule when it refuses a title.
3. `farming`: none (`labor_total` is computed).
4. Rollback: every `down` drops only the new objects. The `finance` origin narrowing is refused while rows with `payroll_adjustment` exist.

## Test fixture: the farm's October/2026 run (AC-25 to AC-31)

`crates/payroll/tests/fixtures/farm_2026_10.rs`, built from the accountant's PDF:

- 5 employees with per-employee bases, rubric lines (codes of AC-5) and FGTS 296,66 / 312,58 / 58,52 / 191,60 / 352,58.
- Reported totals 15.149,70 / 1.952,49 / 13.197,21.

| Test | Expectation |
|---|---|
| derived totals | earnings 15.149,70, deductions 1.952,49, net 13.197,21 = reported, no warning; altered reported net → warning, still saved |
| bases | Σ INSS base 15.149,70; reported FGTS Σ 1.211,94; estimated FGTS (truncate per employee) within R$ 0,00–1,00 of it |
| farm profile | terceiros 409,04 estimated vs a linked FGTS/DCTFWeb guide of 409,03 → no divergence (≤ R$ 1,00); INSS 0,00; RAT 0,00 |
| grain-merchant profile, same base | INSS 3.029,94; terceiros 878,68; RAT×FAP per the profile's rates; FGTS same |
| effective dating | new profile from 11/2026 with terceiros 3,0% → October still 409,04, November uses 3,0%; a superseded October version keeps history |
| guide divergence | FGTS guide 1.220,00 → divergence 8,06 shown; cost report uses 1.220,00 prorated by `fgts_amount` |
| provisions | accrual on base; October's vacation rubrics (807, 931, 8783) consume the vacation provision; balance can go negative without an opening |
| allocation | split 60/40 sums 10000; 60/30 refused (domain and DB); month override replaces the default for that month only; first appearance creates a pending default |
| permissions | without `payroll:read`: 403 on each individual route, individual report downloads refused, assistant individual ops refused, payroll-category title documents hidden; `payroll_summary:read` sees only aggregates |
| append-only | `UPDATE`/`DELETE` on version or line tables raise; a correction is version 2, and both versions are readable |
| reconcile | net 2.300,00 vs scheduled payable 2.500,00 → gap −200,00; replace-with-net on an unpaid payment cancels and registers 2.300,00 with origin `payroll_adjustment`; a second confirm answers 409 |

## Risks

- **R-1:** The DCTFWeb DARF mixes payroll, employee withholdings and Funrural (U-3). Without a breakdown, "actual" previdenciário can be wrong. Mitigation: guide components, and a "sem discriminação" mark.
- **R-2:** The fixture's per-employee bases are not in the brief, and the FGTS rounding mode is inferred (truncate). QA needs the PDF.
- **R-3:** Small-group aggregates reveal individuals to non-Folha users (Decision 12).
- **R-4:** Changing farming's F11 rule changes the plantio cost figures users already know. PO communication is needed.
- **R-5:** The `replace-with-net` use case touches finance files that #74 owns. It must start only after #74 is integrated.
- **R-6:** P5 depends on two unintegrated features (#74 and ADR 0016 S1). Payroll P1–P4 do not.
- **R-7:** Full-scope assistant reads have no per-employee privacy filter (`mcp/src/privacy.rs` filters only non-full scopes), so the use case's permission check is the only protection. The 403 of every individual route must be tested.
- **R-8:** Excel parsing is a new external-input surface (QA [Security]).

## Questions for the user

U-1 to U-9 were answered on 2026-11-05 ("1a 2a 3a 4a 5b 6a 7b 8a 9a") and are folded into Amendment 1. No open question remains in this ADR.

## Consequences

- A new crate and schema, with no change to #74's design. Finance gains one flag, one origin and one use case.
- Payroll figures are always recomputed from recorded facts. A correction or rate change shows up immediately and keeps history.
- Cost centers start minimal inside `payroll` and can become shared later.

## Amendment 1 (2026-11-05): the user's answers U-1 to U-9 ("1a 2a 3a 4a 5b 6a 7b 8a 9a")

Source: `docs/delivery/decisions.md`, "User decisions (2026-11-05), payroll ADR 0017 U-1..U-9". Each item below **replaces** the parts of the decisions it names. Where an item says "as written", the decision stands unchanged.

### A1-1 (U-1a): paid salary, and the adjustment key (amends Decision 11)

- **As written:** "Lançar complemento" when the net is higher than the paid amount. When the net is lower, only the warning "Pago acima do líquido do contador" is shown, and nothing is reversed.
- **Correction of the idempotency key.** Decision 11 used the run version id as the `origin_id` for "Lançar salário pelo líquido". That id is shared by every employee of the version, so it would collide on `employee_payments_origin_key (company_id, origin_id)`. Every `payroll_adjustment` payment now uses **`origin_id` = the `payroll.run_employees.id`**, which identifies the employee's line in that run version.
  - One adjustment is allowed per employee per version: replace, complement or launch, which are mutually exclusive by the payment's state.
  - A second confirm answers 409 `already_adjusted`.
  - A correction (version n+1) has new line ids, so it can be adjusted again.
  - The canceled payment's id travels in the audit record `finance.employee_payment.replace_with_net`, not in `origin_id`.
- The route becomes `POST /employee-payments/{id}/replace-with-net { payroll_run_employee_id }`. The no-payment case becomes `POST /employee-payments/from-net { payroll_run_employee_id }`, which has the same preview and the same permissions.

### A1-2 (U-2a): aggregates permission (confirms Decision 12)

- `payroll_summary:read`, labelled "Custos de pessoal (totais)", stands as written.
- With 2a the user took the recommendation, which included accepting risk R-3: a cost center with a single employee reveals that person's cost to holders of this permission and `field_cost:read`. The Maestro records it as an accepted risk.
- **For now the cost per cost center opens only with `payroll:read` (the safe default while the owner's answer is open: question 5 of 2026-12-30).** The answer above wasn't changed. Hiding the amount of a one-person center doesn't protect it: this permission also reads the company's charges and rates, and they, the other centers and other months give that person's pay by subtraction. The company totals stay with `payroll_summary:read`.

### A1-3 (U-3a): the DARF broken down by revenue code; the Funrural part is a tax on sales (replaces `payroll.guides` / `payroll.guide_components` and the "Actual charges" bullets of Decision 5)

A guide becomes a header, the finance payables it is split into, and the breakdown lines the member types by revenue code (código de receita). Later the breakdown can be read from the PDF (phase 2, through the same `RunSourceParser`-style trait).

```sql
CREATE TABLE payroll.guides (                      -- one guide (one DARF / one FGTS Digital guide)
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  competence  DATE NOT NULL CHECK (competence = date_trunc('month', competence)::date),
  guide_kind  TEXT NOT NULL CHECK (guide_kind IN ('fgts_digital', 'dctfweb_darf', 'darf_irrf', 'other')),
  created_by  UUID NOT NULL,
  created_at  TIMESTAMPTZ NOT NULL,
  removed_at  TIMESTAMPTZ,
  removed_by  UUID,
  CONSTRAINT guides_removed_check CHECK ((removed_at IS NULL) = (removed_by IS NULL))
);

CREATE TABLE payroll.guide_titles (                -- the finance payables the guide was recorded as
  guide_id    UUID NOT NULL REFERENCES payroll.guides (id),
  company_id  UUID NOT NULL,
  title_id    UUID NOT NULL,                       -- finance payable, no FK
  role        TEXT NOT NULL CHECK (role IN ('personnel', 'funrural_production', 'funrural_withheld', 'other_tax')),
  PRIMARY KEY (guide_id, title_id)
);
CREATE UNIQUE INDEX guide_titles_title_key ON payroll.guide_titles (company_id, title_id);

CREATE TABLE payroll.revenue_codes (               -- per company: what each código de receita means for payroll
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  code        TEXT NOT NULL CHECK (code ~ '^[0-9]{4}(-[0-9]{2})?$'),
  description TEXT NOT NULL,
  component   TEXT NOT NULL CHECK (component IN ('employer_inss', 'rat', 'third_parties', 'employee_inss', 'irrf', 'fgts',
                                                 'funrural_production', 'funrural_withheld', 'other_tax')),
  version     BIGINT NOT NULL CHECK (version > 0),
  created_at  TIMESTAMPTZ NOT NULL,
  deleted_at  TIMESTAMPTZ
);
CREATE UNIQUE INDEX revenue_codes_key ON payroll.revenue_codes (company_id, code) WHERE deleted_at IS NULL;

CREATE TABLE payroll.guide_lines (                 -- the breakdown as typed (facts); append-only per guide version via supersession
  id              UUID PRIMARY KEY,
  company_id      UUID NOT NULL,
  guide_id        UUID NOT NULL REFERENCES payroll.guides (id),
  revenue_code_id UUID NOT NULL REFERENCES payroll.revenue_codes (id),
  amount          BIGINT NOT NULL CHECK (amount > 0),
  created_by      UUID NOT NULL,
  created_at      TIMESTAMPTZ NOT NULL,
  superseded_at   TIMESTAMPTZ
);
CREATE INDEX guide_lines_guide_idx ON payroll.guide_lines (guide_id) WHERE superseded_at IS NULL;
```

- **The meaning of a line is derived** from its revenue code's `component`, so remapping a code reclassifies the reports, with an audit record. Seed: the usual DCTFWeb/DARF codes for each kind, each one "confirmar com contador". The Database Architect and PO list the codes from the accountant's guide. ADR 0017 does not hardcode them.
- **How the Funrural part is split** (the user: "not personnel cost; a tax on the sale of production, in its own category"):
  - A finance title has one category, so one DARF is recorded as **one finance payable per destination**, all linked to the same guide:
    - `personnel`: a manual payable in an `is_payroll` category.
    - `funrural_production` (farm, S-1260): a manual payable in the owner's "Funrural sobre a produção" expense category, which is **not** `is_payroll`.
    - `funrural_withheld` (grain merchant, S-1250): the **existing** `monthly_withholding` payable of finance's withholdings, linked and never duplicated.
  - In the "Registrar guia" step on the payroll screen, the member types the DARF total, its due date and the breakdown. The screen then:
    - creates the `personnel` payable;
    - when the breakdown has `funrural_production` lines, creates the Funrural payable;
    - when it has `funrural_withheld` lines, offers the month's withholding payable to link.
    
    These are existing finance routes (`POST /titles`), called by the frontend as the member, each with the same guide PDF linked as a finance document (ADR 0016 Q-3 allows one document on several targets). Then `POST /payroll/guides` links the titles.
  - **Consistency, derived:** for each role, Σ the totals of the linked titles must equal Σ the breakdown lines whose component maps to that role. `personnel` takes employer_inss, rat, third_parties, employee_inss, irrf and fgts. A mismatch is shown as "Guia incompleta ou divergente" and blocks nothing, because a failed second `POST /titles` must not leave the screen stuck.
  - Linking a `personnel` title whose category is not `is_payroll` answers 422 `guide_category_not_payroll`. A `funrural_*` or `other_tax` title whose category **is** `is_payroll` answers 422 `guide_category_payroll` ("O Funrural não é custo de pessoal: use uma categoria de imposto sobre a venda."), so the Funrural is never counted as personnel cost or hidden behind Folha.
  - Rejected: a per-title category split in finance (`title_category_shares`), a large finance change for one case, and one payable with the whole DARF reclassified only in payroll's reports, which the user rejected because the finance category report would still show the Funrural as payroll.
  - **Limitation, for the finance owner (P5):** paying the DARF settles two payables, so the bank account shows two debits on the same day whose sum is the DARF. If finance can settle several titles with one transaction, use it. Otherwise this is a documented limitation.
- **Actual charges**, which replace the bullets of Decision 5:
  - FGTS actual = Σ the `fgts` lines (an FGTS Digital guide without lines counts its `personnel` title total).
  - Employer previdenciário actual = Σ the `employer_inss + rat + third_parties` lines.
  - **Without a breakdown** (no lines): the `personnel` title total − Σ the run's `employee_inss` − Σ `irrf` deductions, marked "Guia sem discriminação" (user note).
  - `employee_inss`, `irrf` and every `funrural_*` and `other_tax` line are never employer cost. A divergence of `employee_inss` and `irrf` against the run's deductions is also shown (> R$ 1,00), as a check of the guide.

### A1-4 (U-4a): accrual basis (confirms Decision 9)

The recommended formula of Decision 9 is the rule, and the literal (b) is dropped:

`cost_i = earnings_i − provision-consuming earnings_i + charges on the remainder + provisions_i (with charges)`

### A1-5 (U-5b): provision base = salary + average of variable pay (replaces the base in Decision 7)

- **Variable pay is a rubric flag**, not a fixed list: `payroll.rubrics ADD in_provision_average BOOLEAN NOT NULL`.
  - Default on creation, by management category: **true** for `overtime` (horas extras), `dsr` (reflexo DSR) and `bonus` (gratificação), plus three new categories that payrolls commonly have, `night_premium` (adicional noturno), `hazard_premium` (insalubridade/periculosidade) and `commission` (comissões).
  - Default **false** for `salary`, `vacation`, `vacation_third`, `advance`, `employee_inss`, `irrf`, `thirteenth`, `termination` and `other`.
  - The member can change it per rubric, since the accountant knows which ones integrate.
  - It is not copied onto lines, so changing it recomputes the derived provisions. It is audited, and the screen warns "muda as provisões já calculadas".
  - Farm seed: 150 and 250 true, 512 true (função gratificada habitual, "confirmar com contador"), the others false.
- **The average, derived** in the view `payroll.provision_bases` (company, employee, competence → base_salary, variable_average, months_counted):
  - Window: the competências M−11 … M (M inclusive) in which the employee has a line in a non-void `monthly` run. At most 12; fewer while fewer exist in the system. That is "the months available": Oct/2026 alone gives the average = October's variable pay, e.g. the 48 h of overtime.
  - `variable_average = round_half_up(Σ earnings of in_provision_average rubrics in the window's monthly runs / months_counted)`.
  - Only `monthly` runs count. Vacation and 13th runs already contain averages, and counting them would double them.
  - `provision base = base_salary(M) + variable_average(M)`, then the 1/12, 4/3 and 1/12 of Decision 7.
- **Note (not a question):** the accountant values overtime averages by hours at the current hourly rate. This average is by amount. The difference shows up as a small provision balance left after payment, which is visible and expected.

### A1-6 (U-6a): opening balances (completes Decision 7)

```sql
CREATE TABLE payroll.provision_openings (
  id            UUID PRIMARY KEY,
  company_id    UUID NOT NULL,
  employee_id   UUID NOT NULL,                     -- staff record, no FK
  kind          TEXT NOT NULL CHECK (kind IN ('vacation_due', 'vacation_proportional', 'thirteenth_proportional')),
  as_of         DATE NOT NULL CHECK (as_of = date_trunc('month', as_of)::date),   -- balance at the start of this competência
  amount        BIGINT NOT NULL CHECK (amount >= 0),  -- without charges, as the accountant reports (vacation already with the 1/3)
  document_id   UUID REFERENCES payroll.documents (id),  -- the accountant's provision report, optional
  created_by    UUID NOT NULL,
  created_at    TIMESTAMPTZ NOT NULL,
  superseded_at TIMESTAMPTZ
);
CREATE UNIQUE INDEX provision_openings_key ON payroll.provision_openings (company_id, employee_id, kind) WHERE superseded_at IS NULL;
```

- The balance at M is the opening (when `as_of <= M`), plus the charges at the profile in effect on `as_of`, plus Σ accrual from `as_of` on, minus Σ consumption from `as_of` on. `vacation_due` and `vacation_proportional` are both vacation, shown separately. Accruals before `as_of` are ignored, because the opening replaces them.
- Permission `payroll:create`. Audit `payroll.provision_opening.set` with `/amount` personal and `read_permission payroll:read`. Correction is by supersession. Export `folha/provisoes_saldo_inicial.csv`.

### A1-7 (U-7b): the employee's default cost center is a `staff` field (replaces the auto-allocation of Decision 8)

- **`staff` owns it:** `ALTER TABLE staff.employees ADD COLUMN cost_center_id UUID`. It is nullable on purpose ("no area" is a normal state that means something), has no FK because the cost center is `payroll`'s, and keeps existing rows `NULL`, so there is no data change.
  - Set by `register`/`update` with `employee:create`/`employee:update` (not salary data, so it needs no Folha), and visible with `employee:read`.
  - Checked through a new `staff` port, `CostCenterDirectory::find(company_id, id)`, which `app` implements over `payroll`'s public query `find_cost_centers`. The cost center must exist in the company and not be removed (404 `not_found` on `cost_center_id`).
  - Audit: inside `staff.employee.register`/`.update` (an id, not personal). The `funcionarios.csv` export appends "Id do centro de custo".
- **`payroll` reads it** through `EmployeeDirectory` (the field is added to the employee query it already uses).
- **The allocation in effect** for (employee, M), derived, in this order:
  1. the month override (`scope = 'month'`);
  2. the latest payroll default split with `valid_from <= M` (`scope = 'default'`; the percentage split for employees who work in several centers);
  3. the staff field, at 100%;
  4. **Administrativo at 100%, "rateio pendente"**.
  
  "Pendente" is derived: it means case 4 applies. No row and no flag are stored.
- **Removed from Decision 8:** the `origin` values `auto_reported_cost_center`/`auto_administrative`, and the `confirmed_at`/`confirmed_by` columns of `payroll.allocations`. The system creates nothing automatically, so `allocations.origin` keeps only `user` (and phase 2's `work_log` and `machine_hours`).
- **Removed from Decision 4 and the import template:** `run_employees.cost_center_id` and the `centro_custo` column. The accountant's lotação is "CC 1/Depto 1/Filial 1" for everyone (user note), so it carries no information.
- **Removing a cost center that is in use** (a staff field, a split or an override in effect now or later) answers 422 `cost_center_in_use` ("Há funcionários neste centro de custo. Troque o centro deles antes."). The staff side is checked through `EmployeeDirectory.count_with_cost_center`. *Correction (FOL F14):* an employee whose work ended, or who was removed, doesn't hold the center.
- **Sequencing:** the `staff` slice (P8) edits `staff.employees`, the employee use cases, the DTOs and the employee form, all of which #74 is integrating now. **P8 starts only after #74 is integrated** and is owned by one Backend Developer for `staff` plus the Frontend Developer of the employee form. Until P8 lands, payroll falls back to case 4 or a payroll split. Nothing else waits on it.

### A1-8 (U-8a, refined): a registered list of cost centers with a type (replaces `payroll.cost_centers` of Decision 8)

```sql
CREATE TABLE payroll.cost_centers (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  kind        TEXT NOT NULL CHECK (kind IN ('machine', 'silo', 'field', 'administrative')),
  name        TEXT NOT NULL CHECK (btrim(name) <> ''),
  name_key    TEXT NOT NULL,                    -- normalized name: trimmed, inner spaces collapsed, lower-case, accents removed (domain function)
  field_id    UUID,                             -- farming.fields id, required for kind 'field', no FK
  system_key  TEXT CHECK (system_key IN ('administrative')),   -- the company's Administrativo, used by the fallback; cannot be removed
  version     BIGINT NOT NULL CHECK (version > 0),
  created_at  TIMESTAMPTZ NOT NULL,
  deleted_at  TIMESTAMPTZ,
  CONSTRAINT cost_centers_field_check CHECK ((kind = 'field') = (field_id IS NOT NULL)),
  CONSTRAINT cost_centers_system_check CHECK (system_key IS NULL OR (kind = 'administrative' AND deleted_at IS NULL))
);
CREATE UNIQUE INDEX cost_centers_name_key   ON payroll.cost_centers (company_id, name_key) WHERE deleted_at IS NULL;
CREATE UNIQUE INDEX cost_centers_field_key  ON payroll.cost_centers (company_id, field_id) WHERE field_id IS NOT NULL AND deleted_at IS NULL;
CREATE UNIQUE INDEX cost_centers_system_key ON payroll.cost_centers (company_id, system_key) WHERE system_key IS NOT NULL;
```

- **Normalized uniqueness.** "Silo 3", " silo  3 " and "SÍLO 3" are the same name: 409 `cost_center_exists` ("Já existe um centro de custo com esse nome."). `name_key` is a technical index key, written by the single domain function `CostCenterName::key` with tests, not a business figure. The Database Architect may prefer an expression index over an `IMMUTABLE` SQL function. In that case `unaccent` would need an extension and an immutable wrapper, which is the DBA's call.
- **A `field` cost center** is created from the talhão list ("Adicionar talhão"). Its name is copied and its `field_id` set. A talhão is not created automatically.
- **Seed:** one "Administrativo" (`system_key = 'administrative'`) per company. A new company gets it through a `CompanyCreated` subscriber, or lazily on first use (the DBA decides).
- **Machines register later:** a `machine_id UUID` column with `CHECK ((kind = 'machine') = (machine_id IS NOT NULL) OR machine_id IS NULL)` will be added when a machines module exists. Existing `machine` cost centers are linked by an explicit "Vincular à máquina" action, with no data migration. The same applies to a future silo registry.
- Permissions: list with `payroll_summary:read` or `payroll:read`, or `employee:read` (the staff form's picker uses the port, not the route). Create and update with `payroll:create`/`payroll:update`. Audit `payroll.cost_center.*`.

### A1-9 (U-9a): talhão to plantio (confirms Decision 10)

As written: the talhão's share goes to the plantio of the field whose safra covers the month. Two overlapping safras split it equally. Without a plantio, the cost appears only in the cost-center report.

### Effects on the rest of the ADR

- **Decision 3:** the management categories gain `night_premium`, `hazard_premium` and `commission`, and the rubrics gain `in_provision_average` (A1-5).
- **Migration plan, step 1.**
  - Item 1 adds `revenue_codes`, the new `cost_centers` and `rubrics.in_provision_average`.
  - Item 3 replaces `guides`/`guide_components` with `guides`, `guide_titles` and `guide_lines`, and adds `provision_openings`. `allocations` loses `confirmed_*`.
  - **New step 1b (`staff`, P8, after #74):** `ALTER TABLE staff.employees ADD COLUMN cost_center_id UUID`, plus the index `employees_cost_center_idx (company_id, cost_center_id) WHERE cost_center_id IS NOT NULL`. It is metadata only; existing rows stay `NULL`.
- **Slices:**
  - P4 adds the revenue codes, the guide titles and lines, `provision_bases` and the openings.
  - **New P8:** the `staff` cost-center field (`crates/staff/**` migration, the employee use cases, the DTO, the `CostCenterDirectory` port; `app` adapter; frontend employee form). It runs after #74 is integrated and gets QA [Backend], the Code Reviewer and a DBA review of the migration.
  - F-slices: the "Registrar guia" flow with the breakdown, the cost-center registry and the openings form.
- **Fixture tests:**
  - `allocation`: an employee without a staff field and without a split → Administrativo, pending; with the staff field → 100% to it; a split overrides the field; a month override overrides both.
  - `provisions`: October/2026 alone → the average is October's variable pay (overtime 150 + DSR 250 + gratificação 512), with months_counted = 1; an opening balance with `as_of` 10/2026 plus accruals, minus October's vacation consumption.
  - `guide`:
    - A farm DARF whose breakdown has a terceiros line of 409,03 and an employee INSS line → actual terceiros 409,03, no divergence.
    - A farm DARF with a `funrural_production` line → two linked titles. A Funrural title in an `is_payroll` category → 422 `guide_category_payroll`. The Funrural is never in the employer cost.
    - A grain-merchant DARF → the `monthly_withholding` payable is linked as `funrural_withheld`.
- **Risks:**
  - R-1 is mitigated by A1-3.
  - **New R-9:** two debits for one DARF in the bank account (A1-3 limitation).
  - **New R-10:** the provision average by amount vs the accountant's average by hours (A1-5 note).

## Amendment 2 (2026-11-05): answers to the payroll design's technical questions, and the API

Source: `build/design-payroll` `c63e79ed`, `frontend/docs/design/screens/payroll/*.md`, and the report `inbox/reports/design-payroll.md`. The Maestro takes Q-PF7, Q-PF14 and Q-PF15 to the user, so they are not answered here. Where the design and this ADR differ, this ADR rules and the designer updates the specs.

### Corrections for the design

- **Aggregates are gated by `payroll_summary:read`** ("Custos de pessoal (totais)", user U-2a), not `finance_report:read`. This applies to the cost-center screen (for now `payroll:read`, A1-2), the monthly summary and the comparison.
- **Q-PF6 is answered by U-3a** (A1-3):
  - The member types the DARF breakdown by revenue code.
  - **The divergence compares only the employer part:** estimated INSS patronal + RAT×FAP + terceiros against the breakdown's lines of those components. A guide without a breakdown uses the deduction, marked "guia sem discriminação".
  - Employee INSS and IRRF are withholdings, so they are not compared as charges. Their own check against the run's deductions is shown apart.
  - The Funrural goes to its own category and payable, outside payroll.
  - The design's recommended "whole guide" comparison is dropped.
- **Q-PF2 is answered by U-2a.** Holders of "Custos de pessoal (totais)" see the totals even for a cost center with a single employee. The user accepted this, so nothing is hidden or merged. For now they don't open the cost per cost center (A1-2).
- **The permissions screen** shows two resources in the generic grid:
  - "Folha" (`payroll`): Ver, Criar, Editar, and no Remover.
  - "Custos de pessoal (totais)" (`payroll_summary`): Ver.
  
  This replaces Decision 12's "one checkbox". The owner grants actions one by one, as for every resource, and a Folha writer needs `payroll:read` too.
- **The employee's "área cadastrada" is the staff field `cost_center_id`** (A1-7), not a staff `area`/sector. "Pendente de revisão" is derived: no split and no staff field. "Confirmar" saves a split, so a bulk confirm saves 100% Administrativo (or the chosen center) as the default split of the selected employees.
- **After a reversal, the right payroll is a new version of the same run**, not a new run: the run's key is unique per competência and type. The reversal dialog's line should read "Para registrar a folha certa depois, registre uma nova versão." A version recorded after a reversal makes the run count again.
- **"Registrar guia" is not one payroll call**, because modules can't write each other's tables. The screen calls finance's `POST /titles` (one payable per destination, A1-3), attaches the guide PDF as a finance document (ADR 0016), then calls `POST /payroll/guides` to link the titles with the breakdown. This replaces the design's single `payroll_guide_create` that "creates the payable in finance".

### Answers

| Question | Answer |
|---|---|
| **Q-PF1** server-side draft | **No draft in phase 1.** The run is posted whole and atomically. Long runs go through the import, which is the intended path. A draft table would hold salaries outside the append-only history, for little gain. Revisit if users complain. |
| **Q-PF3** tolerance in the totals comparison | **R$ 0,00.** The accountant's totals are sums of the same printed lines, so any difference is a typing error, and the check is exact. The R$ 1,00 tolerance applies only to estimated vs actual charges (AC-14). |
| **Q-PF4** uniqueness | `monthly`, `thirteenth_first`, `thirteenth_second` and `advance` are **unique per competência** (`label` must be `NULL`: `CHECK (run_type IN ('vacation','termination') OR label IS NULL)`). `vacation` and `termination` may be **several per competência**, each with a required distinct `label`, prefilled with the employee's name(s) by the screen. **A rubric may repeat on one employee** (accountants print, for example, two 150 lines with different references), so `position` orders the lines and a repeat is a **warning** in the form and the import ("Rubrica 150 aparece 2 vezes para Fulano"), not an error. `run_exists` (409) carries the existing run id. |
| **Q-PF5** machine; which cost screens get "Mão de obra (folha)" | There is no machine entity. Machines are typed cost centers (A1-8). The line goes on **farming's plantio cost** (`GET /plantings/{id}/costs`, screen `lavoura/plantios/[id]`) and on **the safra comparison** (`GET /farming/reports/harvest`, screen `lavoura/comparacao`), both as the aggregate `labor_total`, shown with `field_cost:read`, with the "inclui rateio pendente de revisão" mark (`labor_pending: bool`). **Not** `inventory/harvest-costs` (per product per safra, with no talhão). A cost per machine or silo is payroll's own cost-center report, since no other exists. |
| **Q-PF8** editing an unconfirmed profile version | **Allowed while unconfirmed**, as a **supersession**. `PATCH /payroll/charge-profiles/{id}` with `version` writes a new row with the same `valid_from` and marks the old one `superseded_*`, so the screen sees an edit and the history keeps both. A confirmed version can't be edited (409 `profile_confirmed`); a change needs a new vigência. A new vigência must start after the latest start (422 `invalid` on `valid_from`). |
| **Q-PF9** missing month | **The API decides**, in `GET /payroll/runs` `meta.missing_competences`. A competência M is missing when there's no non-void `monthly` run for M, `staff` reports at least one employee active in M (admitted on or before the last day of M, not terminated before its first day, not removed, kind `registered`), and today (Brasília) is on or after day **10** of M+1. The constant is `MISSING_RUN_DAY = 10` in `payroll::enterprise`. The search runs from the company's first recorded run (or, with none, from the previous month only) up to the previous month. |
| **Q-PF10** reversal and consumed provisions | **Yes, the balance comes back**, by derivation: a void run's lines count for nothing. The statement shows the original consumption and an opposite "Estorno do consumo" row dated at the reversal version's `created_at`. Both rows are read from `run_versions`, and nothing is stored. A correction (version n+1) shows as "Ajuste do consumo" with the difference. |
| **Q-PF11** import limits, retention, parsing | **The API parses** (the authority): separator `;`/`,`/tab, decimal comma or point, and encoding are detected by the API and returned in the dry run with the detected header (the client may preview the header but never validates). Limits: **5 MB, 5.000 data rows**, `.csv`/`.xlsx` (`.xls` refused: "Salve como .xlsx."). Dry run: `POST /payroll/imports` stores the file in `payroll.documents` (`import_file`) and an import row with `status = 'validated'` or `'failed'` and the problems; **no parsed rows are kept**. `commit` re-parses the same stored file with the same mapping inside its transaction, so a catalog changed in between shows up as 422 with problems. It works for **24 h** after validation (410 `import_expired`) and is idempotent: a second commit returns the same run (`imports.run_version_id`). The import file is kept 5 years like the PDF (Q5). |
| **Q-PF12** permission to adjust a payable | **Finance's own permissions, plus Folha:** `payroll:read` (to see the net) and `employee_payment:read`, `:create` and `:delete` (it cancels and registers payments). `payroll:update` alone is not enough, because the action writes finance's records (Decision 11, A1-1). Without the finance permissions, the reconciliation still shows the payable's amount and status to `payroll:read` holders (payroll reads them through `FinanceDirectory`, and Folha already sees the net), and the button is replaced by "Peça a quem lança pagamentos de funcionários para ajustar." |
| **Q-PF13** provision base and rounding | Base = the line's `base_salary` + the variable-pay average of the last 12 monthly runs or fewer (A1-5, user U-5b). Per employee, per month, per kind: the accrual is rounded half up to the cent (`i128`). The charges on the provision are computed on the rounded accrual with the profile in effect and rounded half up per employee. The screen's "Como é calculado" text: "Base: salário da folha mais a média das variáveis (horas extras, DSR, gratificação...) dos últimos 12 meses registrados. Férias: 1/12 da base mais 1/3; 13º: 1/12 da base; cada um com os encargos do perfil." |

### Schema deltas from this amendment

- `payroll.runs`: `CHECK (run_type IN ('vacation', 'termination') OR label IS NULL)` and `CHECK (run_type NOT IN ('vacation', 'termination') OR label IS NOT NULL)`.
- `payroll.run_versions`: a `recorded` version after a `reversal` is allowed (void → counted again).
- `payroll.rubrics`: `active BOOLEAN NOT NULL DEFAULT true` replaces removal. A rubric used by any line can't be removed, only deactivated (an inactive rubric is not offered and is refused by the import, "Rubrica 937 inativa"). `deleted_at` stays only for a rubric never used. `usage_count` is derived.
- `payroll.imports`: `status IN ('validated', 'failed', 'recorded')`, plus `mapping_snapshot JSONB NOT NULL` (the mapping used), `run_type`, `competence`, `validated_at`, `run_version_id UUID REFERENCES payroll.run_versions (id)` (set on commit), and `CHECK ((status = 'recorded') = (run_version_id IS NOT NULL))`.
- `payroll.allocations`: the soft "back to default" is a supersession of the month row (`superseded_at`), with no delete.

### API (contract for parallel work; the OpenAPI goes in `crates/payroll/docs/api.md` in P0)

Every route is company-scoped. The 403 descriptions follow `` Missing `perm` (`forbidden`) ``. Assistant classes are noted for P7: **R** = `read`, **FR** = `full_read`, **C** = `closed`.

| Route | Permission | Class | Notes |
|---|---|---|---|
| `GET /payroll/charge-profiles[?competence=]` | `payroll_summary:read` or `payroll:read` | R | all versions or the one in effect; derived `valid_to`, `rat_adjusted` (RAT×FAP), `third_parties_total`, `confirmed`, `superseded` |
| `POST /payroll/charge-profiles` · `PATCH /payroll/charge-profiles/{id}` · `POST .../{id}/confirm` | `payroll:create` · `payroll:update` · `payroll:update` | C | new vigência · supersede an unconfirmed one · confirm |
| `GET /payroll/rubrics` · `POST` · `PATCH /{id}` · `POST /{id}/deactivate` · `/reactivate` | `payroll:read` · `payroll:create` · `payroll:update` | FR / C | 409 `rubric_code_exists`; `usage_count`, `in_provision_average` |
| `GET /payroll/cost-centers` · `POST` · `PATCH /{id}` · `DELETE /{id}` | `payroll_summary:read`, `payroll:read` or `employee:read` · `payroll:create` · `payroll:update` · `payroll:update` | R / C | 409 `cost_center_exists`; 422 `cost_center_in_use`; Administrativo not removable |
| `GET /payroll/revenue-codes` · `POST` · `PATCH /{id}` | `payroll:read` · `payroll:create` · `payroll:update` | FR / C | A1-3 |
| `GET /payroll/runs` | `payroll:read` | FR | filters of the design; `meta.missing_competences`, `meta.counts`; derived `totals_status` (`matches`/`differs`) |
| `GET /payroll/runs/draft-defaults?competence=&run_type=` | `payroll:create` | C | active staff employees of M with the last monthly line's job title, base salary and hours |
| `POST /payroll/runs` | `payroll:create` | C | the whole run, atomic; 422 with indexed paths (`employees[2].lines[0].amount`); 409 `run_exists` with `run_id` |
| `GET /payroll/runs/{id}[?version=]` · `GET /payroll/runs/{id}/versions` · `GET /payroll/runs/{id}/versions/{n}/diff?against=` | `payroll:read` | FR | derived totals, bases, warnings; the diff per employee and line |
| `POST /payroll/runs/{id}/versions` · `POST /payroll/runs/{id}/reverse` | `payroll:create` | C | a correction (`reason` required) · a reversal |
| `POST /payroll/runs/{id}/documents` · `GET /payroll/documents/{id}/file` | `payroll:create` · `payroll:read` | C / FR | the accountant's PDF (kernel upload middleware) |
| `GET /payroll/import-template?format=csv\|xlsx` | `payroll:create` | C | |
| `POST /payroll/imports` · `POST /payroll/imports/{id}/commit` · `GET /payroll/imports/{id}/problems` | `payroll:create` | C | Q-PF11 |
| `GET /payroll/charges?competence=` | `payroll_summary:read` for the company groups; `payroll:read` for `fgts_by_employee` | R (group part) | groups FGTS / previdenciário (employer part) with estimated, actual, difference, `status` (`ok`, `divergent`, `no_guide`, `no_breakdown`), `cost_basis` (`guide`/`estimate`), guides with their titles and `consistency` |
| `POST /payroll/guides` · `PATCH /payroll/guides/{id}` (breakdown, titles) · `DELETE /payroll/guides/{id}` | `payroll:create` · `payroll:update` · `payroll:update` | C | links finance titles (A1-3); 422 `guide_category_payroll` / `guide_category_not_payroll`; the title of another company answers 404 |
| `GET /payroll/reconciliation?competence=` | `payroll:read` | FR | per employee: net, payments of the month (amount, status, settled), difference, `action` (`replace`, `complement`, `launch`, `warn_only`, `none`), `blocked_reason` |
| `POST /employee-payments/net-adjustments/preview` · `POST /employee-payments/net-adjustments` (**finance**) | `payroll:read` + `employee_payment:read`, `:create`, `:delete` | C | body `{ items: [{ payroll_run_employee_id, expected_current_amount }] }`; one transaction for all items; 409 `payment_changed` when any payable moved or got settled since the preview; 409 `payroll_changed` when the version is no longer current; 409 `already_adjusted`. Replaces A1-1's two routes with one bulk pair; the per-item effect is A1-1's |
| `GET /payroll/provisions?competence=` · `GET /payroll/provisions/{employee_id}?from=&to=` | `payroll:read` | FR | balances; the statement with accrual, consumption, estorno, opening, `base_salary`, `variable_average`, `months_counted` |
| `POST /payroll/provision-openings` · `PATCH /{id}` | `payroll:create` · `payroll:update` | C | A1-6 |
| `GET /payroll/allocations?competence=&view=month\|default&pending=` | `payroll:read` | FR | rows with the effective split, `source` (`month`, `default`, `employee_field`, `fallback`), derived `pending` |
| `PUT /payroll/allocations/{employee_id}` · `POST /payroll/allocations/bulk` · `DELETE /payroll/allocations/{employee_id}/months/{competence}` | `payroll:create` | C | `{ scope, valid_from\|competence, lines[], version }`; 422 `allocation_sum`; bulk sets the same split on many employees; DELETE supersedes the month override |
| `GET /payroll/reports/monthly` · `/cost-centers` · `/compare` | `payroll_summary:read` (cost-centers: for now `payroll:read`, A1-2; compare: in each company; a side without it is `forbidden: true`) | R | aggregates only; `/cost-centers` never returns `employees[]` to a caller without `payroll:read` |
| `GET /payroll/reports/employee-cost` | `payroll:read` | FR | |
| report downloads (`?format=csv` on each report) | the report's permission | as the report | AC-30 |
| staff (P8): `cost_center_id` on `POST/PATCH /employees`, and `cost_center_id`/`cost_center_name` on the employee | `employee:create`/`:update`/`:read` | staff's classes | A1-7 |

- **The compare report's cross-company read** goes through the member's memberships (`party::find_membership` for each requested company). The DBA and the Architect review that path in S6.
- Every write goes in the audit (Decision 12, A1-3, A1-6). The profile seed is per company kind (Decision 2).

## Amendment 3 (2026-11-05): Database Architect conditions (`inbox/reports/dba-review-adr-0017.md`, APPROVED WITH CONDITIONS on `0c6aabf7..cff1a205`)

All of M1–M3 and M5–M8, the two net-adjustment conditions, L1–L10, and the DBA's rulings (seeds, revenue codes, `name_key`, rates, migration order) are adopted. **Implement from this amendment.** Where it conflicts with Decisions 1–14 or Amendments 1–2, this amendment rules. **M4 waits for the user's answer** (the Maestro is asking). The data side supports both options, and the default is noted in A3-M4.

### A3-0: migration order and the module's migrator

- `crates/payroll/sqlx.toml`: `create-schemas = ["payroll"]`, `table-name = "payroll._sqlx_migrations"`. `payroll::migrate` runs in `app/src/main.rs` `migrate()`, after `farming` and before `data_export`.
- Every file starts with `SET LOCAL lock_timeout = '5s'`. All the tables are new, so `CONCURRENTLY` isn't needed.
- Files, in FK order:
  1. `create_payroll_config`: `documents`, `charge_profiles`, `charge_profile_third_parties`, `rubrics`, `cost_centers`, `revenue_codes`.
  2. `create_payroll_runs`: `import_mappings`, `imports`, `runs`, `run_versions`, `run_documents`, `run_employees`, `run_rubric_lines`, and the trigger functions (A3-M2).
  3. `create_payroll_guides_allocations`: `guides`, `guide_titles`, `guide_lines`, `allocations`, `allocation_shares` (+ A3-M3), `provision_openings`.
  
  Down migrations drop in reverse order and raise while any `run_versions` row exists (as `allow_payables_without_payee.down.sql`).
- **`staff` (P8):** one pair stamped after #74's `20261105120000_add_employee_salaries`. It adds `ADD COLUMN cost_center_id UUID` and the plain index `employees_cost_center_idx (company_id, cost_center_id) WHERE cost_center_id IS NOT NULL`. There is no FK, and `PartnerPurged` keeps the column (an id).
- **`finance` (P5):** one pair stamped after #74's `20261105120000_add_employee_payment_origin` and ADR 0016 S1's `add_documents`. It is the DBA's SQL: `DROP CONSTRAINT employee_payments_origin_kind_check` (no `IF EXISTS`), then `ADD ... CHECK (origin IN ('manual','scheduled_salary','payroll_adjustment'))`. The down migration refuses while a `payroll_adjustment` row exists. No other finance schema change.
- **Production-data doc (I1):** P1 adds a section to `backend/docs/production-data.md` covering the payroll guard triggers, the company-scoped purge setting, and the rule that fixing data under the guard is a reviewed migration that sets `payroll.purging_company` (for DELETE only), never `DISABLE TRIGGER`.

### A3-M1: company-scoped composite FKs

- **Every parent** gets `CONSTRAINT <table>_company_id_id_key UNIQUE (company_id, id)`. The parents are `documents`, `charge_profiles`, `rubrics`, `cost_centers`, `revenue_codes`, `import_mappings`, `imports`, `runs`, `run_versions`, `run_employees`, `guides`, `allocations`.
- **Every in-schema reference** becomes `(company_id, <x>_id) REFERENCES payroll.<parent> (company_id, id)`, which follows the house precedent `party.partner_phones`. The references are:

| Child | Columns → parent |
|---|---|
| `charge_profile_third_parties` | `(company_id, profile_id)` → `charge_profiles` |
| `imports` | `(company_id, file_id)` → `documents`; `(company_id, mapping_id)` → `import_mappings` |
| `run_versions` | `(company_id, run_id)` → `runs`; `(company_id, import_id)` → `imports` |
| `run_documents` | `(company_id, run_id)` → `runs`; `(company_id, document_id)` → `documents` |
| `run_employees` | `(company_id, run_version_id)` → `run_versions` |
| `run_rubric_lines` | `(company_id, run_employee_id)` → `run_employees`; `(company_id, rubric_id)` → `rubrics` |
| `guide_titles` | `(company_id, guide_id)` → `guides` |
| `guide_lines` | `(company_id, guide_id)` → `guides`; `(company_id, revenue_code_id)` → `revenue_codes` |
| `allocation_shares` | `(company_id, allocation_id)` → `allocations`; `(company_id, cost_center_id)` → `cost_centers` |
| `provision_openings` | `(company_id, document_id)` → `documents` |

- Nullable references (`import_id`, `mapping_id`, `document_id`) work under MATCH SIMPLE.
- The single-column FKs of the earlier DDL are removed. The child-side indexes lead with `company_id` (A3-L4).
- References to other modules (`employee_id`, `partner_id`, `title_id`, `field_id`) stay UUIDs without FK, filtered by `company_id` in every use case.

### A3-M2: the guard triggers (replaces `payroll.forbid_change()` and `SET LOCAL payroll.purging` of Decision 4 and Decision 12)

```sql
CREATE FUNCTION payroll.forbid_change() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF TG_OP = 'DELETE'
     AND OLD.company_id::text = coalesce(current_setting('payroll.purging_company', true), '') THEN
    RETURN OLD;                                   -- only the company purge, only that company's rows
  END IF;
  RAISE EXCEPTION 'payroll.%: % of recorded payroll facts is not allowed', TG_TABLE_NAME, TG_OP
    USING ERRCODE = 'restrict_violation';
END $$;

CREATE FUNCTION payroll.forbid_truncate() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'payroll.%: TRUNCATE is not allowed', TG_TABLE_NAME USING ERRCODE = 'restrict_violation';
END $$;

CREATE FUNCTION payroll.allow_only() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN                                             -- UPDATE may change only the columns named in TG_ARGV
  IF (to_jsonb(NEW) - TG_ARGV) IS DISTINCT FROM (to_jsonb(OLD) - TG_ARGV) THEN
    RAISE EXCEPTION 'payroll.%: only % may change', TG_TABLE_NAME, TG_ARGV USING ERRCODE = 'restrict_violation';
  END IF;
  RETURN NEW;
END $$;
```

| Table | BEFORE UPDATE (FOR EACH ROW) | BEFORE DELETE (FOR EACH ROW) | BEFORE TRUNCATE (FOR EACH STATEMENT) |
|---|---|---|---|
| `runs`, `run_versions`, `run_employees`, `run_rubric_lines`, `charge_profile_third_parties`, `allocation_shares`, `imports` | `forbid_change` | `forbid_change` | `forbid_truncate` |
| `charge_profiles` | `allow_only('pending_confirmation','confirmed_at','confirmed_by','superseded_at','superseded_by')` | `forbid_change` | `forbid_truncate` |
| `allocations`, `provision_openings`, `guide_lines` | `allow_only('superseded_at')` | `forbid_change` | `forbid_truncate` |
| `guides` | `allow_only('removed_at','removed_by','version')` | `forbid_change` | `forbid_truncate` |
| `guide_titles` | `allow_only('unlinked_at','unlinked_by')` | `forbid_change` | `forbid_truncate` |
| `run_documents` | `allow_only('detached_at','detached_by')` | `forbid_change` | `forbid_truncate` |
| `documents` | `allow_only('purged_at')` | `forbid_change` | `forbid_truncate` |
| `rubrics`, `cost_centers`, `revenue_codes`, `import_mappings` (mutable reference data) | none | `forbid_change` (soft delete only) | `forbid_truncate` |

- **UPDATE is never bypassed.** No path needs it: the partner purge writes nothing (A3-M4), and retention touches only `documents.purged_at`.
- **Company purge** (`CompanyPurged` subscriber), in one transaction:
  1. `delete_prefix("payroll/<company_id>/")` for the files, first, as finance's `company/purge.rs`.
  2. `SELECT set_config('payroll.purging_company', $1::text, true)`. The `true` makes it transaction-local. Never `SET`/`SET LOCAL payroll.purging`.
  3. Delete leaf-first, each `WHERE company_id = $1`, in this order:
     1. `run_rubric_lines`
     2. `run_employees`
     3. `run_documents`
     4. `run_versions`
     5. `runs`
     6. `imports`
     7. `import_mappings`
     8. `guide_lines`
     9. `guide_titles`
     10. `guides`
     11. `revenue_codes`
     12. `allocation_shares`
     13. `allocations`
     14. `provision_openings`
     15. `cost_centers`
     16. `rubrics`
     17. `charge_profile_third_parties`
     18. `charge_profiles`
     19. `documents`
  4. One `ActionPerformed` `payroll.company_purged` with counts.
- **Repository tests** (M2):
  - UPDATE, DELETE and TRUNCATE raise on each guarded table.
  - `allow_only` refuses a rate change on a profile and accepts a confirmation.
  - A purge of company A deletes A and cannot delete B (seed both).
  - After the purge transaction commits, the same pooled connection cannot delete.
- The guard protects against application bugs and is not a security boundary, because the application role owns the tables.

### A3-M3: the sum to 100% (replaces "a DEFERRABLE constraint trigger" of Decision 8)

```sql
CREATE FUNCTION payroll.check_allocation_total(allocation UUID) RETURNS void LANGUAGE plpgsql AS $$
DECLARE total BIGINT;
BEGIN
  IF NOT EXISTS (SELECT 1 FROM payroll.allocations WHERE id = allocation) THEN RETURN; END IF;  -- purged in this tx
  SELECT coalesce(sum(share), 0) INTO total FROM payroll.allocation_shares WHERE allocation_id = allocation;
  IF total <> 10000 THEN
    RAISE EXCEPTION 'payroll.allocations: shares of % sum to %, not 10000', allocation, total
      USING ERRCODE = 'check_violation';
  END IF;
END $$;
CREATE FUNCTION payroll.allocations_total() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN PERFORM payroll.check_allocation_total(NEW.id); RETURN NULL; END $$;
CREATE FUNCTION payroll.allocation_shares_total() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN PERFORM payroll.check_allocation_total(NEW.allocation_id); RETURN NULL; END $$;
CREATE CONSTRAINT TRIGGER allocations_total AFTER INSERT ON payroll.allocations
  DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION payroll.allocations_total();
CREATE CONSTRAINT TRIGGER allocation_shares_total AFTER INSERT ON payroll.allocation_shares
  DEFERRABLE INITIALLY DEFERRED FOR EACH ROW EXECUTE FUNCTION payroll.allocation_shares_total();
```

- Shares are immutable and are inserted only together with their allocation. The domain refuses an uneven split first. At commit, `check_violation` maps to 422 `allocation_sum`.
- "Back to default" supersedes the month override, inserts nothing, and runs no check.
- Tests: zero shares fails at commit, 60/30 fails, 60/40 passes.

### A3-M4: partner purge (waits for the user's decision; the default is built)

- **Rows:** `run_employees`, lines, bases and amounts are kept with `partner_id` after `PartnerPurged` (AC-36, LGPD art. 16 I, as staff and finance keep theirs). **Payroll has no `PartnerPurged` subscriber that writes**, and the name disappears with the partner. The reported `run_employees.job_title` is kept as part of the labor record. It is a fact on an append-only row, and clearing it would need the UPDATE bypass that A3-M2 refuses.
- **Files (user decision, through the Maestro):**
  - Default (a), recommended by the DBA: the accountant's PDF and the import files keep the person's name and CPF until their retention ends. The owner's partner-purge confirmation says so: "Os documentos da folha guardados pelo prazo legal mantêm o nome e o CPF até dd/mm/aaaa". That text is a `party` screen change, and the date comes from a new payroll public query `latest_retention_for_partner(company_id, partner_id)`.
  - Option (b): delete every file of a run that names the person, which deletes the other employees' evidence too.
  - Either way, no schema change.

### A3-M5: cross-company compare (amends Decision 14 and A2's `/payroll/reports/compare`)

1. **Check each company separately.** For each requested company id, `MembershipDirectory::allows(company_id, actor.user_id(), "payroll_summary:read")` (the owner passes). Never use `actor.has(...)` for the other company.
2. **Query each company on its own.** The aggregate runs once per allowed company, with its own `company_id` bound, its own profile, its own guides through `FinanceDirectory(company_id)` and its own allocations. A request-built `company_id = ANY($ids)` is never used. The response never sums the two companies.
3. **No existence oracle.** "Not a member", "removed company" and "missing permission" all answer the same side `{ "forbidden": true }`, with no name or kind.
4. **The assistant.** When the caller is the assistant, `app`'s adapter adds an assistant-aware variant, `allows_for_assistant(company_id, user_id, connection, permission)`:
   - the other company must have `assistant_enabled = true` (`find_assistant_companies`);
   - the permission is narrowed by the connection's scope for that company (`READ_PERMISSIONS`/`NEVER_GRANTED`).
   
   Otherwise the answer is the same forbidden side.
5. There are no per-employee rows, and each side uses the same derived queries as that company's own monthly report.
6. The read is not audited, and logs carry company ids only.

Tests in P6/S6, before merge (QA [Security] + QA [Backend]):
- a member of both companies with the permission in both;
- with the permission in one only;
- not a member of the other company (same answer as missing permission);
- the other company removed;
- the assistant with the other company disabled;
- the assistant in the `read` scope.

### A3-M6: `guide_titles` can be unlinked (amends A1-3)

```sql
CREATE TABLE payroll.guide_titles (
  company_id  UUID NOT NULL,
  guide_id    UUID NOT NULL,
  title_id    UUID NOT NULL,                       -- finance payable, no FK
  role        TEXT NOT NULL CHECK (role IN ('personnel', 'funrural_production', 'funrural_withheld', 'other_tax')),
  linked_by   UUID NOT NULL,
  linked_at   TIMESTAMPTZ NOT NULL,
  unlinked_at TIMESTAMPTZ,
  unlinked_by UUID,
  PRIMARY KEY (company_id, guide_id, title_id, linked_at),
  FOREIGN KEY (company_id, guide_id) REFERENCES payroll.guides (company_id, id),
  CONSTRAINT guide_titles_unlink_check CHECK ((unlinked_at IS NULL) = (unlinked_by IS NULL))
);
CREATE UNIQUE INDEX guide_titles_title_key ON payroll.guide_titles (company_id, title_id) WHERE unlinked_at IS NULL;
```

- Removing a guide unlinks all its live titles in the same transaction. A `PATCH` unlinks and inserts, and never deletes.
- `guides` gains `version BIGINT NOT NULL CHECK (version > 0)`. A PATCH first runs `UPDATE payroll.guides SET version = version + 1 WHERE company_id = $1 AND id = $2 AND version = $3`, and 0 rows answers 409 `conflict` (L6). That serializes breakdown and title changes.

### A3-M7: no circular FK between imports and run versions (amends A2)

- `imports.run_version_id` is dropped, and so is the stored `recorded` status. `imports.status IN ('validated', 'failed')`, written once.
- `CREATE UNIQUE INDEX run_versions_import_key ON payroll.run_versions (company_id, import_id) WHERE import_id IS NOT NULL`.
- "Recorded" and the import's run version are derived (`EXISTS (SELECT 1 FROM payroll.run_versions v WHERE v.company_id = i.company_id AND v.import_id = i.id)`). Expiry is derived from `validated_at + interval '24 hours'`, and 410 `import_expired` is computed.
- Commit idempotency: a second or concurrent commit hits `run_versions_import_key`, and the use case returns the existing version (200, same body).

### A3-M8: the run's PDF is a satellite (replaces `run_versions.document_id`)

```sql
CREATE TABLE payroll.run_documents (
  id          UUID PRIMARY KEY,
  company_id  UUID NOT NULL,
  run_id      UUID NOT NULL,
  document_id UUID NOT NULL,
  attached_by UUID NOT NULL,
  attached_at TIMESTAMPTZ NOT NULL,
  detached_at TIMESTAMPTZ,
  detached_by UUID,
  FOREIGN KEY (company_id, run_id) REFERENCES payroll.runs (company_id, id),
  FOREIGN KEY (company_id, document_id) REFERENCES payroll.documents (company_id, id),
  CONSTRAINT run_documents_detach_check CHECK ((detached_at IS NULL) = (detached_by IS NULL))
);
CREATE UNIQUE INDEX run_documents_document_key ON payroll.run_documents (company_id, document_id);
CREATE INDEX run_documents_run_idx ON payroll.run_documents (company_id, run_id) WHERE detached_at IS NULL;
```

- The PDF belongs to the run (the same document across corrections), and attaching it later is the normal flow: `POST /payroll/runs/{id}/documents` (`payroll:create`). `DELETE /payroll/runs/{id}/documents/{document_id}` detaches (`payroll:update`), and the file stays until retention.
- Audit: `payroll.run.document_attach`/`_detach`.
- A document is attached at most once. Several PDFs per run are allowed (for example a re-sent report).

### A3-NA: net adjustments (amends A2's `/employee-payments/net-adjustments`)

- (a) **Lock order.** Before any check, finance locks the affected `employee_payments` rows `FOR UPDATE` in ascending `id` order (and then their titles, in the same order), so two concurrent bulks can't deadlock. `payment_changed` is decided from the locked rows.
- (b) **Net ≤ 0** refuses that item with 422 `invalid` on `items[i]` ("O líquido do contador é zero ou negativo; não há conta a lançar."), because `employee_payments.amount > 0`. The whole request is refused, since it is atomic. The preview marks such rows `blocked_reason: net_not_positive`.
- `FinanceDirectory` parameters are **partner ids** (`employee_payments.employee_id` is the partner, L8). The adapter never passes the staff record id.
- QA [Backend] test: two employees of one run, both without a payment, both launched in one request (the H1 regression).

### A3-L: low findings and rulings

- **L1:** `documents.retain_until` becomes `GENERATED ALWAYS AS (coalesce(document_date, (uploaded_at AT TIME ZONE 'America/Sao_Paulo')::date) + interval '5 years') STORED`, plus the index `documents_retention_idx (company_id, retain_until) WHERE purged_at IS NULL` for the daily job. The DBA checks whether the expression is accepted as immutable at the migration. If not, the expression moves into the job's query.
- **L2:** `imports.errors` becomes `problems JSONB` (`[{row, column, code, severity: 'error'|'warning', message}]`, with no names and CPFs masked, I4), with `CHECK (status <> 'failed' OR problems IS NOT NULL)`.
- **L3:** query rules, binding on P4/P6:
  - The current version is `DISTINCT ON (company_id, run_id) … ORDER BY company_id, run_id, number DESC`.
  - Every window (`valid_to`, `provision_bases`) is `PARTITION BY company_id, …`.
  - No BIGINT products in SQL: charges, RAT×FAP and prorations are computed in Rust `i128` (or `numeric`). Truncation is integer division on non-negative values, and half-up is `(x + d/2) / d`.
  - The remainder of every proration goes to the last row in a fixed order (`employee_id`, `cost_center_id`, field-month). A zero denominator gives 0.
  - Divergence is strictly `> 100` cents. Totals vs reported are exact.
  - `provision_bases` aggregates per `(company_id, employee_id, competence)` over the current non-void `monthly` versions, then applies `sum(...) OVER w`, `count(*) OVER w` with `RANGE BETWEEN INTERVAL '11 months' PRECEDING AND CURRENT ROW`, and the average rounds as `(2·Σ + n) / (2·n)`.
- **L4:** indexes:
  - `guides (company_id, competence) WHERE removed_at IS NULL`
  - `guide_lines (company_id, guide_id) WHERE superseded_at IS NULL` (replaces `guide_lines_guide_idx`)
  - `run_employees (company_id, partner_id)`
  - `run_versions_import_key` (A3-M7)
  - child-side FK indexes led by `company_id`: `imports (company_id, file_id)`, `run_rubric_lines (company_id, rubric_id)`, `run_rubric_lines (company_id, run_employee_id)`, `run_employees (company_id, run_version_id)`, `guide_lines (company_id, revenue_code_id)`, `allocation_shares (company_id, cost_center_id)`, `provision_openings (company_id, document_id)`, and `run_documents` as above.
- **L5:** bounds:
  - Every money column `CHECK (… <= 10000000000000)`. `reported_earnings`/`_deductions >= 0`.
  - `fap_factor BETWEEN 5000 AND 20000`.
  - `runs.label`: `CHECK (label IS NULL OR btrim(label) <> '')`, and `UNIQUE NULLS NOT DISTINCT (company_id, competence, run_type, label)` replaces the `coalesce` expression index.
  - `guide_lines`: `UNIQUE (company_id, guide_id, revenue_code_id) WHERE superseded_at IS NULL`. A DARF lists each code once with its total, and the October DARF is checked when the PO brings its composition.
  - `cost_centers`: `CHECK (name_key <> '' AND name_key = lower(name_key))`.
  - **The Funrural question, answered by the Architect:**
    - Yes. A rural individual employer who contributes on revenue (Lei 8.212/1991 art. 25, with Lei 10.256/2001) replaces **both** the employer 20% (art. 22 I) **and** the GILRAT/RAT (art. 22 II) with the contribution on the sale of production (1,2% + 0,1% GILRAT, plus SENAR 0,2%). On payroll, only terceiros (salário-educação 2,5% + INCRA 0,2%, FPAS 604) and FGTS remain.
    - Since Lei 13.606/2018 the producer may opt yearly for payroll instead. That year's profile then has `inss_substitution = NULL` with 20% and RAT×FAP, as a new vigência from January.
    - The CHECK becomes `CONSTRAINT charge_profiles_substitution_check CHECK (inss_substitution IS NULL OR (employer_inss_rate = 0 AND rat_rate = 0))`. FAP is irrelevant then (any value in range; the seed keeps 10000).
- **L6:** concurrency:
  - Supersession is `UPDATE … SET superseded_at = now() WHERE company_id = $1 AND id = $old AND superseded_at IS NULL`, then the INSERT, in one transaction. 0 rows answers 409, and the partial unique indexes stop a second writer.
  - A new vigência reads the latest profile row `FOR UPDATE` before checking that it starts later.
  - Run versions carry the client's base `number`. A unique violation on `(run_id, number)` answers 409 `run_changed`.
  - "Rubric used" and "cost center in use" are domain checks. A staff `cost_center_id` that is unknown or removed falls to case 4 ("pendente"), never an error.
- **L7:** `payroll.rubric.update` records `management_category` and `in_provision_average` in before/after.
- **L8:** guide titles are read in one batched call, `FinanceDirectory::titles_by_ids(company_id, &[ids])`, with partner ids as above.
- **L9 (replaces Decision 10's port):**
  - `payroll` exposes `field_labor_costs(company_id, field_ids, from, to) -> [(field_id, month, amount, pending)]`.
  - `farming` maps each field-month to its plantings, applies U-9's rule (the safra covering the month, an equal split between overlapping safras, the remainder to the last planting by id), and produces `labor_total` and `labor_pending`.
  - `FarmingDirectory` in payroll then only lists fields. There is no call cycle and no farming migration.
- **L10:** the `folha/` export is the DBA's list:
  - `perfis_encargos.csv` (+ `_terceiros`), `rubricas.csv` (active, in_provision_average), `centros_custo.csv` (kind, field_id, system), `codigos_receita.csv`
  - `folhas.csv`, `folha_versoes.csv`, `folha_funcionarios.csv`, `folha_rubricas.csv`
  - `guias_folha.csv`, `guias_folha_titulos.csv`, `guias_folha_linhas.csv`
  - `rateios.csv` (+ `_percentuais`), `provisoes_saldo_inicial.csv`
  - `importacoes_folha.csv` (mapping_snapshot, problems), `mapeamentos_importacao.csv`
  - `folha_documentos.csv` (metadata, retain_until, purged_at, the runs it is attached to)
  - `folha/arquivos/<aaaa-mm>/<tipo>[-<label>]-<file id>.pdf` for files not yet purged
  
  Only facts go in, never derived figures. Also add rows to `crates/data_export/docs/contents-and-format.md` and `LEIA-ME.txt`.

### A3-S: seeds are lazy and idempotent (replaces the migration seeds of Decision 2, Decision 3, A1-8 and A1-3)

- No migration seed and no subscriber: a migration can't read `party.companies` across schemas, and no `CompanyCreated` event exists.
- On a company's first payroll read or write, `EnsurePayrollDefaults` runs as `System`, with the company kind from `CompanyDirectory`. In one transaction it inserts:
  - the profile by kind, `ON CONFLICT (company_id, valid_from) WHERE superseded_at IS NULL DO NOTHING`;
  - for a farm, the October rubrics, `ON CONFLICT (company_id, code) WHERE deleted_at IS NULL DO NOTHING`;
  - Administrativo, `ON CONFLICT (company_id, system_key) WHERE system_key IS NOT NULL DO NOTHING`.
  
  This is finance's system-category pattern. One audit record `payroll.defaults.seed` is written only when rows were inserted.
- **Revenue codes are seeded empty.** They come from the composition of the accountant's real October/2026 DARF and FGTS Digital guide, which the PO brings. The codes differ by FPAS and employer type, so none is taken from memory. Until then, "Registrar guia" offers "Cadastrar código", and a guide without a breakdown works by deduction ("guia sem discriminação").

### A3-R: rates and name key (confirmed)

- Rates are `INT` hundredths of a percent and the FAP is ten-thousandths. Both are enough for every rate in scope (DBA ruling).
- `cost_centers.name_key` stays a stored column written only by `CostCenterName::key`, since `unaccent()` isn't IMMUTABLE. The importer matches by the same function. A change of the normalization is a backfill migration, noted in the function's doc.

### Effects

- **Slices:** P1 includes A3-0, A3-M1, A3-M2, A3-S and the production-data section. P2 includes A3-M3, M7 and M8. P4 includes A3-M6, L3 and L8. P5 includes A3-NA. P6 includes A3-M5, L9 and L10.
- **The fixture tests** add the M2, M3, M5, M7 and NA tests above.
- **R-11 (new):** these are the codebase's first triggers. An operator who uses `DISABLE TRIGGER` bypasses the history guard, which is mitigated by the production-data doc and review.

## Amendment 4 (2026-11-05): user follow-ups (M4, Q-PF7, Q-PF14, Q-PF15, fixtures)

Source: `docs/delivery/decisions.md`, "User decisions (2026-11-05), payroll follow-ups". Each item below replaces the parts of the decisions and amendments it names.

### A4-1 (M4 a): a purged employee disappears from screens and searches (completes A3-M4)

- The rows stay as A3-M4 says: lines, bases, amounts and the reported job title are kept with `partner_id`. Payroll writes nothing on `PartnerPurged`.
- **Screens and searches.**
  - Every payroll read resolves names through `PartnerDirectory`. A purged partner comes back absent. The response then carries `employee_name: null` and `employee_purged: true`, and the screen shows "Funcionário removido".
  - The response also returns `job_title: null` for that line, so the stored title is never displayed (the user: "disappears from screens").
  - Search by name or CPF (lists, import matching, reconciliation, allocation) never finds the person.
  - Totals, provisions, cost and allocation still count the line.
  - Reports and their CSV downloads show "Funcionário removido" and no id that a non-owner could join.
- **Kept with the name and CPF, until retention:** the accountant's PDFs and the import files (`payroll.documents`, 5 years, A3-L1), which can't be redacted per person.
- **The owner's partner-purge confirmation** (a `party` screen change, P6 frontend) shows "Os documentos da folha guardados pelo prazo legal mantêm o nome e o CPF até dd/mm/aaaa". The date comes from the payroll public query `latest_retention_for_partner(company_id, partner_id)`, implemented in `app` for `party`'s screen data. It returns `null` when none applies, and then the line is not shown.
- **Audit:** the existing anonymization by `subject_ids` applies to payroll records as to any other. No change.

### A4-2 (Q-PF7): reconciliation covers monthly runs and the 13th runs (amends Decision 11, A1-1, A2, A3-NA)

**What each run type reconciles against.** These are finance employee payments, the existing `finance.employee_payments` with its kinds, matched by **partner + reference month + kind**:

| Run type (competência M) | Payment kind | Payments compared | Legal deadline (default due date) |
|---|---|---|---|
| `monthly` | `salary` | the partner's `salary` payments with `reference_month = M`, not canceled (#74 scheduled, manual, or `payroll_adjustment`) | 5th business day of M+1 (`shared_kernel::calendar`, as #74) |
| `thirteenth_first` | `thirteenth_salary` | the partner's `thirteenth_salary` payments with `reference_month = M` (normally 11), not canceled | 30/11 of M's year |
| `thirteenth_second` | `thirteenth_salary` | the partner's `thirteenth_salary` payments with `reference_month = M` (normally 12), not canceled | 20/12 of M's year |
| `vacation`, `termination`, `advance` | not reconciled (user: monthly and 13th only) | | |

- **Why employee payments and not "manual payables in an `is_payroll` category".** Finance already records a 13th as an employee payment of kind `thirteenth_salary`, which has the partner and the reference month. A payment generates a title of origin `employee_payment`, which ADR 0016's predicate already treats as payroll. A manual payable in an `is_payroll` category has only a payee and a category, no reference month and no kind, so it can't be matched safely. Such titles are shown as "Contas de folha sem vínculo" in the reconciliation (the partner's manual `is_payroll` payables due in M's window), for information only, never matched.
- **Payments created by the adjustment are matched exactly**, through `origin = 'payroll_adjustment'` and `origin_id = run_employees.id` (A1-1). For every other payment, the match is partner + reference month + kind.
- **The two 13th installments are told apart only by the reference month**, because finance has a single kind `thirteenth_salary`. A clerk who records the 1st installment with reference 12 would make it count against the 2nd. See **user decision U-10**. Until it is answered, the default (a) is built, with the warning text below.
- **Actions per employee** (A1-1 rules, the same for all three types):

| Payments of the type for (partner, M) | Action |
|---|---|
| none | `launch`: "Lançar pelo líquido". Creates the payment with the run type's kind, through the **from-net** path |
| exactly one, unpaid, amount ≠ net | `replace`: cancel and register with the net |
| exactly one, paid, net > paid | `complement`: a new payment of the difference, same kind |
| paid, net < paid | `warn_only`: "Pago acima do líquido do contador" |
| several | `warn_only`: "Mais de uma conta deste tipo no mês; ajuste à mão". The sum is still compared |
| net ≤ 0 | `none` (A3-NA); a 13th 1st installment always has a positive net |

- **The from-net path for a missing payment** (Q-PF7: yes, "Ajustar conta ao líquido" creates the 13th payable when none exists):
  - Item shape in `POST /employee-payments/net-adjustments`: `{ payroll_run_employee_id, expected_current_amount: null, category_id?, due_on? }`.
  - **Kind:** from the run type (table above).
  - **Reference month:** the run's competência.
  - **Due date:** the legal deadline above by default, editable in the preview. A deadline that falls on a Sunday or holiday is kept as is and shown with "vence em dia não útil". Moving it is the member's choice in the preview, not a rule.
  - **Category:** for a `salary` payment, the employee's #74 salary category when one exists. Otherwise, and always for `thirteenth_salary`, the preview asks for an `expense` category and preselects the category of the partner's previous `thirteenth_salary` payment, if there is one. It is required, and its absence answers 422 `invalid` on `items[i].category_id`.
  - **Payee:** the partner. The payment has no "já pago".
- **The 13th and #74:** #74 launches only the monthly salary, and nothing in #74 changes. A 13th payment created here is a plain finance employee payment with origin `payroll_adjustment`.
- **API:**
  - `GET /payroll/reconciliation?competence=&run_type=monthly|thirteenth_first|thirteenth_second` (default `monthly`). Each row adds `payment_kind`, `deadline`, and `unmatched_payroll_titles[]`. The screen gets a run-type selector, shown only when the competência has a 13th run.
  - The finance net-adjustments routes accept items from any of the three types. Permissions are unchanged (A2): `payroll:read` + `employee_payment:read`/`:create`/`:delete`.
- **Fixture tests:**
  - A `thirteenth_first` run of 11/2026 with two employees and no payment → two `launch` items. One request creates two `thirteenth_salary` payments due 30/11/2026, reference 11/2026.
  - A `thirteenth_second` with a paid 1st installment recorded at reference 11 → no interference with the 2nd.
  - A 1st installment recorded at reference 12 → shown against the 2nd, with the U-10 warning.

### A4-3 (Q-PF14 a): a default allocation change applies only from then on (amends Decision 8 and A1-7)

- A new `scope = 'default'` split must have `valid_from >= the current competência` (Brasília's month). Earlier answers 422 `invalid` on `valid_from`: "O rateio padrão vale a partir deste mês. Para um mês anterior, altere só aquele mês."
- Past months are changed only by month overrides. Superseding a default (correcting a split entered by mistake) is allowed only while its `valid_from` is the current month or later. An older default's history stays.
- The staff field (A1-7) is a current value, not effective-dated. To keep Q-PF14 for employees who have only the staff field, **payroll snapshots it at first use per month**: before computing any month M ≤ the current month for an employee who has no payroll default and no override, the reading path never re-derives a closed month from today's staff field. Instead, the first time a run of M includes the employee, `EnsureAllocationSnapshot` writes a `scope = 'month'` allocation with `origin = 'employee_field'`, 100% to the field's cost center (or Administrativo, `origin = 'fallback'`).
  - It is in the run's record or correct transaction, idempotent by `allocations_key`.
  - Changing the staff field afterwards applies from the next recorded month on.
  - A snapshot is not "confirmed by the user": "pendente" stays derived as case 4 when `origin = 'fallback'`.
  - Schema: `allocations.origin IN ('user', 'employee_field', 'fallback', 'work_log', 'machine_hours')`. `created_by` is `System` for the snapshot.
  - Replacing the snapshot by hand is a month override `origin = 'user'`, which supersedes it.
- **Test:** change a staff field in December. October and November keep their split, and December's run uses the new field.

### A4-4 (Q-PF15 a): no group total in the comparison

The A3-M5 rule ("the response never sums the two companies") is the product rule. The API has no `group_total` field, and the screen draws no total row.

### A4-5: fixtures (replaces the fixture source of "Test fixture" and R-2)

- **Automated tests** use `crates/payroll/tests/fixtures/farm_2026_10.rs`, a copy of the accountant's October/2026 run with the same rubric codes, references, amounts, bases and per-employee FGTS, and **fictitious names and CPFs**. The CPFs are generated with valid check digits from a fixed seed, in the shape used by the existing test helpers. The QA [Backend] owner of P2 types it from the PDF.
- **The real PDF never enters the repository.** It stays in the internal folder for manual checking only.
  - A repository test, `fixtures_hold_no_documents`, fails if any `*.pdf`, `*.xlsx` or `*.csv` file other than the generated templates exists under `crates/payroll/tests/` or `frontend/` test fixtures.
  - Upload tests use a minimal PDF generated in code.
  - Import tests use the CSV built in memory from the fixture.
- **R-2 is updated:** the per-employee bases come from the PDF through the QA copy. The FGTS rounding check (truncate, A3) is confirmed or corrected from it. If the copy shows half-up, the seed profile changes before P4.
- **The DARF composition** comes later from the accountant. Revenue codes stay unseeded (A3-S), and the guide tests use fixture codes created in the test, marked as fictitious.

### User decision raised by this amendment

- **U-10. Mês de referência do 13º.** No financeiro, a 1ª e a 2ª parcela do 13º são o mesmo tipo de pagamento ("13º salário"), e a conciliação as separa pelo mês de referência.
  - (a) Mês de referência = mês da folha: 11 para a 1ª parcela, 12 para a 2ª. O botão "Lançar pelo líquido" já preenche assim. Uma parcela lançada à mão com outro mês aparece na parcela errada, com o aviso "confira o mês de referência". [recomendado]
  - (b) Criar no financeiro dois tipos separados, "13º 1ª parcela" e "13º 2ª parcela". Separa sem depender do mês, mas muda os tipos de pagamento de funcionário, as telas e a exportação.

## Amendment 5 (2026-11-05): U-10 (a), and the 13th 1st installment paid with vacation

Source: `docs/delivery/decisions.md`, the user's approval of ADR 0017 and U-10 (a). The installments are told apart by reference month (11 = 1st, 12 = 2nd), **except** when the 1st installment is paid with the vacation before November. In that case the run type or the rubric decides, not the month. This amends A4-2.

### A5-1: identifying the 1st installment

For employee *e* and year *Y*, the 1st installment is the 13th paid to *e* in *Y* before the 2nd. It comes from either source, both derived, nothing stored:

1. **A `thirteenth_first` run** of competência Y-11 (or any month of *Y* before 12): the employee's line in it.
2. **A `vacation` or `advance` run** of a competência in Y-01 … Y-11: the employee's rubric lines whose management category is **`thirteenth`** (the accountant's "adiantamento 13º salário" / "1ª parcela 13º" code, mapped to `thirteenth` in the catalog). The 1st-installment amount is Σ of those lines' amounts. The run's net is not used, because it includes the vacation. A `monthly` run's `thirteenth` lines count the same way, in case the accountant prints the advance on the monthly payroll.

- **The 2nd installment** is the `thirteenth_second` run of Y-12, as before. The accountant deducts the 1st installment there under an `advance`-category rubric. That deduction is not a 13th payment and is never reconciled.
- **Provision consumption** already follows the `thirteenth` category in any run type (Decision 7, A1-5), so a 1st installment paid with the vacation consumes the 13th provision in that month. No change.
- **Catalog:** the farm seed gets no new code until the accountant's code for the 13th advance is known. The screen's "Cadastrar rubrica" maps it to `thirteenth`. Rubric help text: "Use 13º salário para a 1ª parcela paga nas férias ou num adiantamento".

### A5-2: reconciling it against `thirteenth_salary`, whatever its reference month

- **Payments of *e* in year *Y*:**
  - `thirteenth_salary` payments, not canceled, with `reference_month` in Y-01 … Y-11, are **1st-installment payments**, whatever the month.
  - Those with `reference_month` Y-12 are **2nd-installment payments**.
  - A payment created by the adjustment matches exactly by `origin_id` (A1-1), before this rule applies.
- **The reconciliation row for the 1st installment** of *e* in *Y* compares Σ of the 1st-installment amounts from A5-1 (sources 1 and 2) with Σ of the 1st-installment payments. The actions are A4-2's table.
- **The row appears in two places:**
  - in `GET /payroll/reconciliation?competence=Y-11&run_type=thirteenth_first`, for every employee with any 1st-installment source in *Y*. Its `source` is `thirteenth_run` or `paid_with_vacation`, with the run's competência and type ("paga com as férias de 07/2026");
  - in `GET /payroll/reconciliation?competence=<the vacation competência>&run_type=vacation|advance`, for the employees of that run with `thirteenth` lines. These run types are otherwise not reconciled (A4-2), so only this row appears there.
  
  Both views are the same derived figure: adjusting in one shows as adjusted in the other.
- **Double payment check:** when *e* has both sources in *Y* (paid with vacation **and** on the November `thirteenth_first` run), the row warns "1ª parcela já paga com as férias de mm/aaaa e de novo na folha de 13º de 11/aaaa" and offers no action (`warn_only`).
- **A 1st-installment payment recorded with reference month 12 by mistake** counts as a 2nd-installment payment. The 1st-installment row then shows "sem conta" and the 2nd shows "pago acima", with the hint "confira o mês de referência" (A4-2's default warning).

### A5-3: reference month and due date when launched from net

The item is the same as before: `POST /employee-payments/net-adjustments`, item `{ payroll_run_employee_id, expected_current_amount: null, category_id, due_on? }`. Finance reads the amount and the reference through `PayrollNetPay` (Decision 11), which gains a `purpose` field so a vacation run's line can launch only its 13th part.

| Source | Kind | Amount | `reference_month` | Default `due_on` (editable in the preview) |
|---|---|---|---|---|
| `thirteenth_first` run, competência M | `thirteenth_salary` | the line's net | M (normally 11) | 30/11 of M's year |
| `thirteenth` lines in a `vacation`/`advance`/`monthly` run, competência M (M ≤ 11) | `thirteenth_salary` | Σ of those lines (not the run's net) | **M, the vacation's competência** (whatever month; A5-2 treats any month 01–11 as the 1st installment) | the 5th business day of M+1 for a `monthly` run (as the salary); for `vacation`/`advance`, **required in the preview**, prefilled with the last day of M, because vacation is paid 2 days before it starts and the run doesn't carry that date |
| `thirteenth_second` run, competência 12 | `thirteenth_salary` | the line's net | 12 | 20/12 |

- **Idempotency** stays `origin_id = run_employees.id` (A1-1). A vacation-run line therefore has one adjustment: its 13th part. The vacation pay itself is not reconciled (user: monthly and 13th only).
- **`PayrollNetPay` port:** `net_pay(company_id, partner_id, run_employee_id) -> { purpose: salary | thirteenth_first | thirteenth_second, amount, reference_month, default_due_on: Option<date> }`. The amount is ≤ 0 (A3-NA) when the line has no `thirteenth` lines, and a vacation line without any answers 422 `invalid` "Esta folha de férias não tem 13º".
- **Fixture tests:**
  - A vacation run of 07/2026 with a `thirteenth` line of 1.250,00 and no payment → the `launch` action creates a `thirteenth_salary` payment of 1.250,00 with reference 07/2026. The November view shows that employee's 1st installment as `paid_with_vacation`, settled, with no action.
  - The same employee also on the November `thirteenth_first` run → the double-payment warning.
  - A 1st installment recorded manually with reference 12 → the "confira o mês de referência" warnings in both rows.
  - The December `thirteenth_second` with the `advance` deduction → reconciled only against the reference-12 payment.

## Erratum 1 (2026-11-06): rulings on P4 (`build/be-payroll-p4` `36b5b22a`, `inbox/reports/be-payroll-p4.md`)

None of these rulings needs a user decision. E1-2 changes the schema, so the Database Architect checks it.

### E1-1: "charges on the remainder" (confirms the P4 reading of A1-4)

The P4 reading is correct. For employee *i* in competência M:

- `charges_i` = the prorated FGTS (by `fgts_amount`) + the prorated employer previdenciário (by `inss_base`). Each comes from the guide when one is linked, otherwise from the estimate (Decision 9, A1-3).
- `remainder_share_i = (earnings_i − consumed_i) / earnings_i`, where `consumed_i` is the earnings of the `vacation`, `vacation_third` and `thirteenth` rubrics.
- `cost_i = (earnings_i − consumed_i) + round_half_up(charges_i × (earnings_i − consumed_i) / earnings_i) + provisions_i (with charges)`, computed in `i128`.
- When `earnings_i = 0`, the charges term is 0 (A3-L3). `consumed_i ≤ earnings_i` holds by construction.
- **Why:** the charges on the consumed part were already counted in the provision, which carries its own charges (Decision 7). So only the remainder's share of the month's actual charges is new cost.
- **Known effect:** when the provision undershoots the payment (a negative balance), the uncovered vacation never reaches cost in that month. The statement shows it as "Pago além do provisionado", and the opening balances (A1-6) are the remedy. This stays as is.

### E1-2: the 13th's DCTFWeb is a separate guide (amends A1-3, A3-M6; schema)

- **The legal fact.** Social security on the 13th is declared in the DCTFWeb's **annual period (13º)**, with its own DARF due by 20/12, separate from December's monthly DCTFWeb. FGTS on the 13th goes in the monthly FGTS Digital guides: the 1st installment in November's, the 2nd in December's. So only the previdenciário needs the split.
- **Schema.** `payroll.guides` gains `period TEXT NOT NULL DEFAULT 'monthly' CHECK (period IN ('monthly', 'thirteenth'))`, plus `CONSTRAINT guides_period_check CHECK (period = 'monthly' OR (guide_kind IN ('dctfweb_darf', 'darf_irrf') AND EXTRACT(MONTH FROM competence) = 12))`.
  - `allow_only` on `guides` doesn't list it, so it is fixed at creation. Changing it means removing the guide and recording it again.
  - P4 adds it as a new migration on `payroll`. The table has no production rows yet, so the `DEFAULT` holds. The DBA confirms.
  - Index: `guides (company_id, competence, period) WHERE removed_at IS NULL` replaces A3-L4's `(company_id, competence)` index.
- **Charges grouping (refines Decision 6's "the screen groups by run type"):**
  - **Previdenciário, `monthly` group:** estimated from the bases of the competência's non-void runs except `thirteenth_first` and `thirteenth_second`; actual from guides with `period = 'monthly'`.
  - **Previdenciário, `thirteenth` group** (December only): estimated from the `thirteenth_second` run's bases (the 1st installment has no INSS; the accountant reports the whole 13th INSS base on the 2nd); actual from guides with `period = 'thirteenth'`.
  - **FGTS:** one group per competência, over every non-void run of M (the `thirteenth_first` run included in November), against the FGTS Digital guides of M.
  - **Divergence** is computed per group. `GET /payroll/charges` returns the groups `fgts`, `social_security` and, in December, `social_security_thirteenth`.
- **Without a breakdown** (`no_breakdown`), the deduction rule uses the employee INSS and IRRF of the same group's runs.
- **API:** `POST /payroll/guides` takes `period` (default `monthly`). A `thirteenth` guide outside December, or of another kind, answers 422 `invalid` on `period`.
- **Employer cost:** the `thirteenth` group's actual charges are prorated to the employees of the `thirteenth_second` run, by `inss_base`, and count in December. With the provision (E1-1), those charges fall on the consumed 13th part, so only their remainder share is cost.

### E1-3: the provisions statement shows the history (keeps A2's Q-PF10)

The statement keeps "Estorno do consumo" and "Ajuste do consumo". The **balance** stays derived from current versions only, as P4 built it. The **statement rows** are a separate derived query over each run's version history:

- For every run that has, in any version, a consumption for the employee (vacation, vacation_third or thirteenth earnings > 0), walk its versions by `number`:
  - The first version with a consumption gives "Consumo: folha {tipo} de mm/aaaa (versão n)".
  - Each later `recorded` version whose consumption differs gives "Ajuste do consumo (versão n)", with the difference, positive or negative.
  - A `reversal` version gives "Estorno do consumo (versão n)", the opposite of the last counted consumption.
  - A `recorded` version after a reversal gives a new "Consumo" row.
- Each row is dated by the version's `created_at` (Brasília) and filed under the run's competência.
- **Invariant, tested:** the sum of the statement's rows equals the derived balance (current versions only), for every employee and month. A test covers record, correct, reverse and re-record.
- P4 delta: one query, `provision_statement`, no schema change.

### E1-4: a monthly run's 13th part gets its own adjustment (amends A5-3)

Treating it as a limitation is not acceptable. The salary row would compare a net that includes the 13th with the salary payable and suggest a wrong adjustment. The rules:

- **Two purposes per monthly line that has `thirteenth` lines:**
  - `salary` = the line's net − Σ of its `thirteenth` lines;
  - `thirteenth_first` = Σ of its `thirteenth` lines.
  
  A monthly line without `thirteenth` lines has only `salary` (= the net), as now.
- **Idempotency keys:**
  - The `salary` purpose keeps `origin_id = run_employees.id`.
  - The `thirteenth_first` purpose uses `origin_id = UUIDv5(PAYROLL_ADJUSTMENT_NAMESPACE, run_employee_id ‖ ":thirteenth_first")`. The namespace is a fixed UUID constant in `payroll::enterprise`, with a test pinning one known value.
  - A vacation or advance line keeps `run_employees.id` for its 13th part (A5-3), because its vacation pay is never reconciled, so that line has a single purpose.
- **Port and API:**
  - The `PayrollNetPay` port takes the purpose: `net_pay(company_id, partner_id, run_employee_id, purpose)`. It answers 422 `invalid` "Esta linha não tem 13º" when the purpose doesn't exist on the line.
  - Each `net-adjustments` item gains `purpose` (default `salary`).
  - The reconciliation rows already separate salary and 1st-installment rows, so each row sends its own purpose.
- **Dependency:** finance needs no schema change (`origin_id` is just a UUID). The `uuid` crate's `v5` feature is a manifest change, made by the wave's owner of the shared file.
- **Tests:**
  - A monthly line of 3.000,00 net with a `thirteenth` line of 1.000,00 → the salary row compares 2.000,00, and the 1st-installment row compares 1.000,00.
  - Both rows are launched in one request, giving two payments with distinct `origin_id`s.
  - A second confirm of either answers 409 `already_adjusted`.
