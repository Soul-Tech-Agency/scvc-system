import { z } from "zod";

import { NAME_MAX_LENGTH, percentSchema, type PercentFieldValue } from "@/lib/form-schemas";
import { percentInputText } from "@/lib/percent";

import { WITHHOLDING_MESSAGES, withholdingReasonIssue } from "../lib/withholdings";

export const WITHHOLDING_TAX_MESSAGES = {
  name: "Informe o nome do imposto.",
  nameTooLong: "Use no máximo 200 caracteres.",
  withheldByDefault: "Escolha como as compras novas começam.",
  payee: "Escolha a quem o imposto é pago.",
  dueDay: "Informe um dia de 1 a 31.",
};

export const WITHHELD_BY_DEFAULT = ["true", "false"] as const;
export type WithheldByDefaultChoice = (typeof WITHHELD_BY_DEFAULT)[number];

export const DUE_DAY_ADJUSTMENTS = ["previous_business_day", "none"] as const;
export type DueDayAdjustment = (typeof DUE_DAY_ADJUSTMENTS)[number];

export function dueDayAdjustmentOf(value: string): DueDayAdjustment {
  return value === "none" ? "none" : "previous_business_day";
}

export type WithholdingTaxFormInput = {
  name: string;
  rate: PercentFieldValue;
  rateReason: string;
  withheldByDefault: WithheldByDefaultChoice | null;
  payee: string | null;
  dueDay: string;
  dueDayAdjustment: DueDayAdjustment;
  active: boolean;
  stopReason: string;
};

export type WithholdingTaxFormValues = {
  name: string;
  rate: string;
  rate_reason?: string;
  withheld_by_default: boolean;
  withholding_reason?: string;
  payee_id: string | null;
  due_day: number;
  due_day_adjustment: DueDayAdjustment;
  active: boolean;
};

const MAX_DUE_DAY = 31;

export function dueDayOf(text: string): number | null {
  const trimmed = text.trim();
  if (!/^\d{1,2}$/.test(trimmed)) return null;
  const day = Number(trimmed);
  return day >= 1 && day <= MAX_DUE_DAY ? day : null;
}

const rateField = percentSchema();

export function rateChanged(savedRate: string | null, rate: PercentFieldValue): boolean {
  return savedRate !== null && typeof rate === "string" && percentInputText(rate) !== percentInputText(savedRate);
}

export type SavedWithholding = { withheld_by_default: boolean; active: boolean };

export function stopsWithholding(
  saved: SavedWithholding | null,
  values: Pick<WithholdingTaxFormInput, "withheldByDefault" | "active">,
): boolean {
  if (saved === null) return false;
  return (saved.active && !values.active) || (saved.withheld_by_default && values.withheldByDefault === "false");
}

export function withholdingTaxFormSchema({
  payeeRequired,
  savedRate = null,
  saved = null,
}: {
  payeeRequired: boolean;
  savedRate?: string | null;
  saved?: SavedWithholding | null;
}) {
  return z
    .object({
      name: z.string(),
      rate: z.custom<PercentFieldValue>(),
      rateReason: z.string(),
      withheldByDefault: z.enum(WITHHELD_BY_DEFAULT).nullable(),
      payee: z.string().nullable(),
      dueDay: z.string(),
      dueDayAdjustment: z.enum(DUE_DAY_ADJUSTMENTS),
      active: z.boolean(),
      stopReason: z.string(),
    })
    .transform((values, context): WithholdingTaxFormValues => {
      let failed = false;
      const add = (path: string, message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path: [path], input: values });
      };
      const name = values.name.trim();
      if (name === "") add("name", WITHHOLDING_TAX_MESSAGES.name);
      else if ([...name].length > NAME_MAX_LENGTH) add("name", WITHHOLDING_TAX_MESSAGES.nameTooLong);
      const rate = rateField.safeParse(values.rate);
      if (!rate.success) add("rate", rate.error.issues[0]?.message ?? "");
      const changed = rate.success && rateChanged(savedRate, rate.data);
      const reasonIssue = changed ? withholdingReasonIssue(values.rateReason, WITHHOLDING_MESSAGES.rateChanged) : null;
      if (reasonIssue) add("rateReason", reasonIssue);
      if (values.withheldByDefault === null) add("withheldByDefault", WITHHOLDING_TAX_MESSAGES.withheldByDefault);
      if (payeeRequired && values.payee === null) add("payee", WITHHOLDING_TAX_MESSAGES.payee);
      const dueDay = dueDayOf(values.dueDay);
      if (dueDay === null) add("dueDay", WITHHOLDING_TAX_MESSAGES.dueDay);
      const stops = stopsWithholding(saved, values);
      const stopIssue = stops ? withholdingReasonIssue(values.stopReason, WITHHOLDING_MESSAGES.taxStopped) : null;
      if (stopIssue) add("stopReason", stopIssue);
      if (failed || !rate.success || dueDay === null) return z.NEVER;
      return {
        name,
        rate: rate.data,
        ...(changed ? { rate_reason: values.rateReason.trim() } : {}),
        withheld_by_default: values.withheldByDefault === "true",
        ...(stops ? { withholding_reason: values.stopReason.trim() } : {}),
        payee_id: values.payee,
        due_day: dueDay,
        due_day_adjustment: values.dueDayAdjustment,
        active: values.active,
      };
    });
}
