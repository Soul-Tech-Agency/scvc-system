import { z } from "zod";

import { isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";

import type { CloseHarvestBody, HarvestClosingPreview, PreviewProduct } from "../api/harvest-closings";

export const HARVEST_CLOSING_MESSAGES = {
  price: "Informe o preço da sobra por saca.",
  positive: "Informe um valor maior que zero.",
  reasonRequired: "Informe o motivo da reabertura.",
  reasonShort: "Use pelo menos 10 caracteres.",
  reasonLong: "O motivo é longo demais. Resuma o texto.",
};

export const REOPEN_REASON_MIN = 10;
export const REOPEN_REASON_MAX = 10_000;

export type ClosingProductInput = { included: string[]; price: NumberFieldValue };

export type HarvestClosingFormInput = { products: Record<string, ClosingProductInput> };

export function includedQuantity(product: Pick<PreviewProduct, "tickets">, included: readonly string[]): number {
  return product.tickets.reduce((sum, ticket) => (included.includes(ticket.ticket_id) ? sum + ticket.quantity : sum), 0);
}

type ProposedLoads = Pick<PreviewProduct, "tickets" | "company_stock" | "missing_quantity">;

export function hasTechnicalSurplus(product: Pick<PreviewProduct, "missing_quantity">): boolean {
  return typeof product.missing_quantity !== "number";
}

export function stockToDiscount(product: Pick<PreviewProduct, "company_stock">): number {
  return Math.max(0, product.company_stock);
}

function beyondStock(product: ProposedLoads, included: readonly string[]): number {
  return Math.max(0, includedQuantity(product, included) - stockToDiscount(product));
}

export function surplusOf(product: ProposedLoads, included: readonly string[]): number {
  return hasTechnicalSurplus(product) ? beyondStock(product, included) : 0;
}

export function missingOf(product: ProposedLoads, included: readonly string[]): number {
  return hasTechnicalSurplus(product) ? 0 : beyondStock(product, included);
}

function isPriceValue(value: unknown): value is NumberFieldValue {
  return value === null || typeof value === "number" || isInvalidNumber(value);
}

export function priceIssue(price: NumberFieldValue): string | null {
  if (price === null) return HARVEST_CLOSING_MESSAGES.price;
  if (isInvalidNumber(price)) return price.invalid;
  if (price <= 0) return HARVEST_CLOSING_MESSAGES.positive;
  return null;
}

export function closingDefaults(
  preview: HarvestClosingPreview,
  prices: Record<string, NumberFieldValue> = {},
): HarvestClosingFormInput {
  return {
    products: Object.fromEntries(
      preview.products.map((product) => [
        product.product_id,
        {
          included: product.tickets.map((ticket) => ticket.ticket_id),
          price: product.product_id in prices ? (prices[product.product_id] ?? null) : product.price_per_sack,
        },
      ]),
    ),
  };
}

export function harvestClosingSchema(preview: HarvestClosingPreview) {
  const productSchema = z.object({
    included: z.array(z.string()),
    price: z.custom<NumberFieldValue>(isPriceValue),
  });
  return z
    .object({ products: z.record(z.string(), productSchema) })
    .superRefine((values, context) => {
      for (const product of preview.products) {
        const input = values.products[product.product_id];
        if (!input || surplusOf(product, input.included) === 0) continue;
        const issue = priceIssue(input.price);
        if (issue) context.addIssue({ code: "custom", message: issue, path: ["products", product.product_id, "price"] });
      }
    })
    .transform(
      (values): CloseHarvestBody => ({
        harvest_id: preview.harvest_id,
        products: preview.products
          .filter((product) => product.tickets.length > 0)
          .map((product) => {
            const input = values.products[product.product_id] ?? { included: [], price: null };
            const price = surplusOf(product, input.included) > 0 && typeof input.price === "number" ? input.price : null;
            return {
              product_id: product.product_id,
              surplus_price_per_sack: price,
              excluded_ticket_ids: product.tickets
                .filter((ticket) => !input.included.includes(ticket.ticket_id))
                .map((ticket) => ticket.ticket_id),
            };
          }),
      }),
    );
}

export const reopenSchema = z.object({
  reason: z
    .string()
    .transform((reason) => reason.trim())
    .pipe(
      z
        .string()
        .min(1, HARVEST_CLOSING_MESSAGES.reasonRequired)
        .min(REOPEN_REASON_MIN, HARVEST_CLOSING_MESSAGES.reasonShort)
        .max(REOPEN_REASON_MAX, HARVEST_CLOSING_MESSAGES.reasonLong),
    ),
});

export type ReopenInput = z.input<typeof reopenSchema>;
export type ReopenValues = z.output<typeof reopenSchema>;
