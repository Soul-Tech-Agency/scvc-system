import {
  BadgeCheck,
  CalendarClock,
  CalendarX2,
  CheckCircle2,
  File,
  FileDown,
  FileText,
  FileQuestion,
  FileUp,
  FlaskConical,
  Unlink,
  Lock,
  PencilLine,
  TriangleAlert,
  Truck,
  type LucideIcon,
} from "lucide-react";

import {
  HomologationBadge,
  InvoiceStatusBadge,
} from "@/components/shared/invoice-badges";
import { StatusBadge, type StatusBadgeVariant } from "@/components/shared/status-badge";
import { isHomologation, issueStatusOf, type Invoice } from "@/lib/records/invoices";

import { noteMarks } from "../lib/note-import-fields";
import type { CertificateState } from "../lib/certificate";
import {
  INVOICE_DIRECTION_LABELS,
  INVOICE_KIND_LABELS,
  SYSTEM_BADGE_LABEL,
  asInvoiceDirection,
  asInvoiceKind,
  type InvoiceDirection,
  type InvoiceKind,
} from "../lib/labels";

const KIND_ICONS: Readonly<Record<InvoiceKind, LucideIcon>> = {
  nfe: FileText,
  cte: Truck,
  other: File,
};

const DIRECTION_ICONS: Readonly<Record<InvoiceDirection, LucideIcon>> = {
  issued: FileUp,
  received: FileDown,
};

export function InvoiceKindBadge({ kind }: { kind: string }) {
  const value = asInvoiceKind(kind);
  if (!value) return <StatusBadge variant="outline" icon={File} label={kind} />;
  return <StatusBadge variant="outline" icon={KIND_ICONS[value]} label={INVOICE_KIND_LABELS[value]} />;
}

export function InvoiceDirectionBadge({ direction }: { direction: string }) {
  const value = asInvoiceDirection(direction);
  if (!value) return null;
  return (
    <StatusBadge variant="outline" icon={DIRECTION_ICONS[value]} label={INVOICE_DIRECTION_LABELS[value]} />
  );
}

export function NoOperationBadge() {
  return <StatusBadge variant="outline" icon={Unlink} label="Sem operação" />;
}

export function NoteMarkBadges({ invoice }: { invoice: Invoice }) {
  const marks = noteMarks(invoice);
  return (
    <>
      {marks.noXml ? <StatusBadge variant="outline" icon={FileQuestion} label="Sem XML" /> : null}
      {marks.unverifiedSignature ? (
        <StatusBadge variant="warning" icon={TriangleAlert} label="Assinatura não verificada" />
      ) : null}
    </>
  );
}

export function InvoiceSituation({ invoice }: { invoice: Invoice }) {
  const status = issueStatusOf(invoice);
  if (!status) return null;
  return (
    <span className="flex flex-wrap gap-1">
      <InvoiceStatusBadge status={status} />
      {isHomologation(invoice) ? <HomologationBadge /> : null}
    </span>
  );
}

export function EnvironmentBadge({ environment }: { environment: string }) {
  return environment === "production" ? (
    <StatusBadge variant="success" icon={BadgeCheck} label="Produção" />
  ) : (
    <StatusBadge variant="warning" icon={FlaskConical} label="Homologação" />
  );
}

const CERTIFICATE_BADGES: Readonly<
  Record<CertificateState["kind"], { variant: StatusBadgeVariant; icon: LucideIcon }>
> = {
  valid: { variant: "success", icon: CheckCircle2 },
  expiring: { variant: "warning", icon: CalendarClock },
  expired: { variant: "destructive", icon: CalendarX2 },
};

export function CertificateBadge({ state }: { state: CertificateState }) {
  const badge = CERTIFICATE_BADGES[state.kind];
  return <StatusBadge variant={badge.variant} icon={badge.icon} label={state.label} />;
}

export function SystemBadge() {
  return <StatusBadge variant="secondary" icon={Lock} label={SYSTEM_BADGE_LABEL} />;
}

export function DefinedBadge() {
  return <StatusBadge variant="outline" icon={PencilLine} label="Definido" />;
}

export function MissingNcmBadge() {
  return <StatusBadge variant="warning" icon={TriangleAlert} label="Sem NCM" />;
}
