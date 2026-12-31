import { z } from "zod";

import { DATE_MESSAGES, isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { formatCalendarDate } from "@/lib/formatters";
import { addDays } from "@/lib/period";
import { formatQuantity, type QuantityUnit } from "@/lib/units";
import { isCalendarDate } from "@/lib/validators";
import { valueOf } from "@/lib/grain-value";

export const CHARGE_MAX_DAYS = 365;

export const CHARGE_MESSAGES = {
  quantity: "Informe a quantidade.",
  quantityPositive: "Informe uma quantidade maior que zero.",
  price: "Informe o preço por saca.",
  pricePositive: "Informe um valor maior que zero.",
  valueTooSmall: "O valor da cobrança fica abaixo de R$ 0,01. Aumente a quantidade ou o preço.",
  due: "Informe o vencimento.",
  dueBeforeToday: "O vencimento não pode ser antes de hoje.",
};

export function exceedsDebtMessage(open: number, unit: QuantityUnit = "sc"): string {
  return `A quantidade passa da dívida em aberto: ${formatQuantity(open, unit)}.`;
}

export function dueTooLateMessage(latest: string): string {
  return `O vencimento passa de 1 ano. Escolha uma data até ${formatCalendarDate(latest)}.`;
}

export type ChargeFormInput = {
  quantity: NumberFieldValue;
  price: NumberFieldValue;
  due_on: string;
};

export type ChargeFormValues = {
  quantity: number;
  price_per_sack: number;
  due_on: string;
};

export function chargeFormSchema({ open, today, unit }: { open: number; today: string; unit?: QuantityUnit }) {
  const latest = addDays(today, CHARGE_MAX_DAYS);
  return z
    .object({
      quantity: z.custom<NumberFieldValue>(),
      price: z.custom<NumberFieldValue>(),
      due_on: z.string(),
    })
    .transform((values, context): ChargeFormValues => {
      let failed = false;
      const add = (path: keyof ChargeFormInput, message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path: [path], input: values[path] });
      };
      const { quantity, price } = values;
      if (quantity === null) add("quantity", CHARGE_MESSAGES.quantity);
      else if (isInvalidNumber(quantity)) add("quantity", quantity.invalid);
      else if (quantity <= 0) add("quantity", CHARGE_MESSAGES.quantityPositive);
      else if (quantity > open) add("quantity", exceedsDebtMessage(open, unit));
      if (price === null) add("price", CHARGE_MESSAGES.price);
      else if (isInvalidNumber(price)) add("price", price.invalid);
      else if (price <= 0) add("price", CHARGE_MESSAGES.pricePositive);
      else if (typeof quantity === "number" && quantity > 0 && valueOf(quantity, price) < 1) {
        add("price", CHARGE_MESSAGES.valueTooSmall);
      }
      const due = values.due_on.trim();
      if (due === "") add("due_on", CHARGE_MESSAGES.due);
      else if (!isCalendarDate(due)) add("due_on", DATE_MESSAGES.invalid);
      else if (due < today) add("due_on", CHARGE_MESSAGES.dueBeforeToday);
      else if (due > latest) add("due_on", dueTooLateMessage(latest));
      if (failed || typeof quantity !== "number" || typeof price !== "number") return z.NEVER;
      return { quantity, price_per_sack: price, due_on: due };
    });
}
