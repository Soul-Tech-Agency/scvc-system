import {
  BadgeCheck,
  Briefcase,
  CheckCircle2,
  CircleSlash,
  ClipboardCheck,
  ClockAlert,
  EyeOff,
  Lock,
  PencilLine,
  Sun,
  Timer,
  TriangleAlert,
  type LucideIcon,
} from "lucide-react";

import { StatusBadge, type StatusBadgeVariant } from "@/components/shared/status-badge";
import { formatCalendarDate } from "@/lib/formatters";

import type { Employee, EmploymentKind } from "../api/employees";
import { KIND_LABELS } from "../lib/labels";
import type { Mark } from "../lib/time";

export function KindBadge({ kind }: { kind: EmploymentKind }) {
  return <StatusBadge variant="outline" icon={kind === "day_laborer" ? Sun : kind === "contractor" ? Briefcase : BadgeCheck} label={KIND_LABELS[kind]} />;
}

export function situationText(employee: Pick<Employee, "status" | "terminated_on">): string {
  return employee.status === "terminated" && employee.terminated_on
    ? `Desligado em ${formatCalendarDate(employee.terminated_on)}`
    : "Ativo";
}

export function SituationBadge({ employee }: { employee: Pick<Employee, "status" | "terminated_on"> }) {
  const terminated = employee.status === "terminated";
  return (
    <StatusBadge
      variant={terminated ? "secondary" : "success"}
      icon={terminated ? CircleSlash : CheckCircle2}
      label={situationText(employee)}
    />
  );
}

export const MARKS: Readonly<Record<Mark, { label: string; variant: StatusBadgeVariant; icon: LucideIcon }>> = {
  adjusted: { label: "Ajustado", variant: "info", icon: PencilLine },
  disregarded: { label: "Desconsiderado", variant: "secondary", icon: EyeOff },
  long: { label: "Jornada com mais de 12 horas", variant: "warning", icon: ClockAlert },
  incomplete: { label: "Marcação incompleta", variant: "warning", icon: TriangleAlert },
  to_check: { label: "Conferir", variant: "warning", icon: ClipboardCheck },
  in_progress: { label: "Em andamento", variant: "info", icon: Timer },
};

export function MarkBadge({ mark }: { mark: Mark }) {
  const { label, variant, icon } = MARKS[mark];
  return <StatusBadge variant={variant} icon={icon} label={label} />;
}

export function MarkBadges({ marks }: { marks: readonly Mark[] }) {
  if (marks.length === 0) return null;
  return (
    <span className="flex flex-wrap gap-1">
      {marks.map((mark) => (
        <MarkBadge key={mark} mark={mark} />
      ))}
    </span>
  );
}

export function ClosedMonthBadge() {
  return <StatusBadge variant="secondary" icon={Lock} label="Mês fechado" />;
}
