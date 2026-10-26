import { z } from "zod";

import {
  isDecimalQuantityValue,
  isInvalidNumber,
  optionalMoneySchema,
  type DecimalQuantityValue,
  type NumberFieldValue,
} from "@/lib/form-schemas";
import { DECIMAL_QUANTITY_MESSAGES } from "@/lib/units";
import { isCalendarDate } from "@/lib/validators";

import { TEXT_MAX } from "../lib/labels";

export const MESSAGES = {
  tooLong: "Use no máximo 200 caracteres.",
  item: "Informe o item ou o serviço.",
  requestedBy: "Informe quem pediu.",
  invalidDate: "Data inválida. Use dd/mm/aaaa.",
  futureRequest: "A data do pedido não pode ser futura.",
  boughtOnRequired: "Informe a data da compra.",
  futureBought: "A data da compra não pode ser futura.",
  boughtBy: "Informe quem comprou.",
  store: "Informe a loja.",
  price: "Informe o preço do produto ou do serviço.",
  amount: "Informe o valor da compra.",
  reason: "Informe por que não escolheu o menor preço.",
  cancelReason: "Informe o motivo do cancelamento.",
};

const length = (text: string) => [...text.trim()].length;

export function requiredText(message: string) {
  return z.string().transform((raw, context) => {
    const value = raw.trim();
    if (value === "") {
      context.addIssue({ code: "custom", message, input: raw });
      return z.NEVER;
    }
    if ([...value].length > TEXT_MAX) {
      context.addIssue({ code: "custom", message: MESSAGES.tooLong, input: raw });
      return z.NEVER;
    }
    return value;
  });
}

export const optionalText = z
  .string()
  .refine((text) => length(text) <= TEXT_MAX, MESSAGES.tooLong)
  .transform((text) => text.trim());

export function pastDate(today: string, future: string, required?: string) {
  return z
    .string()
    .refine((value) => value !== "" || !required, required ?? "")
    .refine((value) => value === "" || isCalendarDate(value), MESSAGES.invalidDate)
    .refine((value) => !isCalendarDate(value) || value <= today, future);
}

export const quantityWithUnit = z
  .custom<DecimalQuantityValue>(isDecimalQuantityValue, { error: DECIMAL_QUANTITY_MESSAGES.required })
  .transform((value, context) => {
    const { quantity, unit } = value;
    if (isInvalidNumber(quantity)) {
      context.addIssue({ code: "custom", message: quantity.invalid, input: value });
      return z.NEVER;
    }
    if (quantity === null || quantity === "" || !/[1-9]/.test(quantity)) {
      context.addIssue({ code: "custom", message: DECIMAL_QUANTITY_MESSAGES.required, input: value });
      return z.NEVER;
    }
    if (unit === null || unit === "") {
      context.addIssue({ code: "custom", message: DECIMAL_QUANTITY_MESSAGES.unit, input: value });
      return z.NEVER;
    }
    return { quantity, unit };
  });

export function requestSchema(today: string, bought = false) {
  return z.object({
    item: requiredText(MESSAGES.item),
    amount: quantityWithUnit,
    product_id: z.string().nullable(),
    requested_by: requiredText(MESSAGES.requestedBy),
    requested_on: pastDate(today, MESSAGES.futureRequest),
    notes: optionalText,
    bought_on: pastDate(today, MESSAGES.futureBought),
    bought_by: bought ? requiredText(MESSAGES.boughtBy) : z.string(),
  });
}

export type RequestInput = z.input<ReturnType<typeof requestSchema>>;
export type RequestValues = z.output<ReturnType<typeof requestSchema>>;

export const quoteSchema = z
  .object({
    store_name: z.string(),
    product_unit_price: z.custom<NumberFieldValue>(),
    service_unit_price: z.custom<NumberFieldValue>(),
  })
  .transform((values, context) => {
    const store = requiredText(MESSAGES.store).safeParse(values.store_name);
    if (!store.success) {
      context.addIssue({ code: "custom", message: store.error.issues[0]?.message ?? MESSAGES.store, path: ["store_name"] });
    }
    const product = optionalMoneySchema().safeParse(values.product_unit_price);
    const service = optionalMoneySchema().safeParse(values.service_unit_price);
    if (!product.success) {
      context.addIssue({ code: "custom", message: product.error.issues[0]?.message ?? MESSAGES.price, path: ["product_unit_price"] });
    }
    if (!service.success) {
      context.addIssue({ code: "custom", message: service.error.issues[0]?.message ?? MESSAGES.price, path: ["service_unit_price"] });
    }
    if (product.success && service.success && (product.data ?? 0) === 0 && (service.data ?? 0) === 0) {
      context.addIssue({ code: "custom", message: MESSAGES.price, path: ["product_unit_price"] });
    }
    if (!store.success || !product.success || !service.success) return z.NEVER;
    return { store_name: store.data, product_unit_price: product.data, service_unit_price: service.data };
  });

export type QuoteInput = z.input<typeof quoteSchema>;
export type QuoteValues = z.output<typeof quoteSchema>;
