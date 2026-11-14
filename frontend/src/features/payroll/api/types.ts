export type ErrorBody = { error: { code: string; message: string; field: string | null } };

export type EmployerType = "rural_individual" | "company";
export type TaxRegime = "rural_individual" | "simples" | "lucro_presumido" | "lucro_real";
export type FgtsRounding = "truncate" | "half_up";
export type InssSubstitution = "funrural";
export type ThirdPartyEntity =
  | "salario_educacao"
  | "incra"
  | "senai"
  | "sesi"
  | "senac"
  | "sesc"
  | "sebrae"
  | "senar"
  | "sest"
  | "senat"
  | "dpc"
  | "fundo_aeroviario"
  | "other";

export type ThirdPartyData = { entity: ThirdPartyEntity; rate: number };

export type ChargeRatesBody = {
  employer_type: EmployerType;
  tax_regime: TaxRegime;
  fpas: string;
  employer_inss_rate: number;
  rat_rate: number;
  fap_factor: number;
  fgts_rate: number;
  fgts_rounding: FgtsRounding;
  inss_substitution: InssSubstitution | null;
  third_parties: ThirdPartyData[];
  notes: string | null;
};

export type CreateChargeProfileBody = ChargeRatesBody & { valid_from: string };

export type ChargeProfileData = {
  id: string;
  valid_from: string;
  valid_to: string | null;
  employer_type: EmployerType;
  tax_regime: TaxRegime;
  fpas: string;
  employer_inss_rate: number;
  rat_rate: number;
  fap_factor: number;
  rat_adjusted: number;
  fgts_rate: number;
  fgts_rounding: FgtsRounding;
  inss_substitution: InssSubstitution | null;
  third_parties: ThirdPartyData[];
  third_parties_total: number;
  notes: string | null;
  confirmed: boolean;
  confirmed_at: string | null;
  superseded: boolean;
  created_at: string;
};

export type RubricNature = "earning" | "deduction" | "informative";
export type ManagementCategory =
  | "salary"
  | "overtime"
  | "dsr"
  | "vacation"
  | "vacation_third"
  | "advance"
  | "bonus"
  | "employee_inss"
  | "irrf"
  | "thirteenth"
  | "termination"
  | "other";

export type RubricTermsBody = {
  description: string;
  nature: RubricNature;
  in_inss_base: boolean;
  in_fgts_base: boolean;
  in_irrf_base: boolean;
  management_category: ManagementCategory;
  in_provision_average?: boolean | null;
};

export type RegisterRubricBody = RubricTermsBody & { code: string };
export type UpdateRubricBody = RubricTermsBody & { version: number };
export type VersionBody = { version: number };

export type RubricData = {
  id: string;
  code: string;
  description: string;
  nature: RubricNature;
  in_inss_base: boolean;
  in_fgts_base: boolean;
  in_irrf_base: boolean;
  management_category: ManagementCategory;
  in_provision_average: boolean;
  active: boolean;
  usage_count: number;
  version: number;
  created_at: string;
};

export type RunType = "monthly" | "vacation" | "thirteenth_first" | "thirteenth_second" | "termination" | "advance";
export type TotalsStatus = "matches" | "differs" | "void";

export type TotalsData = { earnings: number; deductions: number; net: number };

export type RunSummaryData = {
  id: string;
  competence: string;
  run_type: RunType;
  label: string | null;
  current_number: number;
  void: boolean;
  employees: number;
  totals: TotalsData;
  reported: TotalsData | null;
  totals_status: TotalsStatus;
  created_at: string;
};

export type RunListMeta = {
  page: number;
  per_page: number;
  total: number;
  missing_competences: string[];
  counts: { total: number; void: number; differs: number };
};

export type RunListBody = { data: RunSummaryData[]; meta: RunListMeta };

export type RunListQuery = { from?: string; to?: string; run_type?: RunType; page?: number; per_page?: number };

export type ImportStatus = "validated" | "failed" | "recorded";
export type ProblemSeverity = "error" | "warning";

export type ProblemData = {
  row: number | null;
  column: string | null;
  code: string;
  severity: ProblemSeverity;
  message: string;
};

export type ImportData = {
  id: string;
  format: string;
  competence: string;
  run_type: RunType;
  status: ImportStatus;
  mapping: Record<string, string>;
  problems: ProblemData[];
  validated_at: string;
  expires_at: string;
};

