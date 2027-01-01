import { z } from "zod";

import {
  isDecimalFieldValue,
  isDecimalQuantityValue,
  isInvalidNumber,
  optionalMoneySchema,
  type DecimalFieldValue,
  type DecimalQuantityValue,
  type NumberFieldValue,
} from "@/lib/form-schemas";
import { parseExternalUrl } from "@/lib/external-url";
import { DECIMAL_QUANTITY_MESSAGES } from "@/lib/units";
import { isCalendarDate } from "@/lib/validators";

import { LONG_TEXT_MAX, TEXT_MAX } from "../lib/labels";

export const MESSAGES = {
  tooLong: "Use no máximo 200 caracteres.",
  longTooLong: "Use no máximo 10.000 caracteres.",
  item: "Informe o item ou o serviço.",
  requestedBy: "Informe quem pediu.",
  invalidDate: "Data inválida. Use dd/mm/aaaa.",
  futureRequest: "A data do pedido não pode ser futura.",
  boughtOnRequired: "Informe a data da compra.",
  futureBought: "A data da compra não pode ser futura.",
  boughtBy: "Informe quem comprou.",
  store: "Informe a loja.",
  price: "Informe o preço por unidade.",
  link: "Cole um endereço que comece com http:// ou https://.",
  amount: "Informe o valor da compra.",
  reason: "Informe por que não escolheu o menor preço.",
  cancelReason: "Informe o motivo do cancelamento.",
  bill: "Preencha, ou deixe os três em branco.",
  stockBill: "Preencha, ou deixe tudo em branco.",
};

export const BILL_FIELDS = ["partner_id", "category_id", "due_on"] as const;

export const STOCK_BILL_FIELDS = [...BILL_FIELDS, "quantity", "arrival"] as const;

export type BillField = (typeof STOCK_BILL_FIELDS)[number];

export type BillValues = Record<Exclude<BillField, "quantity">, string> & { quantity: NumberFieldValue };

export const isBlank = (value: NumberFieldValue | string) => value === "" || value === null;

const length = (text: string) => [...text.trim()].length;

export function requiredText(message: string, max = TEXT_MAX) {
  return z.string().transform((raw, context) => {
    const value = raw.trim();
    if (value === "") {
      context.addIssue({ code: "custom", message, input: raw });
      return z.NEVER;
    }
    if ([...value].length > max) {
      context.addIssue({ code: "custom", message: max === TEXT_MAX ? MESSAGES.tooLong : MESSAGES.longTooLong, input: raw });
      return z.NEVER;
    }
    return value;
  });
}

export const optionalText = z
  .string()
  .refine((text) => length(text) <= LONG_TEXT_MAX, MESSAGES.longTooLong)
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

const ownQuantity = z.custom<DecimalFieldValue>(isDecimalFieldValue).transform((value, context) => {
  if (value === null || value === "") return null;
  if (isInvalidNumber(value) || !/[1-9]/.test(value)) {
    const message = isInvalidNumber(value) ? value.invalid : DECIMAL_QUANTITY_MESSAGES.required;
    context.addIssue({ code: "custom", message, input: value });
    return z.NEVER;
  }
  return value;
});

const blankToNull = z.string().transform((text) => text.trim() || null);

const quoteFields = {
  item: requiredText(MESSAGES.item),
  amount: quantityWithUnit,
  store_name: requiredText(MESSAGES.store),
  link: blankToNull.refine((link) => link === null || parseExternalUrl(link) !== null, MESSAGES.link),
  model: blankToNull,
  product_unit_price: optionalMoneySchema({ positive: false }),
  service_unit_price: optionalMoneySchema({ positive: false }),
  freight: optionalMoneySchema({ positive: false }),
  quantity: ownQuantity,
  notes: blankToNull.refine((notes) => notes === null || length(notes) <= LONG_TEXT_MAX, MESSAGES.longTooLong),
};

type QuoteFields = typeof quoteFields;

export type QuoteInput = { [Key in keyof QuoteFields]: z.input<QuoteFields[Key]> };
export type QuoteValues = { [Key in keyof QuoteFields]: z.output<QuoteFields[Key]> };

export const quoteSchema = z.custom<QuoteInput>().transform((values, context): QuoteValues => {
  const read: Record<string, unknown> = {};
  for (const [name, schema] of Object.entries(quoteFields)) {
    const result = schema.safeParse(values[name as keyof QuoteFields]);
    if (result.success) read[name] = result.data;
    else context.addIssue({ code: "custom", message: result.error.issues[0]?.message ?? "", path: [name] });
  }
  const pricesRead = "product_unit_price" in read && "service_unit_price" in read;
  if (pricesRead && !read.product_unit_price && !read.service_unit_price) {
    context.addIssue({ code: "custom", message: MESSAGES.price, path: ["product_unit_price"] });
  }
  return read as QuoteValues;
});
