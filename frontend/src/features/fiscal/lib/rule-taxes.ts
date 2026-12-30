export type TaxOption = { value: string; label: string };

export type RuleTaxesInput = {
  icms: {
    cst: string;
    origin: string;
    base_mode: string;
    base_reduction: string;
    rate: string;
    deferral: string;
    exemption_reason: string;
  };
  pis: { cst: string; rate: string };
  cofins: { cst: string; rate: string };
  ibs_cbs: {
    cst: string;
    class_code: string;
    ibs_state_rate: string;
    ibs_municipal_rate: string;
    cbs_rate: string;
  };
  benefit_code: string;
};

export type IcmsField = keyof RuleTaxesInput["icms"];
export type IbsCbsField = keyof RuleTaxesInput["ibs_cbs"];
export type TaxFieldPath =
  | `taxes.icms.${IcmsField}`
  | `taxes.pis.${keyof RuleTaxesInput["pis"]}`
  | `taxes.cofins.${keyof RuleTaxesInput["cofins"]}`
  | `taxes.ibs_cbs.${IbsCbsField}`
  | "taxes.benefit_code";

export const TAX_FIELD_LABELS: Readonly<Record<TaxFieldPath, string>> = {
  "taxes.icms.cst": "CST do ICMS",
  "taxes.icms.origin": "Origem da mercadoria",
  "taxes.icms.base_mode": "Modalidade da base de cálculo do ICMS",
  "taxes.icms.base_reduction": "Redução da base do ICMS",
  "taxes.icms.rate": "Alíquota do ICMS",
  "taxes.icms.deferral": "Diferimento do ICMS",
  "taxes.icms.exemption_reason": "Motivo da desoneração do ICMS",
  "taxes.pis.cst": "CST do PIS",
  "taxes.pis.rate": "Alíquota do PIS",
  "taxes.cofins.cst": "CST da COFINS",
  "taxes.cofins.rate": "Alíquota da COFINS",
  "taxes.ibs_cbs.cst": "CST do IBS e da CBS",
  "taxes.ibs_cbs.class_code": "Classificação tributária do IBS e da CBS",
  "taxes.ibs_cbs.ibs_state_rate": "Alíquota do IBS do estado",
  "taxes.ibs_cbs.ibs_municipal_rate": "Alíquota do IBS do município",
  "taxes.ibs_cbs.cbs_rate": "Alíquota da CBS",
  "taxes.benefit_code": "Código de benefício fiscal",
};

export const ICMS_CSTS: readonly TaxOption[] = [
  { value: "00", label: "Tributada integralmente" },
  { value: "20", label: "Com redução da base de cálculo" },
  { value: "40", label: "Isenta" },
  { value: "41", label: "Não tributada" },
  { value: "50", label: "Com suspensão" },
  { value: "51", label: "Com diferimento" },
  { value: "90", label: "Outras" },
];

export const ORIGINS: readonly TaxOption[] = [
  { value: "0", label: "Nacional, exceto as dos códigos 3, 4, 5 e 8" },
  { value: "1", label: "Estrangeira, importação direta, exceto a do código 6" },
  { value: "2", label: "Estrangeira, comprada no mercado interno, exceto a do código 7" },
  { value: "3", label: "Nacional, com conteúdo de importação acima de 40% e até 70%" },
  { value: "4", label: "Nacional, feita conforme os processos produtivos básicos" },
  { value: "5", label: "Nacional, com conteúdo de importação de até 40%" },
  { value: "6", label: "Estrangeira, importação direta, sem similar nacional" },
  { value: "7", label: "Estrangeira, comprada no mercado interno, sem similar nacional" },
  { value: "8", label: "Nacional, com conteúdo de importação acima de 70%" },
];

export const BASE_MODES: readonly TaxOption[] = [
  { value: "0", label: "Margem de valor agregado" },
  { value: "1", label: "Pauta" },
  { value: "2", label: "Preço tabelado máximo" },
  { value: "3", label: "Valor da operação" },
];

