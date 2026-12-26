import { z } from "zod";

import { dateSchema } from "@/lib/form-schemas";

export const PAID_BY_OTHER_MESSAGES = {
  installment: "Escolha a parcela.",
  paidOn: "Informe a data em que a pessoa pagou.",
  future: "A data não pode ser depois de hoje.",
  answer: "Responda se a companhia vai devolver este dinheiro.",
  label: "Escolha o cartão de outra pessoa.",
  name: "Informe o nome do cartão.",
  nameLength: "Use até 200 caracteres.",
  person: "Informe quem pagou.",
};

const MAX_NAME = 200;

export type PaidByOtherInput = {
  installment: string;
  paidOn: string;
  answer: string;
  label: string | null;
  newLabel: string | null;
  person: string | null;
};

export function paidByOtherSchema(today: string) {
  return z
    .object({
      installment: z.string().min(1, { error: PAID_BY_OTHER_MESSAGES.installment }),
      paidOn: dateSchema({ requiredMessage: PAID_BY_OTHER_MESSAGES.paidOn }).refine((date) => date <= today, {
        error: PAID_BY_OTHER_MESSAGES.future,
      }),
      answer: z.string().min(1, { error: PAID_BY_OTHER_MESSAGES.answer }),
      label: z.string().nullable(),
      newLabel: z.string().trim().nullable(),
      person: z.string().nullable(),
    })
    .refine(({ answer, label, newLabel }) => answer !== "no" || newLabel !== null || label !== null, {
      path: ["label"],
      error: PAID_BY_OTHER_MESSAGES.label,
      when: () => true,
    })
    .refine(({ answer, newLabel }) => answer !== "no" || newLabel !== "", {
      path: ["newLabel"],
      error: PAID_BY_OTHER_MESSAGES.name,
      when: () => true,
    })
    .refine(({ answer, newLabel }) => answer !== "no" || (newLabel ?? "").length <= MAX_NAME, {
      path: ["newLabel"],
      error: PAID_BY_OTHER_MESSAGES.nameLength,
      when: () => true,
    })
    .refine(({ answer, person }) => answer !== "yes" || person !== null, {
      path: ["person"],
      error: PAID_BY_OTHER_MESSAGES.person,
      when: () => true,
    });
}

export type PaidByOtherValues = z.output<ReturnType<typeof paidByOtherSchema>>;

export const labelNameSchema = z.object({
  name: z
    .string()
    .trim()
    .min(1, { error: PAID_BY_OTHER_MESSAGES.name })
    .max(MAX_NAME, { error: PAID_BY_OTHER_MESSAGES.nameLength }),
});

export type LabelNameInput = z.input<typeof labelNameSchema>;
export type LabelNameValues = z.output<typeof labelNameSchema>;
