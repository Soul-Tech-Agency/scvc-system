import { z } from "zod";

import { DATE_MESSAGES, isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { isCalendarDate, parseBrazilianDate } from "@/lib/validators";

import { brasiliaMoment, isTime, momentOf } from "../lib/moment";

export const BOARD_PRICE_MESSAGES = {
  product: "Escolha o produto.",
  price: "Informe o preço por saca.",
  positive: "Informe um valor maior que zero.",
  moment: "Informe a data e a hora.",
  time: "Hora inválida. Use hh:mm.",
  future: "A lousa não pode valer a partir de um horário que ainda não chegou.",
};

export type BoardPriceFormInput = {
  product: string | null;
  price: NumberFieldValue;
  date: string;
  time: string;
};

export type BoardPriceFormValues = {
  product_id: string;
  price_per_sack: number;
  effective_at: string;
};

export function calendarDateOf(text: string): string | null {
  const trimmed = text.trim();
  if (isCalendarDate(trimmed)) return trimmed;
  return parseBrazilianDate(trimmed);
}

export function priceIssue(value: NumberFieldValue, required: string, positive: string): string | null {
  if (value === null) return required;
  if (isInvalidNumber(value)) return value.invalid;
  if (value <= 0) return positive;
  return null;
}

export function boardPriceFormSchema(now: () => number) {
  return z
    .object({
      product: z.string().nullable(),
      price: z.custom<NumberFieldValue>(),
      date: z.string(),
      time: z.string(),
    })
    .transform((values, context): BoardPriceFormValues => {
      let failed = false;
      const add = (path: keyof BoardPriceFormInput, message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path: [path], input: values[path] });
      };
      if (values.product === null) add("product", BOARD_PRICE_MESSAGES.product);
      const price = priceIssue(values.price, BOARD_PRICE_MESSAGES.price, BOARD_PRICE_MESSAGES.positive);
      if (price) add("price", price);
      const dateText = values.date.trim();
      const time = values.time.trim();
      const date = dateText === "" ? null : calendarDateOf(dateText);
      if (dateText === "") add("date", BOARD_PRICE_MESSAGES.moment);
      else if (date === null) add("date", DATE_MESSAGES.invalid);
      if (time === "") {
        if (dateText !== "") add("time", BOARD_PRICE_MESSAGES.moment);
      } else if (!isTime(time)) {
        add("time", BOARD_PRICE_MESSAGES.time);
      } else if (date !== null && momentOf(date, time) > now()) {
        add("time", BOARD_PRICE_MESSAGES.future);
      }
      if (failed || date === null || typeof values.price !== "number") return z.NEVER;
      return {
        product_id: values.product ?? "",
        price_per_sack: values.price,
        effective_at: brasiliaMoment(date, time),
      };
    });
}
