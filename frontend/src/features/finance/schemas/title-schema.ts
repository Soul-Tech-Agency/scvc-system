import { z } from "zod";

import { moneySchema, type NumberFieldValue } from "@/lib/form-schemas";

import type { InstallmentInput } from "../lib/installments";
import { TEXT_TOO_LONG, isTooLong } from "../lib/text-limits";
import {
  installmentIssues,
  installmentValues,
  type InstallmentValue,
} from "./installments-schema";

export const TITLE_MESSAGES = {
  description: "Informe a descrição.",
  partner: "Escolha o parceiro.",
  category: "Escolha a categoria.",
  total: "Informe o valor total.",
};

export type TitleFormInput = {
  description: string;
  partner: string | null;
  category: string | null;
  total: NumberFieldValue;
  installments: InstallmentInput[];
  planting: string | null;
  machine: string | null;
};

export type TitleFormValues = {
  description: string;
  partner: string | null;
  category: string;
  total: number | null;
  installments: InstallmentValue[] | null;
  planting: string | null;
  machine: string | null;
};

export type TitleSchemaOptions = {
  requirePartner: boolean;
  withInstallments: boolean;
  fixedTotal: number | null;
};

const totalSchema = moneySchema({ requiredMessage: TITLE_MESSAGES.total });

export function titleFormSchema({ requirePartner, withInstallments, fixedTotal }: TitleSchemaOptions) {
  return z
    .object({
      description: z.string(),
      partner: z.string().nullable(),
      category: z.string().nullable(),
      total: z.custom<NumberFieldValue>(),
      installments: z.array(z.custom<InstallmentInput>()),
      planting: z.string().nullable(),
      machine: z.string().nullable(),
    })
    .transform((values, context): TitleFormValues => {
      let failed = false;
      const add = (path: (string | number)[], message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path, input: values });
      };
      const description = values.description.trim();
      if (description === "") add(["description"], TITLE_MESSAGES.description);
      else if (isTooLong(description)) add(["description"], TEXT_TOO_LONG);
      if (requirePartner && values.partner === null) add(["partner"], TITLE_MESSAGES.partner);
      if (values.category === null) add(["category"], TITLE_MESSAGES.category);
      let total: number | null = fixedTotal;
      if (withInstallments && fixedTotal === null) {
        const parsed = totalSchema.safeParse(values.total);
        if (parsed.success) total = parsed.data;
        else add(["total"], parsed.error.issues[0]?.message ?? TITLE_MESSAGES.total);
      }
      if (withInstallments) {
        for (const issue of installmentIssues(values.installments, total)) {
          add(["installments", ...issue.path], issue.message);
        }
      }
      if (failed) return z.NEVER;
      return {
        description,
        partner: values.partner,
        category: values.category ?? "",
        total,
        installments: withInstallments ? installmentValues(values.installments) : null,
        planting: values.planting,
        machine: values.machine,
      };
    });
}
