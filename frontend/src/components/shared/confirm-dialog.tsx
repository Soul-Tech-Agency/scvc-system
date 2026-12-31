"use client";

import { CircleAlert } from "lucide-react";
import { useEffect, useId, useRef, useState, type ReactNode } from "react";

import { FieldErrorMessage } from "@/components/shared/form-field";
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
import { Field, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Input } from "@/components/ui/input";
import { Textarea } from "@/components/ui/textarea";
import {
  errorMessage,
  isApiError,
  isHandledByTheShell,
} from "@/lib/api/api-error";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

export const CANCEL_LABEL = "Cancelar";
export const CLOSE_LABEL = "Fechar";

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
  confirmTextLabel?: string;
  ignoreAccents?: boolean;
  reason?: { label: string; required: string; field?: string; help?: string };
  onConfirm: (reason: string) => unknown;
  codes?: readonly string[];
  codeHints?: Partial<Record<string, ReactNode | ((error: unknown) => ReactNode)>>;
  blockingCodes?: Partial<Record<string, ReactNode | ((error: unknown) => ReactNode)>>;
  notice?: ReactNode;
  noticeDescribes?: boolean;
  refused?: boolean;
  confirmDisabled?: boolean;
  onError?: (error: unknown) => void;
  onCloseAutoFocus?: (event: Event) => void;
};

