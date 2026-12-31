import {
  Clock,
  Archive,
  CircleDot,
  FileSpreadsheet,
  History,
  Pencil,
  Calendar,
  DoorOpen,
  Gift,
  HandCoins,
  Palmtree,
  Undo2,
  CalendarClock,
  CheckCircle2,
  CircleCheck,
  Info,
  Minus,
  Plus,
  TriangleAlert,
} from "lucide-react";

import { StatusBadge } from "@/components/shared/status-badge";

import type { ChargeStatus, RubricNature, RunType, TotalsStatus } from "../api/types";
import { RUBRIC_NATURE_LABELS, RUN_TYPE_LABELS } from "../lib/labels";

export type ValidityState = "current" | "future" | "ended";

const VALIDITY = {
  current: { variant: "success", icon: CircleCheck, label: "Em vigor" },
  future: { variant: "info", icon: CalendarClock, label: "Futura" },
  ended: { variant: "secondary", icon: Archive, label: "Encerrada" },
} as const;

export function ValidityBadge({ state }: { state: ValidityState }) {
  const { variant, icon, label } = VALIDITY[state];
  return <StatusBadge variant={variant} icon={icon} label={label} />;
}

export function ProfileBadge({ confirmed }: { confirmed: boolean }) {
  return confirmed ? (
    <StatusBadge variant="success" icon={CheckCircle2} label="Confirmado pelo contador" />
  ) : (
    <StatusBadge variant="warning" icon={TriangleAlert} label="Confirmar com o contador" />
  );
}

const NATURE = {
  earning: { variant: "outline", icon: Plus },
  deduction: { variant: "outline", icon: Minus },
  informative: { variant: "info", icon: Info },
} as const;

export function NatureBadge({ nature }: { nature: RubricNature }) {
  const { variant, icon } = NATURE[nature];
  return <StatusBadge variant={variant} icon={icon} label={RUBRIC_NATURE_LABELS[nature]} />;
}

export function RubricStateBadge({ active }: { active: boolean }) {
  return active ? (
    <StatusBadge variant="success" icon={CheckCircle2} label="Ativa" />
  ) : (
    <StatusBadge variant="secondary" icon={Archive} label="Inativa" />
  );
}

const RUN_TYPE_ICONS = {
  monthly: Calendar,
  vacation: Palmtree,
  thirteenth_first: Gift,
  thirteenth_second: Gift,
  termination: DoorOpen,
  advance: HandCoins,
} as const;

export function RunTypeBadge({ runType }: { runType: RunType }) {
  return <StatusBadge variant="outline" icon={RUN_TYPE_ICONS[runType]} label={RUN_TYPE_LABELS[runType]} />;
}

export function ReversedBadge() {
  return <StatusBadge variant="secondary" icon={Undo2} label="Estornada" />;
}

export function TotalsBadge({ status }: { status: TotalsStatus }) {
  if (status === "matches") return <StatusBadge variant="success" icon={CheckCircle2} label="Confere" />;
  if (status === "differs") return <StatusBadge variant="warning" icon={TriangleAlert} label="Não confere" />;
  return <ReversedBadge />;
}

export function SourceBadge({ source }: { source: string }) {
  return source === "manual" ? (
    <StatusBadge variant="outline" icon={Pencil} label="Manual" />
  ) : (
    <StatusBadge variant="outline" icon={FileSpreadsheet} label="Importada" />
  );
}

export function VersionBadge({ number, current }: { number: number; current: boolean }) {
  return current ? (
    <StatusBadge variant="outline" icon={CircleDot} label={`Versão ${number} · Atual`} />
  ) : (
    <StatusBadge variant="secondary" icon={History} label={`Versão ${number} · Substituída`} />
  );
}

export function DivergenceBadge({ status }: { status: ChargeStatus }) {
  if (status === "ok") return <StatusBadge variant="success" icon={CheckCircle2} label="Confere" />;
  if (status === "divergent") return <StatusBadge variant="warning" icon={TriangleAlert} label="Diverge" />;
  if (status === "no_breakdown") return <StatusBadge variant="outline" icon={Minus} label="Guia sem discriminação" />;
  return <StatusBadge variant="outline" icon={Clock} label="Sem guia" />;
}
