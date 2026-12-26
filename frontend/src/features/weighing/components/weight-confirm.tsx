"use client";

import { useRef, useState, type ReactNode } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ApiError, isApiError } from "@/lib/api/api-error";
import { formatQuantity } from "@/lib/units";

export const WEIGHT_CONFIRMATION_REQUIRED = "weight_confirmation_required";
export const WEIGHT_NOT_CONFIRMED = "weight_not_confirmed";
export const WEIGHT_CONFIRM_TEXT =
  "O peso bruto é de 60.000 kg ou mais. Confira se você não digitou um número a mais. O limite é 100.000 kg.";
const BACK_LABEL = "Voltar";

export function weightConfirmTitle(grossKg: number): string {
  return `Confirmar o peso bruto de ${formatQuantity(grossKg, "kg", { base: "kg" })}?`;
}

export function isWeightConfirmationRequired(error: unknown): boolean {
  return isApiError(error) && error.code === WEIGHT_CONFIRMATION_REQUIRED;
}

export function notConfirmedError(): ApiError {
  return new ApiError({ status: 0, code: WEIGHT_NOT_CONFIRMED, message: "" });
}

type Pending<T> = {
  grossKg: number;
  details: ReactNode;
  send: () => Promise<T>;
  resolve: (value: T) => void;
  reject: (reason: unknown) => void;
};

export function useWeightConfirm<T>({ confirmLabel, pendingLabel }: { confirmLabel: string; pendingLabel: string }) {
  const [pending, setPending] = useState<Pending<T> | null>(null);
  const [open, setOpen] = useState(false);
  const settled = useRef(false);
  const closedByConfirm = useRef(false);
  const failed = useRef(false);

  const ask = (grossKg: number, send: () => Promise<T>, details: ReactNode = null) =>
    new Promise<T>((resolve, reject) => {
      settled.current = false;
      setPending({ grossKg, details, send, resolve, reject });
      setOpen(true);
    });

  const handleConfirm = async () => {
    if (!pending) return;
    settled.current = true;
    let outcome: { ok: true; value: T } | { ok: false; error: unknown };
    try {
      outcome = { ok: true, value: await pending.send() };
    } catch (error) {
      outcome = { ok: false, error };
    }
    setOpen(false);
    closedByConfirm.current = true;
    failed.current = !outcome.ok;
    if (outcome.ok) pending.resolve(outcome.value);
    else pending.reject(outcome.error);
  };

  const handleOpenChange = (next: boolean) => {
    if (next) return;
    if (closedByConfirm.current) {
      closedByConfirm.current = false;
      return;
    }
    setOpen(false);
    if (!pending || settled.current) return;
    settled.current = true;
    pending.reject(notConfirmedError());
  };

  const dialog = (
    <ConfirmDialog
      open={open}
      onOpenChange={handleOpenChange}
      title={pending ? weightConfirmTitle(pending.grossKg) : ""}
      description={
        <>
          <span className="block">{WEIGHT_CONFIRM_TEXT}</span>
          {pending?.details ? <span className="mt-2 block tabular-nums">{pending.details}</span> : null}
        </>
      }
      confirmLabel={confirmLabel}
      pendingLabel={pendingLabel}
      cancelLabel={BACK_LABEL}
      variant="default"
      onConfirm={handleConfirm}
      onCloseAutoFocus={(event) => {
        if (failed.current && document.activeElement !== document.body) event.preventDefault();
        failed.current = false;
      }}
    />
  );

  return { ask, dialog };
}
