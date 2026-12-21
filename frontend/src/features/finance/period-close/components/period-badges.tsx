import { CalendarClock, Circle, CircleCheck, Hand, Lock, LockOpen, TriangleAlert } from "lucide-react";

import { StatusBadge } from "@/components/shared/status-badge";

import type { AccountState, MonthState } from "../api/types";
import { STATE_TEXTS } from "../lib/texts";

export function AccountStateBadge({ state }: { state: AccountState }) {
  switch (state) {
    case "reconciled":
      return <StatusBadge variant="info" icon={CircleCheck} label={STATE_TEXTS.accountReconciled} />;
    case "closed":
      return <StatusBadge variant="success" icon={Lock} label={STATE_TEXTS.accountClosed} />;
    case "reopened":
      return <StatusBadge variant="warning" icon={LockOpen} label={STATE_TEXTS.accountReopened} />;
    default:
      return <StatusBadge variant="outline" icon={Circle} label={STATE_TEXTS.accountOpen} />;
  }
}

export function MonthStateBadge({ state }: { state: MonthState }) {
  switch (state) {
    case "closed":
      return <StatusBadge variant="success" icon={Lock} label={STATE_TEXTS.monthClosed} />;
    case "reopened":
      return <StatusBadge variant="warning" icon={LockOpen} label={STATE_TEXTS.monthReopened} />;
    default:
      return <StatusBadge variant="outline" icon={Circle} label={STATE_TEXTS.monthOpen} />;
  }
}

export function ChangedMark() {
  return <StatusBadge variant="warning" icon={TriangleAlert} label={STATE_TEXTS.changedMark} />;
}

export function NoStatementBadge() {
  return <StatusBadge variant="outline" icon={Hand} label={STATE_TEXTS.noStatement} />;
}

export function NotRequiredBadge() {
  return <StatusBadge variant="outline" icon={CalendarClock} label={STATE_TEXTS.notRequired} />;
}
