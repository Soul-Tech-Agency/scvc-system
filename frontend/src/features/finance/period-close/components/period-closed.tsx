"use client";

import { CircleAlert } from "lucide-react";

import { Alert, AlertDescription } from "@/components/ui/alert";
import { isApiError } from "@/lib/api/api-error";

export const PERIOD_CLOSED = "period_closed";

export function periodClosedMessage(error: unknown): string | null {
  return isApiError(error) && error.code === PERIOD_CLOSED ? error.message : null;
}

export function PeriodClosedAlert({ message }: { message: string }) {
  return (
    <Alert variant="destructive" role="alert">
      <CircleAlert aria-hidden="true" />
      <AlertDescription>{message}</AlertDescription>
    </Alert>
  );
}
