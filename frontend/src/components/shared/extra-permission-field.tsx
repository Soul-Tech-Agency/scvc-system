"use client";

import { VideoOff } from "lucide-react";
import { useId } from "react";

import { StatusBadge } from "@/components/shared/status-badge";
import { Checkbox } from "@/components/ui/checkbox";
import { Field, FieldContent, FieldDescription, FieldLabel } from "@/components/ui/field";
import { NOT_CONFIGURED_HELP, NOT_CONFIGURED_LABEL, type ExtraPermission } from "@/lib/permissions";

export const EXTRA_NOT_GRANTABLE_HELP = "Você só pode liberar permissões que você mesmo tem.";

export function NotConfiguredBadge() {
  return <StatusBadge variant="info" icon={VideoOff} label={NOT_CONFIGURED_LABEL} />;
}

export function ExtraPermissionField({
  permission,
  checked,
  onChange,
  canGrant,
  notConfigured,
  disabled = false,
}: {
  permission: ExtraPermission;
  checked: boolean;
  onChange: (checked: boolean) => void;
  canGrant: boolean;
  notConfigured: boolean;
  disabled?: boolean;
}) {
  const id = useId();
  const helpId = `${id}-help`;
  const unavailable = disabled || !canGrant;
  const showLock = checked && Boolean(permission.lockHelp);
  const hasHelp = Boolean(permission.description) || showLock || !canGrant || notConfigured;
  return (
    <Field orientation="horizontal" className="min-h-11">
      <Checkbox
        id={id}
        checked={checked}
        aria-disabled={unavailable || undefined}
        aria-describedby={hasHelp ? helpId : undefined}
        className={unavailable ? "opacity-50" : undefined}
        onCheckedChange={(next) => {
          if (!unavailable) onChange(next === true);
        }}
      />
      <FieldContent>
        <span className="flex flex-wrap items-center gap-2">
          <FieldLabel htmlFor={id} className="wrap-anywhere">
            {permission.label}
          </FieldLabel>
          {notConfigured ? <NotConfiguredBadge /> : null}
        </span>
        {hasHelp ? (
          <FieldDescription id={helpId} className="wrap-anywhere">
            {permission.description}
            {showLock ? <span className="mt-1 block">{permission.lockHelp}</span> : null}
            {!canGrant ? <span className="mt-1 block">{EXTRA_NOT_GRANTABLE_HELP}</span> : null}
            {notConfigured ? <span className="mt-1 block">{NOT_CONFIGURED_HELP}</span> : null}
          </FieldDescription>
        ) : null}
      </FieldContent>
    </Field>
  );
}
