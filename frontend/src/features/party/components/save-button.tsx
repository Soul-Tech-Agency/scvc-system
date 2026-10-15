"use client";

import { useFormState } from "react-hook-form";

import { SubmitButton } from "@/components/shared/submit-button";

export function SaveButton() {
  const { isDirty } = useFormState();
  return (
    <div className="flex justify-end">
      <SubmitButton pendingLabel="Salvando…" disabled={!isDirty} className="max-sm:h-11 max-sm:w-full">
        Salvar
      </SubmitButton>
    </div>
  );
}
