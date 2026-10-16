import { api, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";

import { scopeKey, type RecordScope } from "./scope";

export type Movement = components["schemas"]["MovementData"];
export type MovementLine = components["schemas"]["MovementLineData"];
export type MovementKind = components["schemas"]["MovementKind"];
export type MovementListParams = NonNullable<
  operations["inventory_movement_list"]["parameters"]["query"]
>;

export const movementKeys = {
  all: ["movements"] as const,
  lists: () => [...movementKeys.all, "list"] as const,
  list: (params: MovementListParams, scope?: RecordScope) =>
    [...movementKeys.lists(), { ...params, ...scopeKey(scope) }] as const,
  details: () => [...movementKeys.all, "detail"] as const,
  detail: (id: string, scope?: RecordScope) =>
    [...movementKeys.details(), id, scopeKey(scope)] as const,
};

export async function reverseMovement(id: string): Promise<Movement> {
  return dataOf(await api.POST("/movements/{id}/reverse", { params: { path: { id } } })).data;
}

export type ReversibleRecord = "purchase" | "sale" | "input_purchase";

export function reversibleRecord(
  movement: Pick<Movement, "kind" | "origin" | "transfer_purpose" | "reversed_by_id">,
): ReversibleRecord | null {
  if (movement.reversed_by_id !== null) return null;
  if (movement.kind === "transfer" && movement.transfer_purpose === "purchase") return "purchase";
  if (movement.kind === "transfer" && movement.transfer_purpose === "sale") return "sale";
  if (movement.kind === "entry" && movement.origin === "input_purchase") return "input_purchase";
  return null;
}

export function movementProductName(movement: Pick<Movement, "lines">): string | null {
  return movement.lines.find((line) => line.product_name !== null)?.product_name ?? null;
}
