"use client";

import { useRef, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ApiError } from "@/lib/api/api-error";

export const UNCONFIRMED_CODE = "unconfirmed";

export type FormQuestion = { title: string; lines: readonly string[]; confirmLabel: string; cancelLabel?: string };

type Pending = {
  id: number;
  question: FormQuestion;
  send: () => Promise<unknown>;
  resolve: () => void;
  reject: (reason: unknown) => void;
};

export function useConfirmInForm({ onBack }: { onBack: () => void }) {
  const [pending, setPending] = useState<Pending | null>(null);
  const [open, setOpen] = useState(false);
  const settled = useRef(false);
  const wentBack = useRef(false);

  const ask = (question: FormQuestion, send: () => Promise<unknown>) =>
    new Promise<void>((resolve, reject) => {
      settled.current = false;
      wentBack.current = false;
      setPending((last) => ({ id: (last?.id ?? 0) + 1, question, send, resolve, reject }));
      setOpen(true);
    });

  const confirm = async () => {
    if (!pending) return;
    settled.current = true;
    try {
      await pending.send();
      pending.resolve();
    } catch (error) {
      window.setTimeout(() => pending.reject(error), 0);
    }
  };

  const changeOpen = (next: boolean) => {
    if (next) return;
    setOpen(false);
    if (!pending || settled.current) return;
    settled.current = true;
    wentBack.current = true;
    pending.reject(new ApiError({ status: 0, code: UNCONFIRMED_CODE, message: "" }));
  };

  const dialog = (
    <ConfirmDialog
      key={pending?.id ?? 0}
      open={open}
      onOpenChange={changeOpen}
      title={pending?.question.title ?? ""}
      description={pending?.question.lines.map((line) => (
        <span key={line} className="mt-2 block wrap-anywhere first:mt-0">
          {line}
        </span>
      ))}
      confirmLabel={pending?.question.confirmLabel ?? ""}
      pendingLabel="Salvando…"
      cancelLabel={pending?.question.cancelLabel ?? "Voltar"}
      variant="default"
      onConfirm={confirm}
      onCloseAutoFocus={(event) => {
        event.preventDefault();
        if (!wentBack.current) return;
        wentBack.current = false;
        onBack();
      }}
    />
  );

  return { ask, dialog };
}