export type ValidatedImportBody = {
  data: ImportData;
  detected: { encoding: string | null; separator: string | null; header: string[] };
  employees: number;
  totals: TotalsData;
};

export type CommitImportBody = {
  reported: TotalsData;
  label?: string | null;
  reason?: string | null;
  base_number?: number | null;
};

export type ReverseRunBody = { base_number: number; reason: string };

export type RubricLineBody = { rubric_id: string; reference: number | null; amount: number };

export type RunEmployeeBody = {
  employee_id: string;
  job_title: string | null;
  base_salary: number;
  monthly_hours: number;
  inss_base: number;
  fgts_base: number;
  fgts_amount: number;
  irrf_base: number;
  lines: RubricLineBody[];
};

export type RecordRunBody = {
  competence: string;
  run_type: RunType;
  label: string | null;
  reported: TotalsData;
  employees: RunEmployeeBody[];
};

export type CorrectRunBody = {
  base_number: number;
  reason: string;
  reported: TotalsData;
  employees: RunEmployeeBody[];
};

export type WarningData = {
  code: string;
  field: string | null;
  derived: number | null;
  reported: number | null;
  employee_id: string | null;
  rubric_id: string | null;
  count: number | null;
};

export type RubricLineData = {
  rubric_id: string;
  nature: RubricNature;
  reference: number | null;
  amount: number;
  position: number;
};

export type RunEmployeeData = {
  id: string;
  employee_id: string;
  partner_id: string;
  employee_name: string | null;
  employee_purged: boolean;
  job_title: string | null;
  base_salary: number;
  monthly_hours: number;
  inss_base: number;
  fgts_base: number;
  fgts_amount: number;
  irrf_base: number;
  totals: TotalsData;
  lines: RubricLineData[];
};

export type RunData = {
  id: string;
  competence: string;
  run_type: RunType;
  label: string | null;
  number: number;
  current_number: number;
  kind: "recorded" | "reversal";
  void: boolean;
  source: string;
  import_id: string | null;
  reason: string | null;
  totals: TotalsData;
  reported: TotalsData | null;
  totals_status: TotalsStatus;
  warnings: WarningData[];
  employees: RunEmployeeData[];
  created_by: string;
  created_at: string;
};

export type VersionSummaryData = {
  number: number;
  void: boolean;
  source: string;
  reason: string | null;
  reported: TotalsData | null;
  created_by: string;
  created_at: string;
};

export type RunDocumentData = {
  document_id: string;
  media_type: string;
  size_bytes: number;
  document_date: string | null;
  retain_until: string;
  purged: boolean;
  attached_by: string;
  attached_at: string;
};

export type RunDetailBody = { data: RunData; versions: VersionSummaryData[]; documents: RunDocumentData[] };

export type DraftEmployeeData = {
  employee_id: string;
  partner_id: string;
  employee_name: string | null;
  employee_purged: boolean;
  job_title: string;
  base_salary: number | null;
  monthly_hours: number | null;
};

export type EmployeeDiffData = {
  employee_id: string;
  partner_id: string;
  employee_name: string | null;
  employee_purged: boolean;
  change: string;
  fields: string[];
  before: TotalsData | null;
  after: TotalsData | null;
};

export type DiffBody = { number: number; against: number; data: EmployeeDiffData[] };

export type ChargeStatus = "ok" | "divergent" | "no_guide" | "no_breakdown";

export type ChargeGroupData = {
  estimated: number;
  actual: number | null;
  difference: number | null;
  status: ChargeStatus;
  cost_basis: "guide" | "estimate";
};

export type WithholdingData = { run: number; guide: number | null; divergent: boolean };

export type SocialSecurityData = {
  group: ChargeGroupData;
  employer_inss: number;
  rat: number;
  third_parties: number;
  employee_inss: WithholdingData;
  irrf: WithholdingData;
};

export type GuideKind = "fgts_digital" | "dctfweb_darf" | "darf_irrf" | "other";

export type GuideData = {
  id: string;
  competence: string;
  guide_kind: GuideKind;
  period: string;
  version: number;
  titles: { title_id: string; role: string }[];
  lines: { revenue_code_id: string; amount: number }[];
  created_at: string;
};

export type ChargeGuideData = {
  guide: GuideData;
  titles: { title_id: string; total: number | null; removed_in_finance: boolean; due_on: string | null }[];
  consistency: { role: string; titles: number; lines: number; consistent: boolean }[];
  no_breakdown: boolean;
};

