import type {
  ChargeProfileData,
  DraftEmployeeData,
  RubricData,
  RunData,
  RunEmployeeData,
  RunListMeta,
  RunSummaryData,
} from "@/features/payroll/api/types";

export function aChargeProfile(overrides: Partial<ChargeProfileData> = {}): ChargeProfileData {
  return {
    id: "01960000-0000-7000-8000-00000000c001",
    valid_from: "2026-01-01",
    valid_to: null,
    employer_type: "rural_individual",
    tax_regime: "rural_individual",
    fpas: "604",
    employer_inss_rate: 0,
    rat_rate: 0,
    fap_factor: 10_000,
    rat_adjusted: 0,
    fgts_rate: 800,
    fgts_rounding: "truncate",
    inss_substitution: "funrural",
    third_parties: [
      { entity: "salario_educacao", rate: 250 },
      { entity: "incra", rate: 20 },
    ],
    third_parties_total: 270,
    notes: null,
    confirmed: false,
    confirmed_at: null,
    superseded: false,
    created_at: "2026-11-06T12:00:00Z",
    ...overrides,
  };
}

export function aRubric(overrides: Partial<RubricData> = {}): RubricData {
  return {
    id: "01960000-0000-7000-8000-00000000r150",
    code: "150",
    description: "Horas extras 50%",
    nature: "earning",
    in_inss_base: true,
    in_fgts_base: true,
    in_irrf_base: true,
    management_category: "overtime",
    in_provision_average: true,
    active: true,
    usage_count: 3,
    version: 1,
    created_at: "2026-11-06T12:00:00Z",
    ...overrides,
  };
}

export function aRunSummary(overrides: Partial<RunSummaryData> = {}): RunSummaryData {
  return {
    id: "01960000-0000-7000-8000-00000000f009",
    competence: "2026-09-01",
    run_type: "monthly",
    label: null,
    current_number: 1,
    void: false,
    employees: 5,
    totals: { earnings: 1_340_210, deductions: 169_002, net: 1_171_208 },
    reported: { earnings: 1_340_210, deductions: 169_002, net: 1_171_208 },
    totals_status: "matches",
    created_at: "2026-10-05T12:00:00Z",
    ...overrides,
  };
}

export function aRunMeta(overrides: Partial<RunListMeta> = {}): RunListMeta {
  return { page: 1, per_page: 20, total: 0, missing_competences: [], counts: { total: 0, void: 0, differs: 0 }, ...overrides };
}

export function aRunEmployee(overrides: Partial<RunEmployeeData> = {}): RunEmployeeData {
  return {
    id: "01960000-0000-7000-8000-0000000e0001",
    employee_id: "01960000-0000-7000-8000-0000000e1001",
    partner_id: "01960000-0000-7000-8000-0000000e2001",
    employee_name: "Ana Souza",
    employee_purged: false,
    job_title: "Tratorista",
    base_salary: 310_000,
    monthly_hours: 22_000,
    inss_base: 326_875,
    fgts_base: 326_875,
    fgts_amount: 26_150,
    irrf_base: 292_875,
    totals: { earnings: 326_875, deductions: 34_000, net: 292_875 },
    lines: [
      { rubric_id: "01960000-0000-7000-8000-00000000r878", nature: "earning", reference: 30_000, amount: 310_000, position: 0 },
      { rubric_id: "01960000-0000-7000-8000-00000000r150", nature: "earning", reference: 12_500, amount: 16_875, position: 1 },
      { rubric_id: "01960000-0000-7000-8000-00000000r998", nature: "deduction", reference: null, amount: 34_000, position: 2 },
    ],
    ...overrides,
  };
}

export function aRunData(overrides: Partial<RunData> = {}): RunData {
  return {
    id: "01960000-0000-7000-8000-00000000f010",
    competence: "2026-10-01",
    run_type: "monthly",
    label: null,
    number: 1,
    current_number: 1,
    kind: "recorded",
    void: false,
    source: "manual",
    import_id: null,
    reason: null,
    totals: { earnings: 326_875, deductions: 34_000, net: 292_875 },
    reported: { earnings: 326_875, deductions: 34_000, net: 292_875 },
    totals_status: "matches",
    warnings: [],
    employees: [aRunEmployee()],
    created_by: "01960000-0000-7000-8000-0000000000a1",
    created_at: "2026-11-04T12:00:00Z",
    ...overrides,
  };
}

export function aDraftEmployee(overrides: Partial<DraftEmployeeData> = {}): DraftEmployeeData {
  return {
    employee_id: "01960000-0000-7000-8000-0000000e1001",
    partner_id: "01960000-0000-7000-8000-0000000e2001",
    employee_name: "Ana Souza",
    employee_purged: false,
    job_title: "Tratorista",
    base_salary: 310_000,
    monthly_hours: 22_000,
    ...overrides,
  };
}
