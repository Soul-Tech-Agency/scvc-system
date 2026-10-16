import { z } from "zod";

import { optionalNcmSchema } from "@/lib/form-schemas";
import { onlyDigits } from "@/lib/masks";

import { asDestination, type Destination } from "../lib/labels";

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

export const taxRuleSchema = z.object({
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
});

export type TaxRuleInput = z.input<typeof taxRuleSchema>;
export type TaxRuleValues = z.output<typeof taxRuleSchema>;
