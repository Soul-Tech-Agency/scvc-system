"use client";

import { CircleAlert } from "lucide-react";
import { useEffect, useId, useRef, useState, type ReactNode } from "react";

import { PendingButton } from "@/components/shared/pending-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Field, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

export const CANCEL_LABEL = "Cancelar";

export type ConfirmDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description: ReactNode;
  confirmLabel: string;
  pendingLabel?: string;
  cancelLabel?: string;
  variant?: "destructive" | "default";
  confirmText?: string;
  onConfirm: () => unknown;
  codes?: readonly string[];
  onCloseAutoFocus?: (event: Event) => void;
};

const UNAUTHENTICATED_STATUS = 401;

function normalizeConfirmation(text: string): string {
  return text.trim().toLocaleLowerCase("pt-BR");
}

export function ConfirmDialog({
  open,
  onOpenChange,
  title,
  description,
  confirmLabel,
  pendingLabel,
  cancelLabel = CANCEL_LABEL,
  variant = "destructive",
  confirmText,
  onConfirm,
  codes = [],
  onCloseAutoFocus,
}: ConfirmDialogProps) {
  const confirmButton = useRef<HTMLButtonElement>(null);
  const [failures, setFailures] = useState(0);
  const inputId = useId();
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [typed, setTyped] = useState("");
  const [wasOpen, setWasOpen] = useState(open);
  const returnFocus = useReturnFocus(onCloseAutoFocus);

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setError(null);
      setTyped("");
      setPending(false);
    }
  }

  useEffect(() => {
    if (failures === 0) return;
    const content = confirmButton.current?.closest("[role='alertdialog']");
    if (!content?.contains(document.activeElement)) confirmButton.current?.focus();
  }, [failures]);

  const matches =
    confirmText === undefined ||
    normalizeConfirmation(typed) === normalizeConfirmation(confirmText);

  const changeOpen = (next: boolean) => {
    if (pending) return;
    onOpenChange(next);
  };

  const confirm = async () => {
    if (pending || !matches) return;
    setError(null);
    setPending(true);
    try {
      await onConfirm();
      setPending(false);
      onOpenChange(false);
    } catch (failure) {
      setPending(false);
      setFailures((count) => count + 1);
      if (isApiError(failure) && codes.includes(failure.code)) {
        setError(failure.message);
      } else if (!isApiError(failure) || failure.status !== UNAUTHENTICATED_STATUS) {
        notify.error(errorMessage(failure));
      }
    }
  };

  return (
    <AlertDialog open={open} onOpenChange={changeOpen}>
      <AlertDialogContent
        onEscapeKeyDown={(event) => {
          if (pending) event.preventDefault();
        }}
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <AlertDialogHeader>
          <AlertDialogTitle>{title}</AlertDialogTitle>
          <AlertDialogDescription className="max-w-prose">
            {description}
          </AlertDialogDescription>
        </AlertDialogHeader>
        {confirmText !== undefined ? (
          <Field>
            <FieldLabel htmlFor={inputId}>Para confirmar, digite {confirmText}</FieldLabel>
            <Input
              id={inputId}
              value={typed}
              autoComplete="off"
              spellCheck={false}
              disabled={pending}
              onChange={(event) => setTyped(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  void confirm();
                }
              }}
            />
          </Field>
        ) : null}
        {error ? (
          <Alert variant="destructive" role="alert">
            <CircleAlert aria-hidden="true" />
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        ) : null}
        <AlertDialogFooter>
          <AlertDialogCancel disabled={pending}>{cancelLabel}</AlertDialogCancel>
          <PendingButton
            ref={confirmButton}
            type="button"
            variant={variant}
            pending={pending}
            pendingLabel={pendingLabel ?? confirmLabel}
            disabled={!matches}
            onClick={() => void confirm()}
          >
            {confirmLabel}
          </PendingButton>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
