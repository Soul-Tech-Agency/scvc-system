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

export async function reverseMovement(
  id: string,
  confirmNegativeBalance = false,
  reason: string | null = null,
): Promise<Movement> {
  return (await reverseManualMovement(id, { reason, confirmNegativeBalance })).data;
}

export type NegativeBalance = components["schemas"]["NegativeBalanceData"];
export type ReversedMovement = { data: Movement; negative_balances: NegativeBalance[] };
export type ManualReverseInput = { reason: string | null; confirmNegativeBalance: boolean };

export async function reverseManualMovement(
  id: string,
  { reason, confirmNegativeBalance }: ManualReverseInput,
): Promise<ReversedMovement> {
  const params = { path: { id } };
  const body = {
    ...(reason ? { reason } : {}),
    ...(confirmNegativeBalance ? { confirm_negative_balance: true } : {}),
  };
  const result =
    Object.keys(body).length > 0
      ? await api.POST("/movements/{id}/reverse", { params, body })
      : await api.POST("/movements/{id}/reverse", { params });
  const { data, negative_balances } = dataOf(result);
  return { data, negative_balances };
}

export type ReversibleRecord = "purchase" | "sale" | "input_purchase";

export type ManualReversal = "exit" | "loss" | "adjustment";

export function manualReversal(
  movement: Pick<Movement, "kind" | "origin" | "reversed_by_id">,
): ManualReversal | null {
  if (movement.reversed_by_id !== null || movement.origin !== "manual") return null;
  const { kind } = movement;
  return kind === "exit" || kind === "loss" || kind === "adjustment" ? kind : null;
}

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
