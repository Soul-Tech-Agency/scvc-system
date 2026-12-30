import { z } from "zod";

import { DATE_MESSAGES, isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { isCalendarDate } from "@/lib/validators";

import type { UpdateSaleBody } from "../api/sales";

export const SALE_PRICE_MESSAGES = {
  buyer: "Escolha o comprador.",
  mode: "Escolha como cobrar.",
  price: "Informe o preço por saca.",
  positive: "Informe um valor maior que zero.",
  contract: "Escolha o contrato.",
  due: "O vencimento não pode ser antes da data da venda.",
};

export const SALE_PRICE_MODES = ["typed", "contract"] as const;
export type SalePriceMode = (typeof SALE_PRICE_MODES)[number];

export type SalePriceInput = {
  buyer: string | null;
  mode: SalePriceMode | null;
  price: NumberFieldValue;
  contract: string | null;
  due?: string;
  soldOn?: string;
};

export type SalePriceValues = UpdateSaleBody;

export const salePriceSchema = z
  .object({
    buyer: z.string().nullable(),
    mode: z.enum(SALE_PRICE_MODES).nullable(),
    price: z.custom<NumberFieldValue>(),
    contract: z.string().nullable(),
    due: z.string().optional(),
    soldOn: z.string().optional(),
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
      if (values.due === "") add("due", DATE_MESSAGES.required);
      else if (values.due !== undefined && !isCalendarDate(values.due)) add("due", DATE_MESSAGES.invalid);
      else if (values.due !== undefined && values.soldOn !== undefined && values.due < values.soldOn) {
        add("due", SALE_PRICE_MESSAGES.due);
      }
    }
    if (values.mode === "contract" && values.contract === null) add("contract", SALE_PRICE_MESSAGES.contract);
    if (failed) return z.NEVER;
    if (values.mode === "typed" && typeof values.price === "number") {
      const due = values.due !== values.soldOn ? { due_on: values.due } : {};
      return { buyer_id: values.buyer, price_per_sack: values.price, ...due };
    }
    return { buyer_id: values.buyer, contract_id: values.contract };
  });

export type SeenSale = {
  buyer_id: string | null;
  price_per_sack: number | null;
  contract_id: string | null;
  sold_on?: string;
};

export function salePriceDefaults(sale: SeenSale): SalePriceInput {
  return {
    buyer: sale.buyer_id,
    mode: sale.contract_id ? "contract" : "typed",
    price: sale.price_per_sack,
    contract: sale.contract_id,
    due: sale.sold_on,
    soldOn: sale.sold_on,
  };
}

export function changedSaleBody(body: SalePriceValues, seen: SeenSale): SalePriceValues | null {
  const changed: SalePriceValues = {};
  if (body.buyer_id !== seen.buyer_id) changed.buyer_id = body.buyer_id;
  if (body.price_per_sack !== undefined && (body.price_per_sack !== seen.price_per_sack || seen.contract_id !== null)) {
    changed.price_per_sack = body.price_per_sack;
  }
  if (body.due_on !== undefined) {
    changed.due_on = body.due_on;
    changed.price_per_sack = body.price_per_sack;
  }
  if (body.contract_id !== undefined && body.contract_id !== seen.contract_id) changed.contract_id = body.contract_id;
  return Object.keys(changed).length === 0 ? null : changed;
}

export function rereadSaleValues(values: SalePriceInput, seen: SeenSale, fresh: SeenSale): SalePriceInput {
  const opened = salePriceDefaults(seen);
  const next = salePriceDefaults(fresh);
  const buyerChanged = values.buyer !== opened.buyer;
  const pricingChanged =
    values.mode !== opened.mode || values.price !== opened.price || values.contract !== opened.contract;
  const buyer = buyerChanged ? values.buyer : next.buyer;
  const kept = { due: values.due, soldOn: values.soldOn };
  if (!buyerChanged && !pricingChanged) return { ...next, ...kept, buyer };
  const contractFits = buyer === values.buyer || values.contract === next.contract;
  return { buyer, mode: values.mode, price: values.price, contract: contractFits ? values.contract : null, ...kept };
}
