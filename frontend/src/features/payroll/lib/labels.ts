import type {
  GuideComponent,
  GuideKind,
  RunType,
  EmployerType,
  ManagementCategory,
  RubricNature,
  TaxRegime,
  ThirdPartyEntity,
} from "../api/types";

export const EMPLOYER_TYPES: readonly EmployerType[] = ["rural_individual", "company"];

export const EMPLOYER_TYPE_LABELS: Record<EmployerType, string> = {
  rural_individual: "Produtor rural pessoa física",
  company: "Empresa",
};

export const TAX_REGIMES: readonly TaxRegime[] = ["lucro_real", "lucro_presumido", "simples", "rural_individual"];

export const TAX_REGIME_LABELS: Record<TaxRegime, string> = {
  lucro_real: "Lucro Real",
  lucro_presumido: "Lucro Presumido",
  simples: "Simples Nacional",
  rural_individual: "Pessoa física (produtor rural)",
};

export const THIRD_PARTY_ENTITIES: readonly ThirdPartyEntity[] = [
  "salario_educacao",
  "incra",
  "senai",
  "sesi",
  "senac",
  "sesc",
  "sebrae",
  "senar",
  "sest",
  "senat",
  "dpc",
  "fundo_aeroviario",
  "other",
];

export const THIRD_PARTY_LABELS: Record<ThirdPartyEntity, string> = {
  salario_educacao: "Salário-educação",
  incra: "INCRA",
  senai: "SENAI",
  sesi: "SESI",
  senac: "SENAC",
  sesc: "SESC",
  sebrae: "SEBRAE",
  senar: "SENAR",
  sest: "SEST",
  senat: "SENAT",
  dpc: "DPC",
  fundo_aeroviario: "Fundo Aeroviário",
  other: "Outras entidades",
};

export const RUBRIC_NATURES: readonly RubricNature[] = ["earning", "deduction", "informative"];

export const RUBRIC_NATURE_LABELS: Record<RubricNature, string> = {
  earning: "Provento",
  deduction: "Desconto",
  informative: "Informativa",
};

export const RUBRIC_NATURE_HINTS: Record<RubricNature, string> = {
  earning: "Soma ao que o funcionário recebe.",
  deduction: "Tira do que o funcionário recebe.",
  informative: "Só informa; não soma nem tira.",
};

export const MANAGEMENT_CATEGORIES: readonly ManagementCategory[] = [
  "salary",
  "overtime",
  "dsr",
  "vacation",
  "vacation_third",
  "advance",
  "bonus",
  "employee_inss",
  "irrf",
  "thirteenth",
  "termination",
  "other",
];

export const MANAGEMENT_CATEGORY_LABELS: Record<ManagementCategory, string> = {
  salary: "Salário",
  overtime: "Hora extra",
  dsr: "DSR",
  vacation: "Férias",
  vacation_third: "1/3 de férias",
  advance: "Adiantamento",
  bonus: "Gratificação",
  employee_inss: "INSS empregado",
  irrf: "IRRF",
  thirteenth: "13º salário",
  termination: "Rescisão",
  other: "Outros",
};

export function runCountText(count: number): string {
  if (count === 0) return "Nunca usada";
  return count === 1 ? "1 folha" : `${count} folhas`;
}

export function rubricCountText(count: number): string {
  return count === 1 ? "1 rubrica" : `${count} rubricas`;
}

export const GUIDE_KINDS: readonly GuideKind[] = ["fgts_digital", "dctfweb_darf", "darf_irrf", "other"];

export const GUIDE_KIND_LABELS: Record<GuideKind, string> = {
  fgts_digital: "FGTS Digital",
  dctfweb_darf: "DARF DCTFWeb",
  darf_irrf: "DARF IRRF",
  other: "Outra guia",
};

export const GUIDE_COMPONENTS: readonly GuideComponent[] = [
  "fgts",
  "employer_inss",
  "rat",
  "third_parties",
  "employee_inss",
  "irrf",
  "funrural_production",
  "funrural_withheld",
  "other_tax",
];

export const GUIDE_COMPONENT_LABELS: Record<GuideComponent, string> = {
  fgts: "FGTS",
  employer_inss: "INSS patronal",
  rat: "RAT",
  third_parties: "Terceiros",
  employee_inss: "INSS descontado dos funcionários",
  irrf: "IRRF retido dos funcionários",
  funrural_production: "Funrural da produção",
  funrural_withheld: "Funrural retido",
  other_tax: "Outro imposto",
};

export const RUN_TYPES: readonly RunType[] = [
  "monthly",
  "vacation",
  "thirteenth_first",
  "thirteenth_second",
  "termination",
  "advance",
];

export const RUN_TYPE_LABELS: Record<RunType, string> = {
  monthly: "Mensal",
  vacation: "Férias",
  thirteenth_first: "13º (1ª parcela)",
  thirteenth_second: "13º (2ª parcela)",
  termination: "Rescisão",
  advance: "Adiantamento",
};

export function payrollRunCountText(count: number): string {
  return count === 1 ? "1 folha" : `${count} folhas`;
}

export const COST_CENTER_KIND_LABELS: Record<string, string> = {
  field: "Talhão",
  machine: "Máquina",
  silo: "Silo",
  administrative: "Administrativo",
};

export function sectorCountText(count: number): string {
  return count === 1 ? "1 setor" : `${count} setores`;
}