export type EmployeeFgtsData = {
  employee_id: string;
  partner_id: string;
  employee_name: string | null;
  employee_purged: boolean;
  reported: number;
  estimated: number;
};

export type ChargesData = {
  competence: string;
  profile_missing: boolean;
  profile_valid_from?: string | null;
  fgts: ChargeGroupData;
  social_security: SocialSecurityData;
  social_security_thirteenth: SocialSecurityData | null;
  guides: ChargeGuideData[];
  fgts_by_employee: EmployeeFgtsData[] | null;
};

type Data<T> = { data: T };
type Json<T> = { content: { "application/json": T } };
type Headers = { [name: string]: unknown };

type Params<TPath, TQuery> = [TPath] extends [never]
  ? { query?: TQuery; header?: never; path?: never; cookie?: never }
  : { query?: TQuery; header?: never; path: TPath; cookie?: never };

type Body<T> = [T] extends [never] ? { requestBody?: never } : { requestBody: Json<T> };

type Operation<TPath, TQuery, TBody, TResponse, TStatus extends 200 | 201 = 200> = Body<TBody> & {
  parameters: Params<TPath, TQuery>;
  responses: { [status in TStatus]: { headers: Headers; content: { "application/json": TResponse } } } & {
    default: { headers: Headers; content: { "application/json": ErrorBody } };
  };
};

type IdPath = { id: string };

type FileOperation<TPath, TQuery> = Body<never> & {
  parameters: Params<TPath, TQuery>;
  responses: { 200: { headers: Headers; content: { "application/octet-stream": string } } } & {
    default: { headers: Headers; content: { "application/json": ErrorBody } };
  };
};

export type PayrollPaths = {
  "/payroll/charge-profiles": {
    get: Operation<never, { competence?: string }, never, Data<ChargeProfileData[]>>;
    post: Operation<never, never, CreateChargeProfileBody, Data<ChargeProfileData>, 201>;
  };
  "/payroll/charge-profiles/{id}": {
    patch: Operation<IdPath, never, ChargeRatesBody, Data<ChargeProfileData>>;
  };
  "/payroll/charge-profiles/{id}/confirm": {
    post: Operation<IdPath, never, never, Data<ChargeProfileData>>;
  };
  "/payroll/runs": {
    get: Operation<never, RunListQuery, never, RunListBody>;
    post: Operation<never, never, RecordRunBody, Data<RunData>, 201>;
  };
  "/payroll/runs/draft-defaults": {
    get: Operation<never, { competence: string; run_type: RunType }, never, Data<DraftEmployeeData[]>>;
  };
  "/payroll/runs/{id}": {
    get: Operation<IdPath, { version?: number }, never, RunDetailBody>;
  };
  "/payroll/runs/{id}/versions": {
    get: Operation<IdPath, never, never, Data<VersionSummaryData[]>>;
    post: Operation<IdPath, never, CorrectRunBody, Data<RunData>, 201>;
  };
  "/payroll/runs/{id}/versions/{number}/diff": {
    get: Operation<{ id: string; number: number }, { against?: number }, never, DiffBody>;
  };
  "/payroll/runs/{id}/reverse": {
    post: Operation<IdPath, never, ReverseRunBody, Data<RunData>, 201>;
  };
  "/payroll/import-template": {
    get: FileOperation<never, { format?: "csv" | "xlsx" }>;
  };
  "/payroll/documents/{id}/file": {
    get: FileOperation<IdPath, never>;
  };
  "/payroll/imports/{id}/commit": {
    post: Operation<IdPath, never, CommitImportBody, Data<RunData>>;
  };
  "/payroll/charges": {
    get: Operation<never, { competence: string }, never, Data<ChargesData>>;
  };
  "/payroll/rubrics": {
    get: Operation<never, { include_inactive?: boolean }, never, Data<RubricData[]>>;
    post: Operation<never, never, RegisterRubricBody, Data<RubricData>, 201>;
  };
  "/payroll/rubrics/{id}": {
    patch: Operation<IdPath, never, UpdateRubricBody, Data<RubricData>>;
  };
  "/payroll/rubrics/{id}/deactivate": {
    post: Operation<IdPath, never, VersionBody, Data<RubricData>>;
  };
  "/payroll/rubrics/{id}/reactivate": {
    post: Operation<IdPath, never, VersionBody, Data<RubricData>>;
  };
};
