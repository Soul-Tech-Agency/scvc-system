import { z } from "zod";

import type { ProducerWithholdingTax, UpdateProducerWithholdingsBody } from "../api/withholdings";

export const SETTING_CHOICES = ["default", "withheld", "payroll"] as const;
export type SettingChoice = (typeof SETTING_CHOICES)[number];

export type ProducerWithholdingFormInput = { taxes: { tax_id: string; choice: SettingChoice }[] };

export const producerWithholdingSchema = z.object({
  taxes: z.array(z.object({ tax_id: z.string(), choice: z.enum(SETTING_CHOICES) })),
});

export function choiceOfSetting(setting: boolean | null): SettingChoice {
  if (setting === true) return "withheld";
  if (setting === false) return "payroll";
  return "default";
}

export function settingOfChoice(choice: SettingChoice): boolean | null {
  if (choice === "withheld") return true;
  if (choice === "payroll") return false;
  return null;
}

export function producerWithholdingDefaults(taxes: readonly ProducerWithholdingTax[]): ProducerWithholdingFormInput {
  return { taxes: taxes.map((tax) => ({ tax_id: tax.tax_id, choice: choiceOfSetting(tax.setting) })) };
}

export function changedSettings(
  taxes: readonly ProducerWithholdingTax[],
  values: ProducerWithholdingFormInput,
): UpdateProducerWithholdingsBody {
  const before = new Map(taxes.map((tax) => [tax.tax_id, choiceOfSetting(tax.setting)]));
  return {
    taxes: values.taxes
      .filter((row) => before.has(row.tax_id) && before.get(row.tax_id) !== row.choice)
      .map((row) => ({ tax_id: row.tax_id, withheld: settingOfChoice(row.choice) })),
  };
}
