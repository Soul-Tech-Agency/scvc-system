"use client";

import { useIsOwner } from "@/lib/account/active-company-context";

import { changeOf } from "../api/scale-changes";
import type { Ticket } from "../api/tickets";
import {
  MONTH_CLOSED,
  ONLY_AN_OWNER_REOPENS,
  OWNER_REOPENS_TO_APPLY,
  REOPENED_TO_APPLY,
  REOPEN_TO_APPLY,
  REOPEN_TO_POST,
  heldChangeText,
  waitingText,
} from "../lib/closed-month";

export function WaitingForMonth({ month }: { month: string }) {
  const owner = useIsOwner();
  return (
    <>
      <p>{waitingText(month)}</p>
      <p>{owner ? REOPEN_TO_POST : ONLY_AN_OWNER_REOPENS}</p>
    </>
  );
}

export function HeldChangeNotice({ ticket }: { ticket: Ticket }) {
  const owner = useIsOwner();
  const change = changeOf(ticket);
  if (!change || change.status !== "in_review" || !change.reasons.includes(MONTH_CLOSED)) return null;
  if (!change.closed_month) return <span className="block">{REOPENED_TO_APPLY}</span>;
  return (
    <>
      <span className="block">
        {heldChangeText({ changes: change.changes, weights: ticket }, change.closed_month)}
      </span>
      <span className="block">{owner ? REOPEN_TO_APPLY : OWNER_REOPENS_TO_APPLY}</span>
    </>
  );
}
