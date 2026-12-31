import {
  Ban,
  CheckCircle2,
  CircleDashed,
  Clock,
  CircleDot,
  Lock,
  Receipt,
  TriangleAlert,
  Undo2,
  Wrench,
} from "lucide-react";

import { StatusBadge } from "@/components/shared/status-badge";

import { useCanAll } from "../../lib/use-can-all";
import { MOISTURE_TEXTS, SERVICE_BADGE_LABEL } from "../lib/names";

export const CHANGED_AFTER_BILLING = "Ticket alterado depois da medição";
const BILL_AGAIN = "Estorne a medição e cobre de novo.";
const BILL_AGAIN_ASK = "Peça a quem pode estornar a medição e cobrar de novo.";

export function useBillAgainText(): string {
  return useCanAll("service_statement:delete", "service_statement:create") ? BILL_AGAIN : BILL_AGAIN_ASK;
}

export function ServiceBadge() {
  return <StatusBadge variant="outline" icon={Wrench} label={SERVICE_BADGE_LABEL} />;
}

export function ServiceStatusBadge({ status }: { status: string }) {
  if (status === "closed") return <StatusBadge variant="secondary" icon={Lock} label="Encerrado" />;
  return <StatusBadge variant="success" icon={CircleDot} label="Aberto" />;
}

export function ShortfallStatusBadge({ status }: { status: string }) {
  if (status === "approved") return <StatusBadge variant="success" icon={CheckCircle2} label="Aprovada" />;
  if (status === "dismissed") return <StatusBadge variant="outline" icon={Ban} label="Dispensada" />;
  if (status === "canceled") return <StatusBadge variant="secondary" icon={Undo2} label="Cancelada" />;
  return <StatusBadge variant="warning" icon={Clock} label="Pendente" />;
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
  const title = useBillAgainText();
  return (
    <StatusBadge
      variant="warning"
      icon={TriangleAlert}
      label={CHANGED_AFTER_BILLING}
      title={title}
    />
  );
}

export function StatementStatusBadge({ status }: { status: string }) {
  if (status === "reversed") return <StatusBadge variant="secondary" icon={Undo2} label="Estornada" />;
  return <StatusBadge variant="success" icon={CheckCircle2} label="Confirmada" />;
}