const EXEMPTION_REASONS: readonly TaxOption[] = [
  { value: "1", label: "Táxi" },
  { value: "3", label: "Uso na agropecuária" },
  { value: "4", label: "Frotista ou locadora" },
  { value: "5", label: "Diplomático ou consular" },
  { value: "6", label: "Utilitários e motocicletas da Amazônia Ocidental e de áreas de livre comércio" },
  { value: "7", label: "Suframa" },
  { value: "8", label: "Venda a órgão público" },
  { value: "9", label: "Outros" },
  { value: "10", label: "Pessoa com deficiência condutora" },
  { value: "11", label: "Pessoa com deficiência não condutora" },
  { value: "12", label: "Órgão de fomento e desenvolvimento agropecuário" },
  { value: "16", label: "Olimpíadas Rio 2016" },
  { value: "90", label: "Solicitado pelo Fisco" },
];

const REDUCTION_REASONS = ["3", "9", "12"];

export const CONTRIBUTION_CSTS: readonly TaxOption[] = [
  { value: "01", label: "Tributável, alíquota básica" },
  { value: "02", label: "Tributável, alíquota diferenciada" },
  { value: "04", label: "Monofásica, revenda a alíquota zero" },
  { value: "05", label: "Substituição tributária" },
  { value: "06", label: "Alíquota zero" },
  { value: "07", label: "Isenta da contribuição" },
  { value: "08", label: "Sem incidência da contribuição" },
  { value: "09", label: "Com suspensão da contribuição" },
  { value: "49", label: "Outras operações de saída" },
  { value: "50", label: "Com crédito, só receita tributada no mercado interno" },
  { value: "51", label: "Com crédito, só receita não tributada no mercado interno" },
  { value: "52", label: "Com crédito, só receita de exportação" },
  { value: "53", label: "Com crédito, receitas tributadas e não tributadas no mercado interno" },
  { value: "54", label: "Com crédito, receitas tributadas no mercado interno e de exportação" },
  { value: "55", label: "Com crédito, receitas não tributadas no mercado interno e de exportação" },
  { value: "56", label: "Com crédito, receitas tributadas e não tributadas no mercado interno e de exportação" },
  { value: "60", label: "Crédito presumido, só receita tributada no mercado interno" },
  { value: "61", label: "Crédito presumido, só receita não tributada no mercado interno" },
  { value: "62", label: "Crédito presumido, só receita de exportação" },
  { value: "63", label: "Crédito presumido, receitas tributadas e não tributadas no mercado interno" },
  { value: "64", label: "Crédito presumido, receitas tributadas no mercado interno e de exportação" },
  { value: "65", label: "Crédito presumido, receitas não tributadas no mercado interno e de exportação" },
  { value: "66", label: "Crédito presumido, receitas tributadas e não tributadas no mercado interno e de exportação" },
  { value: "67", label: "Crédito presumido, outras operações" },
  { value: "70", label: "Compra sem direito a crédito" },
  { value: "71", label: "Compra com isenção" },
  { value: "72", label: "Compra com suspensão" },
  { value: "73", label: "Compra a alíquota zero" },
  { value: "74", label: "Compra sem incidência da contribuição" },
  { value: "75", label: "Compra por substituição tributária" },
  { value: "98", label: "Outras operações de entrada" },
  { value: "99", label: "Outras operações" },
];

const UNTAXED_CONTRIBUTION_CSTS = ["04", "05", "06", "07", "08", "09"];
const WHOLE_BASE = ["00", "20"];
const OPTIONAL_BASE = ["51", "90"];
const IBS_CBS_FIELDS: readonly IbsCbsField[] = [
  "cst",
  "class_code",
  "ibs_state_rate",
  "ibs_municipal_rate",
  "cbs_rate",
];
const BASE_FIELDS = ["base_mode", "base_reduction", "rate", "deferral"] as const;

export function optionText(options: readonly TaxOption[], value: string): string {
  const option = options.find((item) => item.value === value);
  return option ? `${option.value} · ${option.label}` : value;
}

export function exemptionReasons(cst: string): readonly TaxOption[] {
  if (["40", "41", "50"].includes(cst)) return EXEMPTION_REASONS;
  return ["20", "90"].includes(cst)
    ? EXEMPTION_REASONS.filter((reason) => REDUCTION_REASONS.includes(reason.value))
    : [];
}

export function icmsFields(cst: string): readonly IcmsField[] {
  const base = WHOLE_BASE.includes(cst) || OPTIONAL_BASE.includes(cst);
  return [
    "cst",
    "origin",
    ...(base ? (["base_mode"] as const) : []),
    ...(["20", "90"].includes(cst) ? (["base_reduction"] as const) : []),
    ...(base ? (["rate"] as const) : []),
    ...(cst === "51" ? (["deferral"] as const) : []),
    ...(exemptionReasons(cst).length > 0 ? (["exemption_reason"] as const) : []),
  ];
}

