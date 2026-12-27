import { z } from "zod";

import { DATE_MESSAGES, QUANTITY_MESSAGES, isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { formatQuantity } from "@/lib/units";
import { isCalendarDate } from "@/lib/validators";

import { priceIssue } from "./board-price-schema";
import { QUANTITY_UNITS, type ContractQuantityUnit } from "./contract-schema";

export const FIXATION_MESSAGES = {
  price: "Informe o preço por saca.",
  positive: "Informe um valor maior que zero.",
  date: "Informe a data da fixação.",
  future: "A data não pode ser no futuro.",
};

export function exceedsRemainingMessage(remaining: number): string {
  return `Passa do que falta fixar neste contrato: ${formatQuantity(remaining, "sc")}.`;
}

export type FixationFormInput = {
  quantity: NumberFieldValue;
  unit: ContractQuantityUnit;
  price: NumberFieldValue;
  date: string;
};

export type FixationFormValues = {
  quantity: number;
  price_per_sack: number;
  fixed_on: string;
};

export function quantityIssue(value: NumberFieldValue): string | null {
  if (value === null) return QUANTITY_MESSAGES.required;
  if (isInvalidNumber(value)) return value.invalid;
  if (value <= 0) return QUANTITY_MESSAGES.positive;
  return null;
}

export function fixationFormSchema({ remaining, today }: { remaining: number | null; today: string }) {
  return z
    .object({
      quantity: z.custom<NumberFieldValue>(),
      unit: z.enum(QUANTITY_UNITS),
      price: z.custom<NumberFieldValue>(),
      date: z.string(),
    })
    .transform((values, context): FixationFormValues => {
      let failed = false;
      const add = (path: keyof FixationFormInput, message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path: [path], input: values[path] });
      };
      const quantity = quantityIssue(values.quantity);
      if (quantity) add("quantity", quantity);
      else if (typeof values.quantity === "number" && remaining !== null && values.quantity > remaining) {
        add("quantity", exceedsRemainingMessage(remaining));
      }
      const price = priceIssue(values.price, FIXATION_MESSAGES.price, FIXATION_MESSAGES.positive);
      if (price) add("price", price);
      const date = values.date.trim();
      if (date === "") add("date", FIXATION_MESSAGES.date);
      else if (!isCalendarDate(date)) add("date", DATE_MESSAGES.invalid);
      else if (date > today) add("date", FIXATION_MESSAGES.future);
      if (failed || typeof values.quantity !== "number" || typeof values.price !== "number") return z.NEVER;
      return { quantity: values.quantity, price_per_sack: values.price, fixed_on: date };
    });
}
