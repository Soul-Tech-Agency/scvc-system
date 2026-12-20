"use client";

import { CircleAlert } from "lucide-react";
import { createContext, useContext } from "react";

import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { useIsOwner } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";

import { closeMonthPath } from "../lib/paths";
import { LOCK_TEXTS } from "../lib/texts";

export const PERIOD_CLOSED = "period_closed";

const MONTH = /^\d{4}-(0[1-9]|1[0-2])$/;

export type PeriodClosedRefusal = { message: string; month: string | null };

export function periodClosedRefusal(error: unknown): PeriodClosedRefusal | null {
  if (!isApiError(error) || error.code !== PERIOD_CLOSED) return null;
  const month = error.details.month;
  return { message: error.message, month: typeof month === "string" && MONTH.test(month) ? month : null };
}

export function ClosedMonthLink({ month }: { month: string | null }) {
  const isOwner = useIsOwner();
  if (!isOwner || !month) return null;
  return <TextLink href={closeMonthPath(month)}>{LOCK_TEXTS.seeClose}</TextLink>;
}

export function PeriodClosedAlert({ refusal }: { refusal: PeriodClosedRefusal }) {
  return (
    <Alert variant="destructive" role="alert">
      <CircleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-2">
        <p>{refusal.message}</p>
        <ClosedMonthLink month={refusal.month} />
      </AlertDescription>
    </Alert>
  );
}

export const ClosedMonthContext = createContext<string | null>(null);

export function ClosedMonthHint() {
  return <ClosedMonthLink month={useContext(ClosedMonthContext)} />;
}
