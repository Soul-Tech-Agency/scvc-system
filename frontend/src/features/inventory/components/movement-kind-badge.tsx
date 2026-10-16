import {
  ArrowDownToLine,
  ArrowLeftRight,
  ArrowUpFromLine,
  PackageX,
  SlidersHorizontal,
  Undo2,
  type LucideIcon,
} from "lucide-react";

import { StatusBadge, type StatusBadgeVariant } from "@/components/shared/status-badge";
import type { MovementKind } from "@/lib/records/movements";

import { MOVEMENT_KIND_LABELS } from "../lib/labels";

export const REVERSED_LABEL = "Estornado";

export const MOVEMENT_KIND_ICONS: Readonly<Record<MovementKind, LucideIcon>> = {
  entry: ArrowDownToLine,
  exit: ArrowUpFromLine,
  transfer: ArrowLeftRight,
  adjustment: SlidersHorizontal,
  loss: PackageX,
  reversal: Undo2,
};

const KIND_VARIANTS: Readonly<Record<MovementKind, StatusBadgeVariant>> = {
  entry: "outline",
  exit: "outline",
  transfer: "info",
  adjustment: "warning",
  loss: "destructive",
  reversal: "secondary",
};

export function MovementKindBadge({ kind }: { kind: MovementKind }) {
  return (
    <StatusBadge
      variant={KIND_VARIANTS[kind]}
      icon={MOVEMENT_KIND_ICONS[kind]}
      label={MOVEMENT_KIND_LABELS[kind]}
    />
  );
}

export function ReversedBadge() {
  return <StatusBadge variant="secondary" icon={Undo2} label={REVERSED_LABEL} />;
}

export function MovementBadges({
  kind,
  reversed,
}: {
  kind: MovementKind;
  reversed: boolean;
}) {
  return (
    <span className="inline-flex flex-wrap items-center gap-1">
      <MovementKindBadge kind={kind} />
      {reversed ? <ReversedBadge /> : null}
    </span>
  );
}
