import { z } from "zod";

import {
  dateSchema,
  moneySchema,
  monthSchema,
  nameSchema,
  optionalMoneySchema,
  type NumberFieldValue,
} from "@/lib/form-schemas";

export const CARD_MESSAGES = {
  name: "Informe o nome do cartão.",
  brand: "Informe a bandeira do cartão.",
  brandDigits: "A bandeira não pode ter números.",
  lastDigits: "Informe os 4 últimos dígitos do cartão.",
  fullNumber: "Não digite o número inteiro do cartão. Use só os 4 últimos dígitos.",
  account: "Escolha a conta do débito.",
  billAccount: "Escolha a conta que paga a fatura.",
  day: "Informe um dia de 1 a 31.",
  repeatedBill: "Esta fatura já foi informada.",
};

export const MAX_OPENING_BILLS = 99;

export type CardKind = "debit" | "credit";

export function bankAccountSchema(message: string) {
  return z
    .string()
    .nullable()
    .transform((account, context) => {
      if (account !== null) return account;
      context.addIssue({ code: "custom", message });
      return z.NEVER;
    });
}

export const daySchema = z.string().transform((text, context) => {
  const day = /^\d{1,2}$/.test(text.trim()) ? Number(text.trim()) : 0;
  if (day >= 1 && day <= 31) return day;
  context.addIssue({ code: "custom", message: CARD_MESSAGES.day });
  return z.NEVER;
});

export function openingSchema(amountMessage?: string) {
  return z
    .array(z.object({ month: monthSchema(), amount: moneySchema({ requiredMessage: amountMessage }) }))
    .superRefine((bills, context) => {
      bills.forEach(({ month }, index) => {
        if (bills.findIndex((bill) => bill.month === month) === index) return;
        context.addIssue({ code: "custom", path: [index, "month"], message: CARD_MESSAGES.repeatedBill });
      });
    });
}

export const cardFields = {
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
};

const uncheckedCreditFields = {
  closing_day: z.string(),
  due_day: z.string(),
  limit: z.custom<NumberFieldValue>(),
  controlled_from: z.string(),
  opening: z.array(z.custom<CardFormInput["opening"][number]>()),
};

export const cardFormSchema = z.discriminatedUnion("kind", [
  z.object({
    kind: z.literal("debit"),
    ...cardFields,
    ...uncheckedCreditFields,
    bank_account_id: bankAccountSchema(CARD_MESSAGES.account),
  }),
  z.object({
    kind: z.literal("credit"),
    ...cardFields,
    bank_account_id: bankAccountSchema(CARD_MESSAGES.billAccount),
    closing_day: daySchema,
    due_day: daySchema,
    limit: optionalMoneySchema(),
    controlled_from: dateSchema(),
    opening: openingSchema(),
  }),
]);

export type CardFormInput = {
  kind: CardKind;
  name: string;
  brand: string;
  last_digits: string;
  bank_account_id: string | null;
  closing_day: string;
  due_day: string;
  limit: NumberFieldValue;
  controlled_from: string;
  opening: { month: string; amount: NumberFieldValue }[];
};

export type CardFormValues = z.output<typeof cardFormSchema>;
export type CreditCardFormValues = Extract<CardFormValues, { kind: "credit" }>;
