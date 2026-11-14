import type { ChargeProfileData, RubricData, RunListMeta, RunSummaryData } from "@/features/payroll/api/types";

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
