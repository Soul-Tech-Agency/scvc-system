import { z } from "zod";

import { isPercentFieldValue, type PercentFieldValue } from "@/lib/form-schemas";

import type { CostItem, CostItemInput } from "../api/cost";

export const SHARE_MESSAGE = "Informe um percentual entre 1 e 100.";

const rowSchema = z
  .object({
    category_id: z.string(),
    category_name: z.string().nullable(),
    share: z.custom<PercentFieldValue>(isPercentFieldValue),
  })
  .superRefine((row, context) => {
    if (row.category_name === null) return;
    const share = row.share;
    if (typeof share !== "string" || !/^\d+$/.test(share) || Number(share) < 1 || Number(share) > 100) {
      context.addIssue({ code: "custom", message: SHARE_MESSAGE, path: ["share"] });
    }
  });

export const costItemsSchema = z.object({ items: z.array(rowSchema) });

export type CostItemsInput = z.input<typeof costItemsSchema>;
export type CostItemsValues = z.output<typeof costItemsSchema>;
export type CostItemRow = CostItemsInput["items"][number];

export function costItemsInputOf(items: readonly CostItem[]): CostItemsInput {
  return {
    items: items.map((item) => ({ category_id: item.category_id, category_name: item.category_name, share: String(item.share) })),
  };
}

export function sentRows(rows: readonly CostItemRow[]): number[] {
  return rows.flatMap((row, index) => (row.category_name === null ? [] : [index]));
}

export function costItemsBodyOf(values: CostItemsValues): CostItemInput[] {
  return values.items
    .filter((row) => row.category_name !== null)
    .map((row) => ({ category_id: row.category_id, share: Number(row.share) }));
}
