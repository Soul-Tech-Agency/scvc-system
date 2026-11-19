import { isApiError } from "@/lib/api/api-error";
import type { components } from "@/lib/api/schema";
import { isProductUnit } from "@/lib/units";

export type ErrorBalance = components["schemas"]["ErrorBalance"];

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function quantityOf(value: unknown): number | null {
  return typeof value === "number" && Number.isInteger(value) ? value : null;
}

function idOf(value: unknown): string | null {
  return typeof value === "string" ? value : null;
}

export function errorBalanceOf(error: unknown): ErrorBalance | null {
  if (!isApiError(error)) return null;
  const balance = error.details.balance;
  if (!isRecord(balance)) return null;
  const { index, line, product_id, unit } = balance;
  if (typeof index !== "number" || typeof line !== "number") return null;
  if (typeof product_id !== "string" || typeof unit !== "string" || !isProductUnit(unit)) return null;
  return {
    index,
    line,
    product_id,
    unit,
    owner_id: idOf(balance.owner_id),
    harvest_id: idOf(balance.harvest_id),
    current: quantityOf(balance.current),
    resulting: quantityOf(balance.resulting),
  };
}
