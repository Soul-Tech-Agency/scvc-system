import { z } from "zod";

import { addressSchema } from "@/lib/form-schemas";
import { onlyDigits } from "@/lib/masks";

import { asTaxRegime, type TaxRegime } from "../lib/labels";

export const ISSUER_NAME_MAX_LENGTH = 60;
export const SERIES_MAX = 999;
export const NEXT_NUMBER_MAX = 999_999_999;

export type IssuerDocumentKind = "cnpj" | "cpf";

export const ISSUER_MESSAGES = {
  legalNameCnpj: "Informe a razão social.",
  legalNameCpf: "Informe o nome do produtor.",
  stateRegistration: "Informe a inscrição estadual. Use só números.",
  taxRegime: "Escolha o regime tributário.",
  series: "Informe a série, um número inteiro de 1 a 999.",
  nextNumber: "Informe o próximo número, um número inteiro de 1 a 999999999.",
} as const;

function wholeNumber(message: string, max: number) {
  return z.string().transform((raw, context) => {
    const digits = raw.trim();
    const value = /^\d+$/.test(digits) ? Number(digits) : Number.NaN;
    if (!Number.isSafeInteger(value) || value < 1 || value > max) {
      context.addIssue({ code: "custom", message, input: raw });
      return z.NEVER;
    }
    return value;
  });
}

export function issuerSchema(kind: IssuerDocumentKind) {
  const legalNameMessage = kind === "cpf" ? ISSUER_MESSAGES.legalNameCpf : ISSUER_MESSAGES.legalNameCnpj;
  return z.object({
    legal_name: z
      .string()
      .transform((raw) => raw.trim())
      .pipe(z.string().min(1, { error: legalNameMessage })),
    trade_name: z.string().transform((raw) => raw.trim() || null),
    state_registration: z
      .string()
      .transform((raw) => onlyDigits(raw))
      .pipe(z.string().min(1, { error: ISSUER_MESSAGES.stateRegistration })),
    tax_regime: z
      .string()
      .nullable()
      .transform((raw, context): TaxRegime => {
        const regime = asTaxRegime(raw);
        if (!regime) {
          context.addIssue({ code: "custom", message: ISSUER_MESSAGES.taxRegime, input: raw });
          return z.NEVER;
        }
        return regime;
      }),
    address: addressSchema(),
    series: wholeNumber(ISSUER_MESSAGES.series, SERIES_MAX),
    next_number: wholeNumber(ISSUER_MESSAGES.nextNumber, NEXT_NUMBER_MAX),
  });
}

export type IssuerInput = z.input<ReturnType<typeof issuerSchema>>;
export type IssuerValues = z.output<ReturnType<typeof issuerSchema>>;
