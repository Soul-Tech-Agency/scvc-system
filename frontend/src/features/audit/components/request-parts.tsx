import { StatusBadge } from "@/components/shared/status-badge";
import { formatCount } from "@/lib/formatters";

import { statusLook } from "../lib/request-labels";

export function RequestStatusBadge({ status }: { status: number }) {
  const look = statusLook(status);
  return <StatusBadge variant={look.variant} icon={look.icon} label={look.label} />;
}

export function durationText(ms: number): string {
  return `${formatCount(ms)} ms`;
}

export function Duration({ ms }: { ms: number }) {
  return <span className="tabular-nums">{durationText(ms)}</span>;
}
