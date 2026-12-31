import { z } from "zod";

import type { ProducerWithholdingTax, UpdateProducerWithholdingsBody } from "../api/withholdings";
import { WITHHOLDING_MESSAGES, withholdingReasonIssue } from "../lib/withholdings";

export const SETTING_CHOICES = ["default", "withheld", "payroll"] as const;
export type SettingChoice = (typeof SETTING_CHOICES)[number];

export type ProducerWithholdingFormInput = {
  taxes: { tax_id: string; choice: SettingChoice }[];
  reason: string;
};

export function producerWithholdingSchema(taxes: readonly ProducerWithholdingTax[]) {
  return z
    .object({
      taxes: z.array(z.object({ tax_id: z.string(), choice: z.enum(SETTING_CHOICES) })),
      reason: z.string(),
    })
    .superRefine((values, context) => {
      if (!leavesWithoutTax(taxes, values.taxes)) return;
      const message = withholdingReasonIssue(values.reason, WITHHOLDING_MESSAGES.producerStopped);
      if (message) context.addIssue({ code: "custom", message, path: ["reason"], input: values });
    });
}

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
  return { taxes: taxes.map((tax) => ({ tax_id: tax.tax_id, choice: choiceOfSetting(tax.setting) })), reason: "" };
}

export function leavesWithoutTax(
  taxes: readonly ProducerWithholdingTax[],
  rows: ProducerWithholdingFormInput["taxes"],
): boolean {
  const saved = new Map(taxes.map((tax) => [tax.tax_id, tax]));
  return rows.some((row) => {
    const tax = saved.get(row.tax_id);
    if (!tax || choiceOfSetting(tax.setting) === row.choice) return false;
    if (row.choice === "payroll") return true;
    return row.choice === "default" && !tax.withheld_by_default && tax.setting === true;
  });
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
    ...(leavesWithoutTax(taxes, values.taxes) ? { withholding_reason: values.reason.trim() } : {}),
  };
}
