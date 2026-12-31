"use client";

import { useRef, useState, type ReactNode } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { isApiError } from "@/lib/api/api-error";

export const NEGATIVE_BALANCE_UNCONFIRMED = "negative_balance_unconfirmed";

const TITLE = "O saldo do produtor vai ficar negativo";
const questionFor = (grain: boolean) =>
  `Lançar assim? Depois, transfira ${grain ? "grão" : "o produto"} para ele.`;
const CONFIRM_LABEL = "Lançar assim";
const PENDING_LABEL = "Lançando…";
const BACK_LABEL = "Voltar";

export function isNegativeBalanceUnconfirmed(error: unknown): boolean {
  return isApiError(error) && error.code === NEGATIVE_BALANCE_UNCONFIRMED;
}

export type NegativeBalanceContent = {
  title: string;
  description: ReactNode;
  confirmLabel?: string;
  pendingLabel?: string;
};

type Pending = {
  message: string;
  grain: boolean;
  content: NegativeBalanceContent | null;
  send: () => Promise<void>;
  reject: (reason: unknown) => void;
  refusal: unknown;
};

export function useNegativeBalanceConfirm({ onBack }: { onBack: () => void }) {
  const [pending, setPending] = useState<Pending | null>(null);
  const [open, setOpen] = useState(false);
  const wentBack = useRef(false);
  const settled = useRef(false);

  const ask = <T,>(
    refusal: unknown,
    send: () => Promise<T>,
    content: NegativeBalanceContent | string | null = null,
    grain = true,
  ) =>
    new Promise<T>((resolve, reject) => {
      const message = typeof content === "string" ? content : isApiError(refusal) ? refusal.message : "";
      wentBack.current = false;
      settled.current = false;
      setPending({
        message,
        grain,
        content: typeof content === "string" ? null : content,
        send: async () => resolve(await send()),
        reject,
        refusal,
      });
      setOpen(true);
    });

  const handleConfirm = async () => {
    if (!pending) return;
    settled.current = true;
    try {
      await pending.send();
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
            <span className="mt-2 block">{questionFor(pending?.grain ?? true)}</span>
          </>
        )
      }
      confirmLabel={pending?.content?.confirmLabel ?? CONFIRM_LABEL}
      pendingLabel={pending?.content?.pendingLabel ?? PENDING_LABEL}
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