function hasIcmsBase(icms: RuleTaxesInput["icms"]): boolean {
  const shown = icmsFields(icms.cst);
  return BASE_FIELDS.some((field) => shown.includes(field) && icms[field].trim() !== "");
}

export function goesOutWithCodeOnly(icms: RuleTaxesInput["icms"]): boolean {
  return OPTIONAL_BASE.includes(icms.cst) && !hasIcmsBase(icms);
}

export function icmsOptional(field: IcmsField, icms: RuleTaxesInput["icms"]): boolean {
  if (field === "exemption_reason") return true;
  if (field === "base_reduction") return icms.cst === "90";
  return (field === "base_mode" || field === "rate" || field === "deferral") && goesOutWithCodeOnly(icms);
}

export function hasContributionRate(cst: string): boolean {
  return cst !== "" && !UNTAXED_CONTRIBUTION_CSTS.includes(cst);
}

export function ibsCbsOptional(field: IbsCbsField, group: RuleTaxesInput["ibs_cbs"]): boolean {
  const filled = (fields: readonly IbsCbsField[]) => fields.some((name) => group[name].trim() !== "");
  return field === "cst" || field === "class_code"
    ? !filled(IBS_CBS_FIELDS)
    : !filled(["ibs_state_rate", "ibs_municipal_rate", "cbs_rate"]);
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

export function ruleTaxesInput(taxes: unknown): RuleTaxesInput {
  const text = (group: string, name?: string): string => {
    const first = isRecord(taxes) ? taxes[group] : null;
    const value = name === undefined ? first : isRecord(first) ? first[name] : null;
    return typeof value === "string" ? value : "";
  };
  const percent = (group: string, name: string) => text(group, name).replace(".", ",");
  return {
    icms: {
      cst: text("icms", "cst"),
      origin: text("icms", "origin"),
      base_mode: text("icms", "base_mode"),
      base_reduction: percent("icms", "base_reduction"),
      rate: percent("icms", "rate"),
      deferral: percent("icms", "deferral"),
      exemption_reason: text("icms", "exemption_reason"),
    },
    pis: { cst: text("pis", "cst"), rate: percent("pis", "rate") },
    cofins: { cst: text("cofins", "cst"), rate: percent("cofins", "rate") },
    ibs_cbs: {
      cst: text("ibs_cbs", "cst"),
      class_code: text("ibs_cbs", "class_code"),
      ibs_state_rate: percent("ibs_cbs", "ibs_state_rate"),
      ibs_municipal_rate: percent("ibs_cbs", "ibs_municipal_rate"),
      cbs_rate: percent("ibs_cbs", "cbs_rate"),
    },
    benefit_code: text("benefit_code"),
  };
}

function filledOnly(group: Record<string, string>, fields: readonly string[]): Record<string, string> {
  return Object.fromEntries(
    fields.flatMap((name) => {
      const value = (group[name] ?? "").trim();
      return value === "" ? [] : [[name, value.replace(",", ".")]];
    }),
  );
}

export function ruleTaxesBody(taxes: RuleTaxesInput): Record<string, never> {
  const contribution = (tax: RuleTaxesInput["pis"]) =>
    filledOnly(tax, hasContributionRate(tax.cst) ? ["cst", "rate"] : ["cst"]);
  const groups = {
    icms: filledOnly(taxes.icms, icmsFields(taxes.icms.cst)),
    pis: contribution(taxes.pis),
    cofins: contribution(taxes.cofins),
    ibs_cbs: filledOnly(taxes.ibs_cbs, IBS_CBS_FIELDS),
  };
  const benefitCode = taxes.benefit_code.trim();
  const body: Record<string, unknown> = {
    ...Object.fromEntries(Object.entries(groups).filter(([, group]) => Object.keys(group).length > 0)),
    ...(benefitCode === "" ? {} : { benefit_code: benefitCode }),
  };
  return body as Record<string, never>;
}

export function sameRuleTaxes(a: RuleTaxesInput, b: RuleTaxesInput): boolean {
  return JSON.stringify(ruleTaxesBody(a)) === JSON.stringify(ruleTaxesBody(b));
}

export function taxFieldLabel(field: string): string {
  return (TAX_FIELD_LABELS as Readonly<Record<string, string>>)[field] ?? "Tributos";
}
