"use client";

import { CircleAlert } from "lucide-react";

import { PendingButton } from "@/components/shared/pending-button";
import type { ReactNode } from "react";

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";

import { REFRESH_LABEL } from "../lib/conflict";

export function ConflictAlert({
  message,
  onRefresh,
  refreshing,
  title,
  actionLabel = REFRESH_LABEL,
  children,
}: {
  message: string;
  onRefresh: () => void;
  refreshing: boolean;
  title?: string;
  actionLabel?: string;
  children?: ReactNode;
}) {
  return (
    <Alert variant="destructive" role="alert">
      <CircleAlert aria-hidden="true" />
      {title ? <AlertTitle>{title}</AlertTitle> : null}
      <AlertDescription className="flex flex-col items-start gap-3">
        <p>{message}</p>
        <PendingButton
          type="button"
          variant="outline"
          className="text-foreground"
          pending={refreshing}
          pendingLabel="Atualizando…"
          onClick={onRefresh}
        >
          {actionLabel}
        </PendingButton>
        {children}
      </AlertDescription>
    </Alert>
  );
}