function normalizeConfirmation(text: string, ignoreAccents: boolean): string {
  const trimmed = text.trim().toLocaleLowerCase("pt-BR");
  return ignoreAccents ? trimmed.normalize("NFD").replace(/\p{Diacritic}/gu, "") : trimmed;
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
  confirmTextLabel,
  ignoreAccents = false,
  reason,
  onConfirm,
  codes = [],
  codeHints,
  blockingCodes,
  notice,
  noticeDescribes = false,
  refused = false,
  confirmDisabled = false,
  onError,
  onCloseAutoFocus,
}: ConfirmDialogProps) {
  const confirmButton = useRef<HTMLButtonElement>(null);
  const [failures, setFailures] = useState(0);
  const inputId = useId();
  const noticeId = (noticeDescribes || refused) && notice ? `${inputId}-notice` : undefined;
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [hint, setHint] = useState<ReactNode>(null);
  const [blocked, setBlocked] = useState<{ hint: ReactNode } | null>(null);
  const onlyCloses = refused || blocked !== null;
  const [typed, setTyped] = useState("");
  const reasonField = useRef<HTMLTextAreaElement>(null);
  const [reasonText, setReasonText] = useState("");
  const [reasonError, setReasonError] = useState<string | null>(null);
  const [wasOpen, setWasOpen] = useState(open);
  const returnFocus = useReturnFocus(onCloseAutoFocus);

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setError(null);
      setHint(null);
      setBlocked(null);
      setTyped("");
      setReasonText("");
      setReasonError(null);
      setPending(false);
    }
  }

  const closeButton = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (failures === 0 && !refused) return;
    const focusAfterError = () => {
      const target = closeButton.current ?? confirmButton.current;
      const content = target?.closest("[role='alertdialog']");
      if (closeButton.current || !content?.contains(document.activeElement)) target?.focus();
    };
    focusAfterError();
    const timer = window.setTimeout(focusAfterError, 0);
    return () => window.clearTimeout(timer);
  }, [failures, refused]);

  const matches =
    confirmText === undefined ||
    normalizeConfirmation(typed, ignoreAccents) === normalizeConfirmation(confirmText, ignoreAccents);

  const changeOpen = (next: boolean) => {
    if (pending) return;
    onOpenChange(next);
  };

  const refuseReason = (message: string) => {
    setReasonError(message);
    reasonField.current?.focus();
  };

  const confirm = async () => {
    if (pending || confirmDisabled || !matches) return;
    setError(null);
    setHint(null);
    const givenReason = reasonText.trim();
    if (reason && givenReason === "") {
      refuseReason(reason.required);
      return;
    }
    setReasonError(null);
    setPending(true);
    try {
      await (reason ? onConfirm(givenReason) : (onConfirm as () => unknown)());
      setPending(false);
      onOpenChange(false);
    } catch (failure) {
      setPending(false);
      if (reason && isApiError(failure) && failure.code === "invalid" && failure.field === (reason.field ?? "reason")) {
        refuseReason(failure.message);
        return;
      }
      setFailures((count) => count + 1);
      onError?.(failure);
      if (isApiError(failure) && blockingCodes && failure.code in blockingCodes) {
        setError(failure.message);
        const blockingHint = blockingCodes[failure.code];
        setBlocked({ hint: typeof blockingHint === "function" ? blockingHint(failure) : blockingHint });
      } else if (isApiError(failure) && codes.includes(failure.code)) {
        setError(failure.message);
        const hint = codeHints?.[failure.code];
        setHint((typeof hint === "function" ? hint(failure) : hint) ?? null);
      } else if (!isHandledByTheShell(failure)) {
        notify.error(errorMessage(failure));
      }
    }
  };

  return (
    <AlertDialog open={open} onOpenChange={changeOpen}>
      <AlertDialogContent
        aria-describedby={noticeId}
        onEscapeKeyDown={(event) => {
          if (pending) event.preventDefault();
        }}
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <AlertDialogHeader>
          <AlertDialogTitle>{title}</AlertDialogTitle>
          {refused ? null : (
            <AlertDialogDescription className="max-w-prose">
              {description}
            </AlertDialogDescription>
          )}
        </AlertDialogHeader>
        {confirmText !== undefined && !onlyCloses ? (
          <Field>
            <FieldLabel htmlFor={inputId}>
              {confirmTextLabel ?? `Para confirmar, digite ${confirmText}`}
            </FieldLabel>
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
        {noticeId ? <div id={noticeId}>{notice}</div> : notice}
        {reason && !onlyCloses ? (
          <Field data-invalid={reasonError !== null || undefined}>
            <FieldLabel htmlFor={`${inputId}-reason`}>{reason.label}</FieldLabel>
            <Textarea
              ref={reasonField}
              id={`${inputId}-reason`}
              value={reasonText}
              rows={3}
              autoComplete="off"
              readOnly={pending}
              aria-required
              aria-invalid={reasonError !== null || undefined}
              aria-describedby={
                reasonError !== null ? `${inputId}-reason-error` : reason.help ? `${inputId}-reason-help` : undefined
              }
              className="max-h-40"
              onChange={(event) => {
                setReasonText(event.target.value);
                setReasonError(null);
              }}
            />
            {reasonError !== null ? (
              <FieldErrorMessage id={`${inputId}-reason-error`} message={reasonError} />
            ) : reason.help ? (
              <FieldDescription id={`${inputId}-reason-help`}>{reason.help}</FieldDescription>
            ) : null}
          </Field>
        ) : null}
        {error ? (
          <Alert variant="destructive" role="alert">
            <CircleAlert aria-hidden="true" />
            <AlertDescription>
              <p>{error}</p>
              {blocked?.hint ? <p>{blocked.hint}</p> : null}
              {hint ? <p>{hint}</p> : null}
            </AlertDescription>
          </Alert>
        ) : null}
        <AlertDialogFooter>
          <AlertDialogCancel ref={onlyCloses ? closeButton : undefined} disabled={pending}>
            {onlyCloses ? CLOSE_LABEL : cancelLabel}
          </AlertDialogCancel>
          {onlyCloses ? null : (
            <PendingButton
              ref={confirmButton}
              type="button"
              variant={variant}
              pending={pending}
              pendingLabel={pendingLabel ?? confirmLabel}
              disabled={confirmDisabled || !matches}
              onClick={() => void confirm()}
            >
              {confirmLabel}
            </PendingButton>
          )}
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
