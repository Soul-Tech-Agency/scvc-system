import type { ReactNode } from "react";

import { PendingButton } from "@/components/shared/pending-button";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

export const STEP_BACK_LABEL = "Voltar";
export const STEP_NEXT_LABEL = "Continuar";
export const BACK_TO_REVIEW_LABEL = "Voltar à conferência";

export type StepActionsProps = {
  submitLabel: string;
  pendingLabel?: string;
  pending?: boolean;
  submitDisabled?: boolean;
  submitDescribedBy?: string;
  onBack?: () => void;
  secondary?: ReactNode;
  className?: string;
};

export function StepActions({
  submitLabel,
  pendingLabel,
  pending = false,
  submitDisabled,
  submitDescribedBy,
  onBack,
  secondary,
  className,
}: StepActionsProps) {
  return (
    <div
      data-slot="step-actions"
      data-bottom-actions
      className={cn(
        "flex flex-wrap gap-2 max-md:sticky max-md:bottom-0 max-md:z-10 max-md:-mx-4 max-md:border-t max-md:bg-background max-md:p-4 max-md:pb-[calc(1rem+env(safe-area-inset-bottom))] md:justify-end print:hidden",
        className,
      )}
    >
      {onBack ? (
        <Button type="button" variant="outline" className="max-md:flex-1" onClick={onBack}>
          {STEP_BACK_LABEL}
        </Button>
      ) : null}
      {secondary ? <div className="max-md:hidden">{secondary}</div> : null}
      <PendingButton
        type="submit"
        pending={pending}
        pendingLabel={pendingLabel ?? submitLabel}
        disabled={submitDisabled}
        aria-describedby={submitDescribedBy}
        className="max-md:h-auto max-md:min-h-12 max-md:flex-1 max-md:whitespace-normal"
      >
        {submitLabel}
      </PendingButton>
    </div>
  );
}
