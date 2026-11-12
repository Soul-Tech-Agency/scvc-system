"use client";

import { useId } from "react";

import { Checkbox } from "@/components/ui/checkbox";
import { Field, FieldContent, FieldDescription, FieldLabel } from "@/components/ui/field";
import { SHARED_ACCOUNT_USE_LABEL } from "@/lib/permissions";

export const SHARED_ACCOUNT_USE_HELP =
  "Dar baixa em contas a pagar desta companhia com uma conta que outra companhia do mesmo dono ofereceu. Dê junto Criar e Remover em Baixas. Só um dono dá esta permissão.";
export const SHARED_ACCOUNT_USE_OWNER_ONLY = "Só um dono pode dar esta permissão.";

export function SharedAccountUseField({
  checked,
  onChange,
  canGrant,
  disabled = false,
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
  canGrant: boolean;
  disabled?: boolean;
}) {
  const id = useId();
  const helpId = `${id}-help`;
  const enabled = !disabled && (canGrant || checked);
  return (
    <Field orientation="horizontal">
      <Checkbox
        id={id}
        checked={checked}
        disabled={!enabled}
        aria-describedby={helpId}
        onCheckedChange={(next) => onChange(next === true)}
      />
      <FieldContent>
        <FieldLabel htmlFor={id}>{SHARED_ACCOUNT_USE_LABEL}</FieldLabel>
        <FieldDescription id={helpId}>
          {SHARED_ACCOUNT_USE_HELP}
          {canGrant || checked ? null : <span className="mt-1 block">{SHARED_ACCOUNT_USE_OWNER_ONLY}</span>}
        </FieldDescription>
      </FieldContent>
    </Field>
  );
}
