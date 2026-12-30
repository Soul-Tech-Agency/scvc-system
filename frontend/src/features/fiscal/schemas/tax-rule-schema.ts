import { z } from "zod";

import { optionalNcmSchema } from "@/lib/form-schemas";
import { onlyDigits } from "@/lib/masks";

import { asDestination, type Destination } from "../lib/labels";
import {
  exemptionReasons,
  hasContributionRate,
  ibsCbsOptional,
  icmsFields,
  icmsOptional,
  sameRuleTaxes,
  type IbsCbsField,
  type RuleTaxesInput,
} from "../lib/rule-taxes";

export const TAX_RULE_NAME_MAX_LENGTH = 200;
export const NATURE_MAX_LENGTH = 60;
export const ADDITIONAL_INFO_MAX_LENGTH = 5_000;
export const CFOP_LENGTH = 4;
export const FISCAL_OPERATIONS = ["sale"] as const;

export type FiscalOperation = (typeof FISCAL_OPERATIONS)[number];

export const FISCAL_OPERATION_LABELS: Readonly<Record<FiscalOperation, string>> = {
  sale: "Venda",
};

export const TAX_RULE_MESSAGES = {
  operation: "Escolha a operação.",
  profile: "Escolha o tipo de cliente.",
  destination: "Escolha o destino.",
  name: "Informe o nome da regra.",
  nature: "Informe a natureza da operação.",
  cfop: "Informe o CFOP com 4 números.",
  icms: {
    cst: "Escolha o CST do ICMS.",
    origin: "Escolha a origem da mercadoria.",
    base_mode: "Escolha a modalidade da base de cálculo do ICMS.",
    base_reduction: "Informe o percentual de redução da base do ICMS.",
    rate: "Informe a alíquota do ICMS.",
    deferral: "Informe o percentual do diferimento do ICMS.",
    exemption_reason: "Escolha o motivo da desoneração do ICMS.",
  },
  pis: { cst: "Escolha o CST do PIS.", rate: "Informe a alíquota do PIS." },
  cofins: { cst: "Escolha o CST da COFINS.", rate: "Informe a alíquota da COFINS." },
  ibs_cbs: {
    cst: "Informe o CST do IBS e da CBS com 3 números.",
    class_code: "Informe a classificação tributária do IBS e da CBS com 6 números.",
    ibs_state_rate: "Informe a alíquota do IBS do estado.",
    ibs_municipal_rate: "Informe a alíquota do IBS do município.",
    cbs_rate: "Informe a alíquota da CBS.",
  },
  percent: "Informe um percentual de 0 a 100, com até 4 casas decimais. Exemplo: 1,2345.",
  benefit_code: "Informe 8 ou 10 letras maiúsculas e números, ou SEM CBENEF.",
} as const;

export function asFiscalOperation(value: unknown): FiscalOperation | null {
  return typeof value === "string" && (FISCAL_OPERATIONS as readonly string[]).includes(value)
    ? (value as FiscalOperation)
    : null;
}

function required(message: string) {
  return z
    .string()
    .transform((raw) => raw.trim())
    .pipe(z.string().min(1, { error: message }));
}

const PERCENT = /^\d{1,3}(,\d{1,4})?$/;
const BENEFIT_CODE = /^([A-Z0-9]{8}|[A-Z0-9]{10}|SEM CBENEF)$/;

function percentProblem(raw: string, missing: string, optional: boolean): string | null {
  const text = raw.trim();
  if (text === "") return optional ? null : missing;
  return PERCENT.test(text) && Number(text.replace(",", ".")) <= 100 ? null : TAX_RULE_MESSAGES.percent;
}

