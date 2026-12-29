import type { ProcurementSettings, PurchaseRequest } from "../api/purchase-requests";

export type FreePurchase = { face: "buy-free" | "choose-free"; label: string; approvalFrom: number | null };

export function approvalFromOf(settings: ProcurementSettings | undefined): number | null {
  return settings?.approval_required ? (settings.approval_from ?? null) : null;
}

export function needsApproval(settings: ProcurementSettings | undefined, amount: number | null): boolean | undefined {
  if (!settings) return undefined;
  const from = approvalFromOf(settings);
  return settings.approval_required && (from === null || amount === null || amount >= from);
}

export function requestNeedsApproval(
  settings: ProcurementSettings | undefined,
  request: Pick<PurchaseRequest, "choice" | "lowest_total">,
): boolean | undefined {
  return needsApproval(settings, request.choice?.amount ?? request.lowest_total ?? null);
}

export function freePurchase(settings: ProcurementSettings): FreePurchase {
  const approvalFrom = approvalFromOf(settings);
  if (!settings.approval_required) return { face: "buy-free", label: "Marcar compra sem cotação", approvalFrom };
  if (approvalFrom === null) return { face: "choose-free", label: "Escolher loja sem cotação", approvalFrom };
  return { face: "buy-free", label: "Compra sem cotação", approvalFrom };
}
