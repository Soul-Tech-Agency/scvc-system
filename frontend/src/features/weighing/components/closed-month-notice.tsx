"use client";

import { TextLink } from "@/components/shared/text-link";
import { useIsOwner } from "@/lib/account/active-company-context";

import { changeOf } from "../api/scale-changes";
import type { Ticket } from "../api/tickets";
import {
  MONTH_CLOSED,
  MONTH_REOPENED,
  ONLY_AN_OWNER_REOPENS,
  OWNER_REOPENS_TO_APPLY,
  REOPENED_TO_APPLY,
  REOPEN_TO_APPLY,
  REOPEN_TO_POST,
  heldByOldTicketText,
  heldChangeText,
  waitingText,
} from "../lib/closed-month";
import { REMOVALS_HREF, SEE_REMOVALS } from "../lib/scale-removal";

export function WaitingForMonth({ ticket }: { ticket: Ticket }) {
  const owner = useIsOwner();
  const { closed_month: month, old_ticket_in_review: old } = ticket;
  return (
    <>
      {old ? (
        <>
          <p>{heldByOldTicketText(old.scale_code, month)}</p>
          <TextLink href={REMOVALS_HREF} className="self-start max-md:py-2">
            {SEE_REMOVALS}
          </TextLink>
        </>
      ) : (
        <p>{month ? waitingText(month) : MONTH_REOPENED}</p>
      )}
      {month ? <p>{owner ? REOPEN_TO_POST : ONLY_AN_OWNER_REOPENS}</p> : null}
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
