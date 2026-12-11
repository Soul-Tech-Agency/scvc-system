"use client";

import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { formatCount } from "@/lib/formatters";

import { usePurchaseSplit } from "../api/split-api";
import type { PurchaseSplitView } from "../api/types";

const AFTER =
  "continuam valendo: elas saíram do saldo do produtor. Depois de desfazer, o ticket mostra «Ticket estornado na balança: confira as compras deste ticket.» e você estorna as compras à mão, se for o caso.";

export function revertPurchasesText(count: number | null): string {
  return count === null ? `As compras deste ticket ${AFTER}` : `As ${formatCount(count)} compras deste ticket ${AFTER}`;
}

export function activePurchaseCount(view: Pick<PurchaseSplitView, "active_purchase_count" | "purchases">): number {
  return view.active_purchase_count ?? view.purchases.filter((purchase) => purchase.status !== "canceled").length;
}

function Counted({ ticketId, fallback }: { ticketId: string; fallback: string }) {
  const view = usePurchaseSplit(ticketId);
  if (!view.data) return <>{revertPurchasesText(null)}</>;
  const count = activePurchaseCount(view.data);
  return <>{count > 0 ? revertPurchasesText(count) : fallback}</>;
}

export function TicketRevertPurchases({ ticketId, fallback }: { ticketId: string; fallback: string }) {
  const kind = useActiveCompany()?.company.kind;
  const canRead = useCan("purchase:read");
  if (kind !== "grain_merchant") return <>{fallback}</>;
  if (!canRead) return <>{revertPurchasesText(null)}</>;
  return <Counted ticketId={ticketId} fallback={fallback} />;
}
