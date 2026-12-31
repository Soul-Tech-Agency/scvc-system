import {
  Ban,
  CheckCircle2,
  FlaskConical,
  Hourglass,
  OctagonX,
  XCircle,
  type LucideIcon,
} from "lucide-react";

import { StatusBadge, type StatusBadgeVariant } from "@/components/shared/status-badge";
import type { InvoiceIssueStatus } from "@/lib/records/invoices";

export const INVOICE_STATUS_BADGES: Readonly<
  Record<InvoiceIssueStatus, { label: string; variant: StatusBadgeVariant; icon: LucideIcon }>
> = {
  processing: { label: "Processando", variant: "info", icon: Hourglass },
  authorized: { label: "Autorizada", variant: "success", icon: CheckCircle2 },
  rejected: { label: "Rejeitada", variant: "destructive", icon: XCircle },
  denied: { label: "Denegada", variant: "destructive", icon: OctagonX },
  canceled: { label: "Cancelada", variant: "outline", icon: Ban },
};

export const HOMOLOGATION_LABEL = "Homologação";
export const HOMOLOGATION_TITLE = "Nota de teste, sem valor fiscal";

export function InvoiceStatusBadge({
  status,
  className,
}: {
  status: InvoiceIssueStatus;
  className?: string;
}) {
  const badge = INVOICE_STATUS_BADGES[status];
  return (
    <StatusBadge variant={badge.variant} icon={badge.icon} label={badge.label} className={className} />
  );
}

export function HomologationBadge({ className }: { className?: string }) {
  return (
    <StatusBadge
      variant="warning"
      icon={FlaskConical}
      label={HOMOLOGATION_LABEL}
      title={HOMOLOGATION_TITLE}
      className={className}
    />
  );
}
