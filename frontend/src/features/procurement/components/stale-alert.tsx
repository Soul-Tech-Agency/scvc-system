"use client";

import { CircleAlert, Info } from "lucide-react";
import { useState } from "react";

import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useRefreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { isApiError } from "@/lib/api/api-error";

import type { RequestChange } from "../lib/request-changes";

export const BACK_LABEL = "Voltar";
export const REFRESH_LABEL = "Atualizar";

const STALE_CODES = new Set([
  "conflict",
  "not_found",
  "purchase_request_choice_made",
  "purchase_request_bought",
  "purchase_request_canceled",
  "purchase_request_not_awaiting_approval",
  "purchase_request_no_choice",
  "purchase_request_not_bought",
  "purchase_request_has_expense",
  "purchase_request_awaiting_approval",
  "approval_required",
  "approval_not_required",
  "choice_not_approved",
]);

export type StaleOptions = { notFoundToast?: boolean; onNotFound?: () => void; version?: number; keepsForm?: boolean };

export const CONFLICT_SHOWN = { conflict: "none" } as const;

type Stale = { message: string; code: string; version: number | undefined };

function isStale(error: unknown, { notFoundToast = false }: StaleOptions): boolean {
  if (!isApiError(error)) return false;
  if (error.code === "invalid") return error.field === "quote_id";
  if (error.code === "not_found") return !notFoundToast;
  return STALE_CODES.has(error.code);
}

export function useStaleError(options: StaleOptions = {}) {
  const [stale, setStale] = useState<Stale | null>(null);
  const refreshPermissions = useRefreshPermissionsOnForbidden();
  const run = async (action: () => Promise<unknown>): Promise<boolean> => {
    setStale(null);
    try {
      await action();
      return true;
    } catch (error) {
      refreshPermissions(error);
      if (isApiError(error) && error.code === "not_found" && options.notFoundToast) options.onNotFound?.();
      if (isApiError(error) && isStale(error, options)) {
        setStale({ message: error.message, code: error.code, version: options.version });
        if (options.keepsForm && error.code === "conflict") throw error;
        return false;
      }
      throw error;
    }
  };
  const shown = stale?.version === options.version ? stale : null;
  return { message: shown?.message ?? null, isConflict: shown?.code === "conflict", run, reset: () => setStale(null) };
}

export function StaleAlert({ message, onRefresh }: { message: string | null; onRefresh: () => void }) {
  if (!message) return null;
  return (
    <Alert variant="destructive" role="alert">
      <CircleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-2">
        <p>{message}</p>
        <Button type="button" variant="outline" size="sm" onClick={onRefresh} className="max-sm:h-11">
          {REFRESH_LABEL}
        </Button>
      </AlertDescription>
    </Alert>
  );
}

export function ChangedAlert({ changes }: { changes: readonly RequestChange[] }) {
  if (changes.length === 0) return null;
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertTitle>O pedido mudou. O que você digitou continua aqui.</AlertTitle>
      <AlertDescription>
        <LabeledValueList>
          {changes.map((change) => (
            <LabeledValue key={change.id} label={change.label} value={change.value} />
          ))}
        </LabeledValueList>
      </AlertDescription>
    </Alert>
  );
}
