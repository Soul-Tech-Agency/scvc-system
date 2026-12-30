import { z } from "zod";

import { NAME_MAX_LENGTH, percentSchema, type PercentFieldValue } from "@/lib/form-schemas";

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
  withheldByDefault: WithheldByDefaultChoice | null;
  payee: string | null;
  dueDay: string;
  dueDayAdjustment: DueDayAdjustment;
  active: boolean;
};

export type WithholdingTaxFormValues = {
  name: string;
  rate: string;
  withheld_by_default: boolean;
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

export function withholdingTaxFormSchema({ payeeRequired }: { payeeRequired: boolean }) {
  return z
    .object({
      name: z.string(),
      rate: z.custom<PercentFieldValue>(),
      withheldByDefault: z.enum(WITHHELD_BY_DEFAULT).nullable(),
      payee: z.string().nullable(),
      dueDay: z.string(),
      dueDayAdjustment: z.enum(DUE_DAY_ADJUSTMENTS),
      active: z.boolean(),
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
      if (values.withheldByDefault === null) add("withheldByDefault", WITHHOLDING_TAX_MESSAGES.withheldByDefault);
      if (payeeRequired && values.payee === null) add("payee", WITHHOLDING_TAX_MESSAGES.payee);
      const dueDay = dueDayOf(values.dueDay);
      if (dueDay === null) add("dueDay", WITHHOLDING_TAX_MESSAGES.dueDay);
      if (failed || !rate.success || dueDay === null) return z.NEVER;
      return {
        name,
        rate: rate.data,
        withheld_by_default: values.withheldByDefault === "true",
        payee_id: values.payee,
        due_day: dueDay,
        due_day_adjustment: values.dueDayAdjustment,
        active: values.active,
      };
    });
}
