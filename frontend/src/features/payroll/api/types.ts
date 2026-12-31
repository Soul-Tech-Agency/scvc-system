import type { components, operations } from "@/lib/api/schema";

type Schemas = components["schemas"];
type Narrow<T, V> = Omit<T, keyof V> & V;

export type ErrorBody = Schemas["ErrorBody"];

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

export type RunType = "monthly" | "vacation" | "thirteenth_first" | "thirteenth_second" | "termination" | "advance";
export type TotalsStatus = "matches" | "differs" | "void";
export type ImportStatus = "validated" | "failed" | "recorded";
export type ProblemSeverity = "error" | "warning";
export type ChargeStatus = "ok" | "divergent" | "no_guide" | "no_breakdown";
export type GuideKind = "fgts_digital" | "dctfweb_darf" | "darf_irrf" | "other";
export type GuideComponent =
  | "employer_inss"
  | "rat"
  | "third_parties"
  | "employee_inss"
  | "irrf"
  | "fgts"
  | "funrural_production"
  | "funrural_withheld"
  | "other_tax";

export type TotalsData = Schemas["TotalsData"];

export type ThirdPartyData = Narrow<Schemas["ThirdPartyData"], { entity: ThirdPartyEntity }>;
export type ChargeRatesBody = Schemas["ChargeRatesBody"];
export type CreateChargeProfileBody = Schemas["CreateChargeProfileBody"];
export type ChargeProfileData = Narrow<
  Schemas["ChargeProfileData"],
  {
    employer_type: EmployerType;
    tax_regime: TaxRegime;
    fgts_rounding: FgtsRounding;
    inss_substitution: InssSubstitution | null;
    third_parties: ThirdPartyData[];
  }
>;

export type RubricTermsBody = Schemas["RubricTermsBody"];
export type RegisterRubricBody = Schemas["RegisterRubricBody"];
export type UpdateRubricBody = Schemas["UpdateRubricBody"];
export type RubricData = Narrow<Schemas["RubricData"], { nature: RubricNature; management_category: ManagementCategory }>;

export type RunListQuery = NonNullable<operations["payroll_run_list"]["parameters"]["query"]>;
export type RunSummaryData = Narrow<Schemas["RunSummaryData"], { run_type: RunType; totals_status: TotalsStatus }>;
export type RunListMeta = Schemas["RunListMeta"];
export type RunListBody = { data: RunSummaryData[]; meta: RunListMeta };

export type RubricLineData = Narrow<Schemas["RubricLineData"], { nature: RubricNature }>;
export type RunEmployeeData = Narrow<Schemas["RunEmployeeData"], { lines: RubricLineData[] }>;
export type WarningData = Schemas["WarningData"];
export type RunData = Narrow<
  Schemas["RunData"],
  { run_type: RunType; totals_status: TotalsStatus; kind: "recorded" | "reversal"; employees: RunEmployeeData[] }
>;
export type VersionSummaryData = Schemas["VersionSummaryData"];
export type RunDocumentData = Schemas["RunDocumentData"];
export type RunDetailBody = Narrow<Schemas["RunDetailBody"], { data: RunData }>;
export type DraftEmployeeData = Schemas["DraftEmployeeData"];
export type EmployeeDiffData = Schemas["EmployeeDiffData"];
export type DiffBody = Schemas["DiffBody"];

export type RubricLineBody = Schemas["RubricLineBody"];
export type RunEmployeeBody = Schemas["RunEmployeeBody"];
export type RecordRunBody = Schemas["RecordRunBody"];
export type CorrectRunBody = Schemas["CorrectRunBody"];
export type ReverseRunBody = Schemas["ReverseRunBody"];

export type ProblemData = Narrow<Schemas["ProblemData"], { severity: ProblemSeverity }>;
export type ImportData = Narrow<Schemas["ImportData"], { run_type: RunType; status: ImportStatus; problems: ProblemData[] }>;
export type ValidatedImportBody = Narrow<Schemas["ValidatedImportBody"], { data: ImportData }>;
export type CommitImportBody = Schemas["CommitImportBody"];

export type ChargeGroupData = Narrow<Schemas["ChargeGroupData"], { status: ChargeStatus; cost_basis: "guide" | "estimate" }>;
export type WithholdingData = Schemas["WithholdingData"];
export type SocialSecurityData = Narrow<Schemas["SocialSecurityData"], { status: ChargeStatus; cost_basis: "guide" | "estimate" }>;
export type GuideData = Narrow<Schemas["GuideData"], { guide_kind: GuideKind }>;
export type ChargeGuideData = Narrow<Schemas["ChargeGuideData"], { guide: GuideData }>;
export type RecordGuideBody = Schemas["RecordGuideBody"];
export type UpdateGuideBody = Schemas["UpdateGuideBody"];
export type GuidePayableData = Schemas["GuidePayableData"];
export type RevenueCodeData = Narrow<Schemas["RevenueCodeData"], { component: GuideComponent }>;
export type RegisterRevenueCodeBody = Schemas["RegisterRevenueCodeBody"];
export type EmployeeFgtsData = Schemas["EmployeeFgtsData"];
export type ChargesData = Narrow<
  Schemas["ChargesData"],
  {
    fgts: ChargeGroupData;
    social_security: SocialSecurityData;
    social_security_thirteenth: SocialSecurityData | null;
    guides: ChargeGuideData[];
  }
>;
