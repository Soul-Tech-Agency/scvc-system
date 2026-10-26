"use client";

import { CircleAlert } from "lucide-react";
import { useState } from "react";

import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useRefreshPermissionsOnForbidden } from "@/lib/account/refresh-permissions";
import { isApiError } from "@/lib/api/api-error";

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

export type StaleOptions = { notFoundToast?: boolean; onNotFound?: () => void };

function isStale(error: unknown, { notFoundToast = false }: StaleOptions): boolean {
  if (!isApiError(error)) return false;
  if (error.code === "invalid") return error.field === "quote_id";
  if (error.code === "not_found") return !notFoundToast;
  return STALE_CODES.has(error.code);
}

export function useStaleError(options: StaleOptions = {}) {
  const [message, setMessage] = useState<string | null>(null);
  const refreshPermissions = useRefreshPermissionsOnForbidden();
  const run = async (action: () => Promise<unknown>): Promise<boolean> => {
    setMessage(null);
    try {
      await action();
      return true;
    } catch (error) {
      refreshPermissions(error);
      if (isApiError(error) && error.code === "not_found" && options.notFoundToast) options.onNotFound?.();
      if (isApiError(error) && isStale(error, options)) {
        setMessage(error.message);
        return false;
      }
      throw error;
    }
  };
  return { message, run, reset: () => setMessage(null) };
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
