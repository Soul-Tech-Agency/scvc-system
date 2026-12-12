"use client";

import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { formatCount } from "@/lib/formatters";

import { usePurchaseSplit } from "../api/split-api";
import type { PurchaseSplitView } from "../api/types";

const THEN =
  "Depois de desfazer, o ticket mostra «Ticket estornado na balança: confira as compras deste ticket.» e você estorna as compras à mão, se for o caso.";
const AFTER = `continuam valendo: elas saíram do saldo do produtor. ${THEN}`;
const AFTER_ONE = `continua valendo: ela saiu do saldo do produtor. ${THEN}`;

export function revertPurchasesText(count: number | null): string {
  if (count === null) return `As compras deste ticket ${AFTER}`;
  if (count === 1) return `A compra deste ticket ${AFTER_ONE}`;
  return `As ${formatCount(count)} compras deste ticket ${AFTER}`;
}

export function activePurchaseCount(view: Pick<PurchaseSplitView, "active_purchase_count" | "purchases">): number {
  return view.active_purchase_count ?? view.purchases.filter((purchase) => purchase.status !== "canceled").length;
}

function Counted({ ticketId, fallback }: { ticketId: string; fallback: string }) {
  const view = usePurchaseSplit(ticketId);
  if (view.isError && isApiError(view.error) && (view.error.code === "ticket_not_purchasable" || view.error.status === 404)) {
    return <>{fallback}</>;
  }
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
