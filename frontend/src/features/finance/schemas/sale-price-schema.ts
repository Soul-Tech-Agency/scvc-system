import { z } from "zod";

import { isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";

import type { UpdateSaleBody } from "../api/sales";

export const SALE_PRICE_MESSAGES = {
  buyer: "Escolha o comprador.",
  mode: "Escolha como cobrar.",
  price: "Informe o preço por saca.",
  positive: "Informe um valor maior que zero.",
  contract: "Escolha o contrato.",
};

export const SALE_PRICE_MODES = ["typed", "contract"] as const;
export type SalePriceMode = (typeof SALE_PRICE_MODES)[number];

export type SalePriceInput = {
  buyer: string | null;
  mode: SalePriceMode | null;
  price: NumberFieldValue;
  contract: string | null;
};

export type SalePriceValues = UpdateSaleBody;

export const salePriceSchema = z
  .object({
    buyer: z.string().nullable(),
    mode: z.enum(SALE_PRICE_MODES).nullable(),
    price: z.custom<NumberFieldValue>(),
    contract: z.string().nullable(),
  })
  .transform((values, context): SalePriceValues => {
    let failed = false;
    const add = (path: keyof SalePriceInput, message: string) => {
      failed = true;
      context.addIssue({ code: "custom", message, path: [path], input: values[path] });
    };
    if (values.buyer === null) add("buyer", SALE_PRICE_MESSAGES.buyer);
    if (values.mode === null) add("mode", SALE_PRICE_MESSAGES.mode);
    if (values.mode === "typed") {
      if (values.price === null) add("price", SALE_PRICE_MESSAGES.price);
      else if (isInvalidNumber(values.price)) add("price", values.price.invalid);
      else if (values.price <= 0) add("price", SALE_PRICE_MESSAGES.positive);
    }
    if (values.mode === "contract" && values.contract === null) add("contract", SALE_PRICE_MESSAGES.contract);
    if (failed) return z.NEVER;
    if (values.mode === "typed" && typeof values.price === "number") {
      return { buyer_id: values.buyer, price_per_sack: values.price };
    }
    return { buyer_id: values.buyer, contract_id: values.contract };
  });

export function changedSaleBody(
  body: SalePriceValues,
  sale: { buyer_id: string | null; price_per_sack: number | null; contract_id: string | null },
): SalePriceValues | null {
  const sameBuyer = body.buyer_id === sale.buyer_id;
  const samePrice = body.price_per_sack === undefined || body.price_per_sack === sale.price_per_sack;
  const sameContract = body.contract_id === undefined || body.contract_id === sale.contract_id;
  return sameBuyer && samePrice && sameContract ? null : body;
}
