import { z } from "zod";

import type { NumberFieldValue } from "@/lib/form-schemas";

import { CARD_MESSAGES, bankAccountSchema, cardFields, daySchema, openingSchema } from "./card-schema";

export type CardPreviewInput = {
  kind: string;
  bank_account_id: string | null;
  brand: string;
  last_digits: string;
  closing_day: string;
  due_day: string;
  opening: { month: string; amount: NumberFieldValue }[];
};

export type CardPreviewValues = {
  kind: string;
  bank_account_id: string;
  brand: string;
  last_digits: string;
  closing_day: number;
  due_day: number;
  opening: { month: string; amount: number }[];
};

const ignoredOpening = z.array(z.custom<CardPreviewInput["opening"][number]>()).transform((): CardPreviewValues["opening"] => []);

export function cardPreviewSchema(hasStartingDebt: boolean) {
  return z.object({
    kind: z.string(),
    bank_account_id: bankAccountSchema(CARD_MESSAGES.billAccount),
    brand: cardFields.brand,
    last_digits: cardFields.last_digits,
    closing_day: daySchema,
    due_day: daySchema,
    opening: hasStartingDebt ? openingSchema("Informe o valor.") : ignoredOpening,
  });
}
