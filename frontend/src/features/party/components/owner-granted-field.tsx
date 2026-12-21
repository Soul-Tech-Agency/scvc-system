"use client";

import { useId } from "react";

import { SHARED_ACCOUNT_USE_OWNER_ONLY } from "@/components/shared/shared-account-use-field";
import { Checkbox } from "@/components/ui/checkbox";
import { Field, FieldContent, FieldDescription, FieldLabel } from "@/components/ui/field";
import type { OwnerGrantedPermission } from "@/lib/permissions";

export function OwnerGrantedField({
  permission,
  checked,
  onChange,
  canGrant,
}: {
  permission: OwnerGrantedPermission;
  checked: boolean;
  onChange: (checked: boolean) => void;
  canGrant: boolean;
}) {
  const id = useId();
  const helpId = `${id}-help`;
  const unavailable = !canGrant && !checked;
  return (
    <Field orientation="horizontal" className="min-h-11">
      <Checkbox
        id={id}
        checked={checked}
        aria-disabled={unavailable || undefined}
        aria-describedby={permission.description || unavailable ? helpId : undefined}
        className={unavailable ? "opacity-50" : undefined}
        onCheckedChange={(next) => {
          if (!unavailable) onChange(next === true);
        }}
      />
      <FieldContent>
        <FieldLabel htmlFor={id} className="wrap-anywhere">
          {permission.label}
        </FieldLabel>
        {permission.description || unavailable ? (
          <FieldDescription id={helpId} className="wrap-anywhere">
            {permission.description}
            {unavailable ? <span className="mt-1 block">{SHARED_ACCOUNT_USE_OWNER_ONLY}</span> : null}
          </FieldDescription>
        ) : null}
      </FieldContent>
    </Field>
  );
}
