import { z } from "zod";

import { isInvalidNumber, isPercentFieldValue, type PercentFieldValue } from "@/lib/form-schemas";
import { formatYearMonth, isYearMonth } from "@/lib/month";
import { rateHundredths } from "@/lib/percent";

import type { EmployerType, TaxRegime, ThirdPartyEntity } from "../api/types";
import { EMPLOYER_TYPES, TAX_REGIMES, THIRD_PARTY_ENTITIES } from "../lib/labels";
import { FAP_MAX, FAP_MIN, MAX_RATE, parseFap } from "../lib/rates";

export const CHARGE_PROFILE_MESSAGES = {
  month: "Informe o mês.",
  monthAfter: (latest: string) =>
    `Escolha um mês depois de ${formatYearMonth(latest)}, o início da vigência atual.`,
  employerType: "Escolha o tipo de empregador.",
  taxRegime: "Escolha o regime.",
  fpas: "Informe o FPAS com 3 números.",
  rate: "Informe o percentual.",
  rateRange: "Informe um valor de 0 a 100.",
  fap: "Informe o FAP.",
  fapRange: "Informe um valor de 0,5000 a 2,0000.",
  entity: "Informe o nome da entidade.",
  entityRepeated: "Já existe uma entidade com esse nome.",
};

function rateSchema() {
  return z
    .custom<PercentFieldValue>(isPercentFieldValue, { error: CHARGE_PROFILE_MESSAGES.rate })
    .transform((value, context): number => {
      if (value === null || value === "") {
        context.addIssue({ code: "custom", message: CHARGE_PROFILE_MESSAGES.rate, input: value });
        return z.NEVER;
      }
      const hundredths = isInvalidNumber(value) ? null : rateHundredths(value);
      if (hundredths === null || hundredths > MAX_RATE) {
        context.addIssue({ code: "custom", message: CHARGE_PROFILE_MESSAGES.rateRange, input: value });
        return z.NEVER;
      }
      return hundredths;
    });
}

const fapSchema = z.string().transform((text, context): number => {
  if (text.trim() === "") {
    context.addIssue({ code: "custom", message: CHARGE_PROFILE_MESSAGES.fap, input: text });
    return z.NEVER;
  }
  const value = parseFap(text);
  if (value === null || value < FAP_MIN || value > FAP_MAX) {
    context.addIssue({ code: "custom", message: CHARGE_PROFILE_MESSAGES.fapRange, input: text });
    return z.NEVER;
  }
  return value;
});

const thirdPartySchema = z.object({
  entity: z
    .string()
    .refine((value) => (THIRD_PARTY_ENTITIES as readonly string[]).includes(value), {
      error: CHARGE_PROFILE_MESSAGES.entity,
    })
    .transform((value) => value as ThirdPartyEntity),
  rate: rateSchema(),
});

export function chargeProfileSchema({ latestStart }: { latestStart: string | null }) {
  return z
    .object({
      valid_from: z.string().superRefine((value, context) => {
        if (!isYearMonth(value)) {
          context.addIssue({ code: "custom", message: CHARGE_PROFILE_MESSAGES.month });
        } else if (latestStart !== null && value <= latestStart) {
          context.addIssue({ code: "custom", message: CHARGE_PROFILE_MESSAGES.monthAfter(latestStart) });
        }
      }),
      employer_type: z
        .string()
        .nullable()
        .refine((value) => value !== null && (EMPLOYER_TYPES as readonly string[]).includes(value), {
          error: CHARGE_PROFILE_MESSAGES.employerType,
        })
        .transform((value) => value as EmployerType),
      tax_regime: z
        .string()
        .refine((value) => (TAX_REGIMES as readonly string[]).includes(value), {
          error: CHARGE_PROFILE_MESSAGES.taxRegime,
        })
        .transform((value) => value as TaxRegime),
      fpas: z.string().trim().regex(/^\d{3}$/, { error: CHARGE_PROFILE_MESSAGES.fpas }),
      employer_inss_rate: rateSchema(),
      funrural: z.boolean(),
      rat_rate: rateSchema(),
      fap_factor: fapSchema,
      third_parties: z
        .array(thirdPartySchema)
        .min(1, { error: CHARGE_PROFILE_MESSAGES.entity })
        .superRefine((lines, context) => {
          const seen = new Set<string>();
          lines.forEach((line, index) => {
            if (seen.has(line.entity)) {
              context.addIssue({ code: "custom", path: [index, "entity"], message: CHARGE_PROFILE_MESSAGES.entityRepeated });
            }
            seen.add(line.entity);
          });
        }),
      fgts_rate: rateSchema(),
    });
}

export type ChargeProfileInput = z.input<ReturnType<typeof chargeProfileSchema>>;
export type ChargeProfileValues = z.output<ReturnType<typeof chargeProfileSchema>>;
