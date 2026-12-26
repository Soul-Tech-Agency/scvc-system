"use client";

import { useState, type ReactNode } from "react";
import { useFormState } from "react-hook-form";

import { CANCEL_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

export const DISCARD_CHANGES = {
  title: "Descartar as alterações?",
  description: "O que você digitou será perdido.",
  confirm: "Descartar",
  cancel: "Continuar editando",
};

export type FormActionsProps = {
  submitLabel: string;
  pendingLabel: string;
  onCancel: () => void;
  cancelLabel?: string;
  secondaryAction?: ReactNode;
  submitDisabled?: boolean;
  submitDescribedBy?: string;
  summary?: ReactNode;
  stickyWhenDirty?: boolean;
};

export function FormActions({
  submitLabel,
  pendingLabel,
  onCancel,
  cancelLabel = CANCEL_LABEL,
  secondaryAction,
  submitDisabled,
  submitDescribedBy,
  summary,
  stickyWhenDirty = false,
}: FormActionsProps) {
  const { isDirty } = useFormState();
  const [confirming, setConfirming] = useState(false);

  const cancel = () => {
    if (isDirty) {
      setConfirming(true);
      return;
    }
    onCancel();
  };

  const buttons = (
    <>
      <Button
        type="button"
        variant="outline"
        className="max-md:flex-1"
        onClick={cancel}
      >
        {cancelLabel}
      </Button>
      {secondaryAction ? <div className="max-md:hidden">{secondaryAction}</div> : null}
      <SubmitButton
        pendingLabel={pendingLabel}
        disabled={submitDisabled}
        aria-describedby={submitDescribedBy}
        className="max-md:flex-1"
      >
        {submitLabel}
      </SubmitButton>
      <ConfirmDialog
        open={confirming}
        onOpenChange={setConfirming}
        title={DISCARD_CHANGES.title}
        description={DISCARD_CHANGES.description}
        confirmLabel={DISCARD_CHANGES.confirm}
        cancelLabel={DISCARD_CHANGES.cancel}
        onConfirm={onCancel}
      />
    </>
  );

  if (summary !== undefined) {
    return (
      <div
        data-slot="form-actions"
        data-bottom-actions
        className="sticky bottom-0 z-10 -mx-4 flex flex-col gap-2 border-t bg-background p-4 pb-[calc(1rem+env(safe-area-inset-bottom))] md:mx-0 md:flex-row md:items-center md:justify-between md:px-0"
      >
        <div className="min-w-0">{summary}</div>
        <div className="flex flex-wrap gap-2">{buttons}</div>
      </div>
    );
  }

  const isSticky = !stickyWhenDirty || isDirty;
  return (
    <div
      data-slot="form-actions"
      data-bottom-actions={isSticky || undefined}
      className={cn(
        "flex flex-wrap gap-2 md:justify-end print:hidden",
        isSticky &&
          "max-md:sticky max-md:bottom-0 max-md:z-10 max-md:-mx-4 max-md:border-t max-md:bg-background max-md:p-4 max-md:pb-[calc(1rem+env(safe-area-inset-bottom))]",
      )}
    >
      {buttons}
    </div>
  );
}
