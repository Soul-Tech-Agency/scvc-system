"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useId, useState, type ReactNode } from "react";
import { useForm } from "react-hook-form";

import { Form } from "@/components/shared/form";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { isApiError, isHandledByTheShell } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { useReturnFocus } from "@/lib/use-return-focus";

import { DIALOG_TEXTS } from "../lib/texts";
import { reasonSchema, type ReasonInput, type ReasonValues } from "../schemas/period-close-schemas";
import { DialogAlert, ReasonField, dialogMessage } from "./dialog-parts";

const API_ERRORS: ApiErrorOptions<ReasonInput> = { fallback: "none" };

function isReasonFieldError(error: unknown): boolean {
  return isApiError(error) && error.status === 422 && error.code === "invalid" && error.field === "reason";
}

export type ReasonDialogProps = {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  title: string;
  description: string | null;
  children: ReactNode;
  confirmLabel: string;
  pending: boolean;
  onReason: (reason: string) => Promise<unknown>;
  onFailure?: (error: unknown) => boolean;
  onCloseAutoFocus?: (event: Event) => void;
};

export function ReasonDialog({
  open,
  onOpenChange,
  title,
  description,
  children,
  confirmLabel,
  pending,
  onReason,
  onFailure,
  onCloseAutoFocus,
}: ReasonDialogProps) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const descriptionId = useId();
  const consequencesId = useId();
  const [alert, setAlert] = useState<string | null>(null);
  const [wasOpen, setWasOpen] = useState(open);
  const form = useForm<ReasonInput, unknown, ReasonValues>({
    resolver: zodResolver(reasonSchema),
    mode: "onTouched",
    defaultValues: { reason: "" },
  });

  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setAlert(null);
      form.reset({ reason: "" });
    }
  }

  const onSubmit = async ({ reason }: ReasonValues) => {
    setAlert(null);
    try {
      await onReason(reason);
    } catch (error) {
      if (isHandledByTheShell(error)) throw error;
      if (onFailure?.(error)) {
        onOpenChange(false);
        return;
      }
      if (!isReasonFieldError(error)) setAlert(dialogMessage(error));
      throw error;
    }
    onOpenChange(false);
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!pending) onOpenChange(next);
      }}
    >
      <DialogContent
        className="sm:max-w-lg"
        aria-describedby={description ? `${descriptionId} ${consequencesId}` : consequencesId}
        showCloseButton={!pending}
        onOpenAutoFocus={(event) => {
          returnFocus.onOpenAutoFocus();
          event.preventDefault();
          form.setFocus("reason");
        }}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onEscapeKeyDown={(event) => {
          if (pending) event.preventDefault();
        }}
        onInteractOutside={(event) => {
          if (pending) event.preventDefault();
        }}
      >
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
          {description ? <DialogDescription id={descriptionId}>{description}</DialogDescription> : null}
        </DialogHeader>
        <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
          {alert ? <DialogAlert message={alert} /> : null}
          <ReasonField control={form.control} disabled={pending} />
          <div id={consequencesId} className="flex flex-col gap-2 text-sm">
            {children}
          </div>
          <DialogFooter>
            <Button
              type="button"
              variant="outline"
              disabled={pending}
              onClick={() => onOpenChange(false)}
              className="max-sm:h-11"
            >
              {DIALOG_TEXTS.cancel}
            </Button>
            <SubmitButton pendingLabel={DIALOG_TEXTS.reopening} className="max-sm:h-11">
              {confirmLabel}
            </SubmitButton>
          </DialogFooter>
        </Form>
      </DialogContent>
    </Dialog>
  );
}
