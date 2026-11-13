"use client";

import { useId } from "react";

import { Checkbox } from "@/components/ui/checkbox";
import { Field, FieldContent, FieldDescription, FieldLabel } from "@/components/ui/field";
import { Separator } from "@/components/ui/separator";
import { SHARED_ACCOUNT_USE_LABEL } from "@/lib/permissions";

export const SHARED_ACCOUNT_USE_HELP =
  "Dar baixa em contas a pagar desta companhia com uma conta que outra companhia do mesmo dono ofereceu. Dê junto Criar e Remover em Baixas.";
export const SHARED_ACCOUNT_USE_NO_LINK =
  "Esta companhia ainda não tem vínculo com outra companhia. A permissão só vale quando houver vínculo e uma conta oferecida a esta companhia.";
export const SHARED_ACCOUNT_USE_OWNER_ONLY = "Só um dono pode dar esta permissão.";

export function SharedAccountUseField({
  checked,
  onChange,
  canGrant,
  noLink = false,
  disabled = false,
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
  canGrant: boolean;
  noLink?: boolean;
  disabled?: boolean;
}) {
  const id = useId();
  const helpId = `${id}-help`;
  const unavailable = disabled || (!canGrant && !checked);
  const showReason = !canGrant && !checked;
  return (
    <>
      <Separator />
      <Field orientation="horizontal" className="min-h-11">
        <Checkbox
          id={id}
          checked={checked}
          aria-disabled={unavailable || undefined}
          aria-describedby={helpId}
          className={unavailable ? "opacity-50" : undefined}
          onCheckedChange={(next) => {
            if (!unavailable) onChange(next === true);
          }}
        />
        <FieldContent>
          <FieldLabel htmlFor={id} className="wrap-anywhere">
            {SHARED_ACCOUNT_USE_LABEL}
          </FieldLabel>
          <FieldDescription id={helpId} className="wrap-anywhere">
            {SHARED_ACCOUNT_USE_HELP}
            {noLink ? <span className="mt-1 block">{SHARED_ACCOUNT_USE_NO_LINK}</span> : null}
            {showReason ? <span className="mt-1 block">{SHARED_ACCOUNT_USE_OWNER_ONLY}</span> : null}
          </FieldDescription>
        </FieldContent>
      </Field>
    </>
  );
}
