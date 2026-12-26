import { CalendarX2, CircleCheck, CircleDashed, CircleDotDashed, Lock, type LucideIcon } from "lucide-react";
import type { ComponentProps } from "react";

import { StatusBadge } from "@/components/shared/status-badge";

import { billStateText } from "../lib/card-bill-texts";

const STATE_BADGES: Readonly<
  Record<string, { variant: ComponentProps<typeof StatusBadge>["variant"]; icon: LucideIcon }>
> = {
  closed: { variant: "secondary", icon: Lock },
  paid: { variant: "success", icon: CircleCheck },
  partially_paid: { variant: "info", icon: CircleDotDashed },
  overdue: { variant: "destructive", icon: CalendarX2 },
};

export function CardBillStateBadge({ state }: { state: string }) {
  const { variant, icon } = STATE_BADGES[state] ?? { variant: "outline", icon: CircleDashed };
  return <StatusBadge variant={variant} icon={icon} label={billStateText(state)} />;
}
