import { Ban, CheckCircle2, CircleDashed, CircleDot, Clock, FilePlus2, Store, ThumbsUp, TrendingDown, Undo2, XCircle } from "lucide-react";

import { useCan } from "@/lib/account/active-company-context";
import { StatusBadge, type StatusBadgeVariant } from "@/components/shared/status-badge";

import type { PurchaseRequest } from "../api/purchase-requests";
import { STATUS_LABELS, isRequestStatus, type RequestStatus } from "../lib/labels";

const STATUS_STYLE: Record<RequestStatus, { variant: StatusBadgeVariant; icon: typeof Ban }> = {
  waiting: { variant: "outline", icon: CircleDashed },
  quoting: { variant: "info", icon: Store },
  awaiting_approval: { variant: "warning", icon: Clock },
  approved: { variant: "success", icon: ThumbsUp },
  rejected: { variant: "destructive", icon: XCircle },
  bought: { variant: "success", icon: CheckCircle2 },
  canceled: { variant: "outline", icon: Ban },
};

export function RequestStatusBadge({ status }: { status: string }) {
  if (!isRequestStatus(status)) return null;
  const style = STATUS_STYLE[status];
  return <StatusBadge variant={style.variant} icon={style.icon} label={STATUS_LABELS[status]} />;
}

export function LowestBadge({ ofModel = false }: { ofModel?: boolean }) {
  return <StatusBadge variant="success" icon={TrendingDown} label={ofModel ? "Menor preço do modelo" : "Menor preço"} />;
}

const CHOICE_MARKS: Partial<Record<RequestStatus, { variant: StatusBadgeVariant; icon: typeof Ban; label: string }>> = {
  awaiting_approval: { variant: "info", icon: CircleDot, label: "Escolhida" },
  approved: { variant: "success", icon: ThumbsUp, label: "Aprovada" },
  bought: { variant: "success", icon: CheckCircle2, label: "Comprada" },
};

export function useSeesExpense(): boolean {
  const canReadQuotes = useCan("quote:read");
  const canCreateTitle = useCan("title:create");
  const canCreatePurchase = useCan("input_purchase:create");
  return canReadQuotes || canCreateTitle || canCreatePurchase;
}

export function ExpenseBadge({ request }: { request: Pick<PurchaseRequest, "pending_expense" | "expense"> }) {
  const sees = useSeesExpense();
  if (!sees) return null;
  if (request.expense?.recorded === false) return <StatusBadge variant="secondary" icon={Undo2} label="Despesa desfeita" />;
  return request.pending_expense ? <StatusBadge variant="warning" icon={FilePlus2} label="Falta lançar" /> : null;
}

export function ChosenBadge() {
  return <StatusBadge variant="info" icon={CircleDot} label="Escolhida" />;
}

export function ChoiceMark({ status }: { status: string }) {
  const mark = isRequestStatus(status) ? CHOICE_MARKS[status] : undefined;
  return mark ? <StatusBadge variant={mark.variant} icon={mark.icon} label={mark.label} /> : null;
}
