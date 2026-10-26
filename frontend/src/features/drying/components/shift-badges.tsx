import { CircleDot, Moon, Sun } from "lucide-react";

import { Badge } from "@/components/ui/badge";

import type { ShiftPeriod } from "../api/shifts";
import { IN_PROGRESS, PERIOD_LABELS } from "../lib/labels";

export function PeriodBadge({ period }: { period: ShiftPeriod }) {
  const Icon = period === "day" ? Sun : Moon;
  return (
    <Badge variant="outline">
      <Icon aria-hidden="true" />
      {PERIOD_LABELS[period]}
    </Badge>
  );
}

export function InProgressBadge() {
  return (
    <Badge variant="success">
      <CircleDot aria-hidden="true" />
      {IN_PROGRESS}
    </Badge>
  );
}
