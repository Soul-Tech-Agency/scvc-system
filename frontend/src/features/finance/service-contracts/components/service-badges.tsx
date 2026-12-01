import {
  Ban,
  CheckCircle2,
  CircleDashed,
  CircleDot,
  Lock,
  Receipt,
  ReceiptText,
  TriangleAlert,
  Undo2,
  Wrench,
} from "lucide-react";

import { StatusBadge } from "@/components/shared/status-badge";
import { formatCalendarDate } from "@/lib/formatters";

import { MOISTURE_TEXTS, SERVICE_BADGE_LABEL } from "../lib/names";

export const CHANGED_AFTER_BILLING = "Ticket alterado depois da medição";
export const CHANGED_AFTER_BILLING_TITLE = "Estorne a medição e cobre de novo.";
export const WAIVER_TITLE = "A taxa de secagem e limpeza não é cobrada nas retiradas até esta data.";

export function ServiceBadge() {
  return <StatusBadge variant="outline" icon={Wrench} label={SERVICE_BADGE_LABEL} />;
}

export function ServiceStatusBadge({ status }: { status: string }) {
  if (status === "closed") return <StatusBadge variant="secondary" icon={Lock} label="Encerrado" />;
  return <StatusBadge variant="success" icon={CircleDot} label="Aberto" />;
}

export function WaiverBadge({ until }: { until: string }) {
  return (
    <StatusBadge
      variant="outline"
      icon={ReceiptText}
      label={`Isenta até ${formatCalendarDate(until)}`}
      title={WAIVER_TITLE}
    />
  );
}

export function BilledBadge() {
  return <StatusBadge variant="success" icon={Receipt} label="Cobrado" />;
}

export function UnbilledBadge() {
  return <StatusBadge variant="outline" icon={CircleDashed} label="Não cobrado" />;
}

export function NotBillableBadge() {
  return (
    <StatusBadge
      variant="warning"
      icon={Ban}
      label={MOISTURE_TEXTS.notBillable}
      title={MOISTURE_TEXTS.notBillableTitle}
    />
  );
}

export function NoMoistureBadge() {
  return <StatusBadge variant="warning" icon={TriangleAlert} label={MOISTURE_TEXTS.none} />;
}

export function ChangedAfterBillingBadge() {
  return (
    <StatusBadge
      variant="warning"
      icon={TriangleAlert}
      label={CHANGED_AFTER_BILLING}
      title={CHANGED_AFTER_BILLING_TITLE}
    />
  );
}

export function StatementStatusBadge({ status }: { status: string }) {
  if (status === "reversed") return <StatusBadge variant="secondary" icon={Undo2} label="Estornada" />;
  return <StatusBadge variant="success" icon={CheckCircle2} label="Confirmada" />;
}
