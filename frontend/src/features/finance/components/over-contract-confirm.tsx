"use client";

import { useState, type ReactNode } from "react";

import { CANCEL_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { isApiError, type ApiError } from "@/lib/api/api-error";

export const OVER_CONTRACT_TEXTS = { title: "Lançar acima do contrato?", confirm: "Lançar assim mesmo" };

export function isOverContract(error: unknown): error is ApiError {
  return isApiError(error) && (error.code === "allocation_over_contract" || error.code === "over_contract_changed");
}

export function useOverContractConfirm(texts: { title: string; confirm: string } = OVER_CONTRACT_TEXTS) {
  const [pending, setPending] = useState<{ message: ReactNode; resolve: (confirmed: boolean) => void } | null>(null);
  const answer = (confirmed: boolean) => {
    pending?.resolve(confirmed);
    setPending(null);
  };
  const ask = (message: ReactNode) => new Promise<boolean>((resolve) => setPending({ message, resolve }));
  const dialog = pending ? (
    <ConfirmDialog
      open
      onOpenChange={(next) => {
        if (!next) answer(false);
      }}
      title={texts.title}
      description={pending.message}
      confirmLabel={texts.confirm}
      cancelLabel={CANCEL_LABEL}
      variant="default"
      onConfirm={() => answer(true)}
    />
  ) : null;
  return { ask, dialog };
}
