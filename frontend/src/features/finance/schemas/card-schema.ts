import { z } from "zod";

import { nameSchema } from "@/lib/form-schemas";

export const CARD_MESSAGES = {
  name: "Informe o nome do cartão.",
  brand: "Informe a bandeira do cartão.",
  brandDigits: "A bandeira não pode ter números.",
  lastDigits: "Informe os 4 últimos dígitos do cartão.",
  fullNumber: "Não digite o número inteiro do cartão. Use só os 4 últimos dígitos.",
  account: "Escolha a conta do débito.",
};

export const cardFormSchema = z.object({
  name: nameSchema({ requiredMessage: CARD_MESSAGES.name }),
  brand: nameSchema({ requiredMessage: CARD_MESSAGES.brand }).refine((brand) => !/\p{N}/u.test(brand), {
    message: CARD_MESSAGES.brandDigits,
  }),
  last_digits: z
    .string()
    .trim()
    .superRefine((digits, context) => {
      if (/^\d{4}$/.test(digits)) return;
      const typed = digits.replace(/\D/g, "").length;
      context.addIssue({
        code: "custom",
        message: typed > 4 ? CARD_MESSAGES.fullNumber : CARD_MESSAGES.lastDigits,
      });
    }),
  bank_account_id: z
    .string()
    .nullable()
    .transform((account, context) => {
      if (account !== null) return account;
      context.addIssue({ code: "custom", message: CARD_MESSAGES.account });
      return z.NEVER;
    }),
});

export type CardFormInput = {
  name: string;
  brand: string;
  last_digits: string;
  bank_account_id: string | null;
};

export type CardFormValues = z.output<typeof cardFormSchema>;
