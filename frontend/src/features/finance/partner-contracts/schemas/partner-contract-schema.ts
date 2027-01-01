import { z } from "zod";

import {
  DATE_MESSAGES,
  QUANTITY_MESSAGES,
  isInvalidNumber,
  type NumberFieldValue,
} from "@/lib/form-schemas";
import { PERIOD_RANGE_ERROR } from "@/lib/period";
import { isCalendarDate } from "@/lib/validators";

import { TEXT_TOO_LONG, isTooLong } from "../../lib/text-limits";

export const PARTNER_NUMBER_MAX_LENGTH = 30;
export const QUANTITY_UNITS = ["sc", "kg"] as const;

export const PARTNER_CONTRACT_MESSAGES = {
  numberRequired: "Informe o número do contrato.",
  numberTooLong: "Use no máximo 30 caracteres.",
  seller: "Escolha o sócio que vende.",
  buyer: "Escolha o comprador.",
  buyerIsSeller: "O comprador não pode ser o próprio vendedor.",
  product: "Escolha o produto.",
  harvest: "Escolha a safra do contrato.",
  price: "Informe o preço por saca. Use R$ 0,00 se não houver.",
  deliveryFrom: "Informe o início da entrega.",
  deliveryUntil: "Informe o fim da entrega.",
};

export type PartnerContractFormInput = {
  number: string;
  numberTouched: boolean;
  numberSuggestion: string;
  seller: string | null;
  buyer: string | null;
  product: string | null;
  harvest: string | null;
  quantity: NumberFieldValue;
  unit: (typeof QUANTITY_UNITS)[number];
  price: NumberFieldValue;
  deliveryFrom: string;
  deliveryUntil: string;
  notes: string;
};

export type PartnerContractFormValues = {
  number: string | null;
  numberSuggestion: string;
  seller_id: string;
  buyer_id: string;
  product_id: string;
  harvest_id: string;
  quantity: number;
  price_per_sack: number;
  delivery_from: string;
  delivery_until: string;
  notes: string | null;
};

export function partnerContractSchema({ numberRequired = false }: { numberRequired?: boolean } = {}) {
  return z
    .object({
      number: z.string(),
      numberTouched: z.boolean(),
      numberSuggestion: z.string(),
      seller: z.string().nullable(),
      buyer: z.string().nullable(),
      product: z.string().nullable(),
      harvest: z.string().nullable(),
      quantity: z.custom<NumberFieldValue>(),
      unit: z.enum(QUANTITY_UNITS),
      price: z.custom<NumberFieldValue>(),
      deliveryFrom: z.string(),
      deliveryUntil: z.string(),
      notes: z.string(),
    })
    .transform((values, context): PartnerContractFormValues => {
      let failed = false;
      const add = (path: keyof PartnerContractFormInput, message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path: [path], input: values[path] });
      };
      const number = values.number.trim();
      if (number === "" && numberRequired) add("number", PARTNER_CONTRACT_MESSAGES.numberRequired);
      else if (number.length > PARTNER_NUMBER_MAX_LENGTH) add("number", PARTNER_CONTRACT_MESSAGES.numberTooLong);
      if (values.seller === null) add("seller", PARTNER_CONTRACT_MESSAGES.seller);
      if (values.buyer === null) add("buyer", PARTNER_CONTRACT_MESSAGES.buyer);
      else if (values.buyer === values.seller) add("buyer", PARTNER_CONTRACT_MESSAGES.buyerIsSeller);
      if (values.product === null) add("product", PARTNER_CONTRACT_MESSAGES.product);
      if (values.harvest === null) add("harvest", PARTNER_CONTRACT_MESSAGES.harvest);
      const quantity = values.quantity;
      if (quantity === null) add("quantity", QUANTITY_MESSAGES.required);
      else if (isInvalidNumber(quantity)) add("quantity", quantity.invalid);
      else if (quantity <= 0) add("quantity", "A quantidade deve ser maior que zero.");
      const price = values.price;
      if (price === null) add("price", PARTNER_CONTRACT_MESSAGES.price);
      else if (isInvalidNumber(price)) add("price", price.invalid);
      else if (price < 0) add("price", PARTNER_CONTRACT_MESSAGES.price);
      const from = values.deliveryFrom.trim();
      const until = values.deliveryUntil.trim();
      if (from === "") add("deliveryFrom", PARTNER_CONTRACT_MESSAGES.deliveryFrom);
      else if (!isCalendarDate(from)) add("deliveryFrom", DATE_MESSAGES.invalid);
      if (until === "") add("deliveryUntil", PARTNER_CONTRACT_MESSAGES.deliveryUntil);
      else if (!isCalendarDate(until)) add("deliveryUntil", DATE_MESSAGES.invalid);
      else if (isCalendarDate(from) && until < from) add("deliveryUntil", PERIOD_RANGE_ERROR);
      if (isTooLong(values.notes)) add("notes", TEXT_TOO_LONG);
      if (
        failed ||
        values.seller === null ||
        values.buyer === null ||
        values.product === null ||
        values.harvest === null ||
        typeof quantity !== "number" ||
        typeof price !== "number"
      ) {
        return z.NEVER;
      }
      const notes = values.notes.trim();
      return {
        number: number === "" ? null : number,
        numberSuggestion: values.numberSuggestion,
        seller_id: values.seller,
        buyer_id: values.buyer,
        product_id: values.product,
        harvest_id: values.harvest,
        quantity,
        price_per_sack: price,
        delivery_from: from,
        delivery_until: until,
        notes: notes === "" ? null : notes,
      };
    });
}
