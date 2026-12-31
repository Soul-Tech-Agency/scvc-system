"use client";

import { useRef, useState, type ReactNode } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { isApiError } from "@/lib/api/api-error";

export const NEGATIVE_BALANCE_UNCONFIRMED = "negative_balance_unconfirmed";

const TITLE = "O saldo do produtor vai ficar negativo";
const QUESTION = "Lançar assim? Depois, faça uma transferência para ele.";
const CONFIRM_LABEL = "Lançar assim";
const PENDING_LABEL = "Lançando…";
const BACK_LABEL = "Voltar";

export function isNegativeBalanceUnconfirmed(error: unknown): boolean {
  return isApiError(error) && error.code === NEGATIVE_BALANCE_UNCONFIRMED;
}

export type NegativeBalanceContent = {
  title: string;
  description: ReactNode;
};

type Pending = {
  message: string;
  content: NegativeBalanceContent | null;
  send: () => Promise<unknown>;
  resolve: () => void;
  reject: (reason: unknown) => void;
  refusal: unknown;
};

export function useNegativeBalanceConfirm({ onBack }: { onBack: () => void }) {
  const [pending, setPending] = useState<Pending | null>(null);
  const [open, setOpen] = useState(false);
  const wentBack = useRef(false);
  const settled = useRef(false);

  const ask = (
    refusal: unknown,
    send: () => Promise<unknown>,
    content: NegativeBalanceContent | null = null,
  ) =>
    new Promise<void>((resolve, reject) => {
      const message = isApiError(refusal) ? refusal.message : "";
      wentBack.current = false;
      settled.current = false;
      setPending({ message, content, send, resolve, reject, refusal });
      setOpen(true);
    });

  const handleConfirm = async () => {
    if (!pending) return;
    settled.current = true;
    try {
      await pending.send();
      pending.resolve();
    } catch (error) {
      pending.reject(error);
    }
  };

  const handleOpenChange = (next: boolean) => {
    if (next) return;
    setOpen(false);
    if (!pending || settled.current) return;
    settled.current = true;
    wentBack.current = true;
    pending.reject(pending.refusal);
  };

  const dialog = (
    <ConfirmDialog
      open={open}
      onOpenChange={handleOpenChange}
      title={pending?.content?.title ?? TITLE}
      description={
        pending?.content ? (
          pending.content.description
        ) : (
          <>
            <span className="block">{pending?.message}</span>
            <span className="mt-2 block">{QUESTION}</span>
          </>
        )
      }
      confirmLabel={CONFIRM_LABEL}
      pendingLabel={PENDING_LABEL}
      cancelLabel={BACK_LABEL}
      variant="default"
      onConfirm={handleConfirm}
      onCloseAutoFocus={(event) => {
        event.preventDefault();
        setPending(null);
        if (!wentBack.current) return;
        wentBack.current = false;
        onBack();
      }}
    />
  );

  return { ask, dialog };
}
