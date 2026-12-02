import { z } from "zod";

import { moneySchema, optionalMoneySchema, type NumberFieldValue } from "@/lib/form-schemas";

export const SETTINGS_MESSAGES = {
  fee: "Informe um valor de R$ 0,00 em diante.",
  markup: "Informe o acréscimo. Use R$ 0,00 se não houver.",
};

export type SettingsFormInput = { fee: NumberFieldValue; markup: NumberFieldValue };

export function settingsFormSchema({ feeRequired }: { feeRequired: boolean }) {
  return z.object({
    fee: optionalMoneySchema({ positive: false, requiredMessage: SETTINGS_MESSAGES.fee }).transform(
      (fee, context) => {
        if (feeRequired && fee === null) {
          context.addIssue({ code: "custom", message: SETTINGS_MESSAGES.fee, input: fee });
          return z.NEVER;
        }
        return fee;
      },
    ),
    markup: moneySchema({ positive: false, requiredMessage: SETTINGS_MESSAGES.markup }),
  });
}

export type SettingsFormValues = z.output<ReturnType<typeof settingsFormSchema>>;

export const MAX_SHAREHOLDERS = 50;

export const TERMS_MESSAGES = {
  term: "Informe um número inteiro de 0 a 365.",
  shareholders: "Informe no máximo 50 sócios.",
};

const termSchema = z
  .string()
  .trim()
  .refine((value) => value === "" || (/^\d{1,3}$/.test(value) && Number(value) <= 365), TERMS_MESSAGES.term)
  .transform((value) => (value === "" ? null : Number(value)));

export const termsFormSchema = z.object({ buyer: termSchema, producer: termSchema, shortfall: termSchema });

export type TermsFormInput = z.input<typeof termsFormSchema>;
export type TermsFormValues = z.output<typeof termsFormSchema>;