function ruleTaxesSchema(stored: RuleTaxesInput | null) {
  return z.custom<RuleTaxesInput>().superRefine((taxes, context) => {
    if (stored && sameRuleTaxes(taxes, stored)) return;
    const report = (path: string[], message: string | null) => {
      if (message) context.addIssue({ code: "custom", message, path });
    };
    for (const field of icmsFields(taxes.icms.cst)) {
      const missing = TAX_RULE_MESSAGES.icms[field];
      const optional = icmsOptional(field, taxes.icms);
      const isPercent = field === "base_reduction" || field === "rate" || field === "deferral";
      if (isPercent) report(["icms", field], percentProblem(taxes.icms[field], missing, optional));
      else if (!optional && taxes.icms[field] === "") report(["icms", field], missing);
    }
    const reason = taxes.icms.exemption_reason;
    if (
      icmsFields(taxes.icms.cst).includes("exemption_reason") &&
      reason !== "" &&
      !exemptionReasons(taxes.icms.cst).some((option) => option.value === reason)
    ) {
      report(["icms", "exemption_reason"], TAX_RULE_MESSAGES.icms.exemption_reason);
    }
    for (const tax of ["pis", "cofins"] as const) {
      const { cst, rate } = taxes[tax];
      if (cst === "") report([tax, "cst"], TAX_RULE_MESSAGES[tax].cst);
      if (hasContributionRate(cst)) report([tax, "rate"], percentProblem(rate, TAX_RULE_MESSAGES[tax].rate, false));
    }
    for (const [field, length] of [["cst", 3], ["class_code", 6]] as const) {
      const value = taxes.ibs_cbs[field];
      if (value.length !== length && !(value === "" && ibsCbsOptional(field, taxes.ibs_cbs))) {
        report(["ibs_cbs", field], TAX_RULE_MESSAGES.ibs_cbs[field]);
      }
    }
    for (const field of ["ibs_state_rate", "ibs_municipal_rate", "cbs_rate"] as const satisfies readonly IbsCbsField[]) {
      report(
        ["ibs_cbs", field],
        percentProblem(taxes.ibs_cbs[field], TAX_RULE_MESSAGES.ibs_cbs[field], ibsCbsOptional(field, taxes.ibs_cbs)),
      );
    }
    const benefitCode = taxes.benefit_code.trim();
    if (benefitCode !== "" && !BENEFIT_CODE.test(benefitCode)) report(["benefit_code"], TAX_RULE_MESSAGES.benefit_code);
  });
}

export const taxRuleSchema = (storedTaxes: RuleTaxesInput | null = null) => z.object({
  operation: z
    .string()
    .nullable()
    .transform((raw, context): FiscalOperation => {
      const operation = asFiscalOperation(raw);
      if (!operation) {
        context.addIssue({ code: "custom", message: TAX_RULE_MESSAGES.operation, input: raw });
        return z.NEVER;
      }
      return operation;
    }),
  profile_id: z
    .string()
    .nullable()
    .transform((raw, context) => {
      if (!raw) {
        context.addIssue({ code: "custom", message: TAX_RULE_MESSAGES.profile, input: raw });
        return z.NEVER;
      }
      return raw;
    }),
  destination: z
    .string()
    .nullable()
    .transform((raw, context): Destination => {
      const destination = asDestination(raw);
      if (!destination) {
        context.addIssue({ code: "custom", message: TAX_RULE_MESSAGES.destination, input: raw });
        return z.NEVER;
      }
      return destination;
    }),
  ncm: optionalNcmSchema(),
  name: required(TAX_RULE_MESSAGES.name),
  nature: required(TAX_RULE_MESSAGES.nature),
  cfop: z.string().transform((raw, context) => {
    const cfop = onlyDigits(raw);
    if (cfop.length !== CFOP_LENGTH) {
      context.addIssue({ code: "custom", message: TAX_RULE_MESSAGES.cfop, input: raw });
      return z.NEVER;
    }
    return cfop;
  }),
  additional_info: z.string().transform((raw) => (raw.trim() === "" ? null : raw)),
  taxes: ruleTaxesSchema(storedTaxes),
});

export type TaxRuleInput = z.input<ReturnType<typeof taxRuleSchema>>;
export type TaxRuleValues = z.output<ReturnType<typeof taxRuleSchema>>;
