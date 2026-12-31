import { z } from "zod";

import { addressSchema } from "@/lib/form-schemas";
import { onlyDigits } from "@/lib/masks";

import { asPaymentMeans, asTaxRegime, type TaxRegime } from "../lib/labels";
import { LAST_NUMBER_MAX, NUMBERING_TEXTS, SERIES_MAX } from "../lib/numbering-texts";

export const ISSUER_NAME_MAX_LENGTH = 60;

export type IssuerDocumentKind = "cnpj" | "cpf";

export const ISSUER_MESSAGES = {
  legalNameCnpj: "Informe a razão social.",
  legalNameCpf: "Informe o nome do produtor.",
  stateRegistration: "Informe a inscrição estadual. Use só números.",
  taxRegime: "Escolha o regime tributário.",
  series: NUMBERING_TEXTS.seriesInvalid,
  lastNumber: NUMBERING_TEXTS.lastNumberInvalid,
} as const;

export function parseWholeNumber(raw: string, max: number): number | null | undefined {
  const digits = raw.trim();
  if (digits === "") return null;
  const value = /^\d+$/.test(digits) ? Number(digits) : Number.NaN;
  return Number.isSafeInteger(value) && value <= max ? value : undefined;
}

function optionalWholeNumber(message: string, max: number, kept: number | null = null) {
  return z.string().transform((raw, context): number | null => {
    const value = parseWholeNumber(raw, Number.MAX_SAFE_INTEGER);
    if (value !== undefined && value !== null && (value <= max || value === kept)) return value;
    if (value === null) return null;
    context.addIssue({ code: "custom", message, input: raw });
    return z.NEVER;
  });
}

export function seriesChanged(series: number | null | undefined, storedSeries: number | null): boolean {
  return storedSeries !== null && series != null && series !== storedSeries;
}

export function issuerSchema(
  kind: IssuerDocumentKind,
  storedSeries: number | null = null,
  storedLastHomologation: number | null = null,
  storedLastProduction: number | null = null,
) {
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
    payment_means: z.string().nullable().transform(asPaymentMeans),
    address: addressSchema(),
    series: optionalWholeNumber(ISSUER_MESSAGES.series, SERIES_MAX, storedSeries),
    last_homologation_number: optionalWholeNumber(ISSUER_MESSAGES.lastNumber, LAST_NUMBER_MAX, storedLastHomologation),
    last_production_number: optionalWholeNumber(ISSUER_MESSAGES.lastNumber, LAST_NUMBER_MAX, storedLastProduction),
  }).superRefine(
    (values, context) => {
      if (typeof values.series !== "number" || !seriesChanged(values.series, storedSeries)) return;
      for (const key of ["last_homologation_number", "last_production_number"] as const) {
        const value: unknown = values[key];
        if (typeof value === "number" && value > LAST_NUMBER_MAX) {
          context.addIssue({ code: "custom", message: ISSUER_MESSAGES.lastNumber, path: [key] });
        }
      }
    },
    { when: () => true },
  );
}

export type IssuerInput = z.input<ReturnType<typeof issuerSchema>>;
export type IssuerValues = z.output<ReturnType<typeof issuerSchema>>;
