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
