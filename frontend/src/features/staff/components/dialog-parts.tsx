"use client";

import { CircleAlert, Info, TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";

import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { NETWORK_ERROR_CODE, errorMessage, isApiError } from "@/lib/api/api-error";

import { NETWORK_TEXT, REFRESH_LABEL } from "../lib/labels";

export type Problem = {
  variant: "destructive" | "warning" | "info";
  message: ReactNode;
  refresh?: boolean;
};

export function problemOf(error: unknown): Problem {
  const network = isApiError(error) && error.code === NETWORK_ERROR_CODE;
  return {
    variant: "destructive",
    message: network ? NETWORK_TEXT : errorMessage(error),
    refresh: isApiError(error) && error.code === "conflict",
  };
}

const ICONS = { destructive: CircleAlert, warning: TriangleAlert, info: Info } as const;

export function ProblemAlert({
  problem,
  onRefresh,
  refreshing = false,
  children,
}: {
  problem: Problem;
  onRefresh?: () => void;
  refreshing?: boolean;
  children?: ReactNode;
}) {
  const Icon = ICONS[problem.variant];
  return (
    <Alert variant={problem.variant} role={problem.variant === "info" ? "status" : "alert"} tabIndex={-1} data-form-alert="">
      <Icon aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{problem.message}</p>
        {children}
        {problem.refresh && onRefresh ? (
          <PendingButton
            type="button"
            variant="outline"
            className="text-foreground"
            pending={refreshing}
            pendingLabel="Atualizando…"
            onClick={onRefresh}
          >
            {REFRESH_LABEL}
          </PendingButton>
        ) : null}
      </AlertDescription>
    </Alert>
  );
}

export function InfoLine({ id, children }: { id?: string; children: ReactNode }) {
  return (
    <Alert id={id} variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription>{children}</AlertDescription>
    </Alert>
  );
}
