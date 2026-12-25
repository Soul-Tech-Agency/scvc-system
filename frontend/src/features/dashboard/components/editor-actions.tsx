"use client";

import { useState } from "react";
import { useFormState } from "react-hook-form";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";

import { EDITOR } from "../lib/texts";

export function EditorActions({
  confirming,
  onConfirmingChange,
  onCancel,
  onDiscard,
}: {
  confirming: boolean;
  onConfirmingChange: (open: boolean) => void;
  onCancel: () => void;
  onDiscard: () => void;
}) {
  const { isDirty, isSubmitting } = useFormState();
  return (
    <div data-bottom-actions className="flex flex-col gap-2 border-t bg-background max-md:sticky max-md:bottom-0 max-md:z-10 max-md:-mx-4 max-md:p-4 max-md:pb-[calc(1rem+env(safe-area-inset-bottom))] md:flex-row md:items-center md:justify-between md:pt-4">
      <p className="text-sm text-muted-foreground">{isDirty ? EDITOR.dirty : ""}</p>
      <div className="flex gap-2">
        <Button
          type="button"
          variant="outline"
          className="max-md:h-11 max-md:flex-1"
          disabled={isSubmitting}
          onClick={onCancel}
        >
          {EDITOR.cancel}
        </Button>
        <SubmitButton pendingLabel={EDITOR.saving} className="max-md:h-11 max-md:flex-1">
          {EDITOR.save}
        </SubmitButton>
      </div>
      <ConfirmDialog
        open={confirming}
        onOpenChange={onConfirmingChange}
        title={EDITOR.discardTitle}
        description={EDITOR.discardDescription}
        cancelLabel={EDITOR.keepEditing}
        confirmLabel={EDITOR.discard}
        onConfirm={onDiscard}
      />
    </div>
  );
}

export function useDiscard(isDirty: boolean, onLeave: () => void) {
  const [confirming, setConfirming] = useState(false);
  return {
    confirming,
    setConfirming,
    cancel: () => (isDirty ? setConfirming(true) : onLeave()),
  };
}
