"use client";

import type { ComponentProps, ReactNode } from "react";
import { useFormState } from "react-hook-form";

import { PendingButton } from "@/components/shared/pending-button";
import { Button } from "@/components/ui/button";

export type SubmitButtonProps = Omit<ComponentProps<typeof Button>, "type"> & {
  pendingLabel: ReactNode;
};

export function SubmitButton({ pendingLabel, ...props }: SubmitButtonProps) {
  const { isSubmitting } = useFormState();
  return (
    <PendingButton
      {...props}
      type="submit"
      pending={isSubmitting}
      pendingLabel={pendingLabel}
    />
  );
}
