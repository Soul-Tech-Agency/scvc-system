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
