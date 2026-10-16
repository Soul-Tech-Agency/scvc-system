"use client";

import type { Ref } from "react";

import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { cn } from "@/lib/utils";

import { useTaxProfiles, type TaxProfile } from "../api/tax-profiles";
import { SYSTEM_BADGE_LABEL } from "../lib/labels";
import { SystemBadge } from "./fiscal-badges";

export const TAX_PROFILES_NO_PERMISSION = "Você não tem permissão para ver os perfis de cliente.";
export const TAX_PROFILE_PLACEHOLDER = "Escolha o tipo de cliente";

export type LeadingOption = { value: string; label: string };

export function TaxProfileSelect({
  id,
  value,
  onChange,
  onBlur,
  leading,
  placeholder = TAX_PROFILE_PLACEHOLDER,
  disabled,
  className,
  ref,
  ...aria
}: {
  id?: string;
  value: string | null;
  onChange: (value: string) => void;
  onBlur?: () => void;
  leading?: LeadingOption;
  placeholder?: string;
  disabled?: boolean;
  className?: string;
  ref?: Ref<HTMLButtonElement>;
  "aria-invalid"?: true | undefined;
  "aria-describedby"?: string | undefined;
  "aria-required"?: true | undefined;
  "aria-labelledby"?: string | undefined;
}) {
  const canRead = useCan("tax_profile:read");
  const profiles = useTaxProfiles({ enabled: canRead });
  if (!canRead) {
    return (
      <p id={id} className="text-sm text-muted-foreground">
        {TAX_PROFILES_NO_PERMISSION}
      </p>
    );
  }
  if (profiles.isPending) {
    return (
      <>
        <span className="sr-only">Carregando…</span>
        <Skeleton data-testid="tax-profile-select-skeleton" className="h-9 w-full max-md:h-11" />
      </>
    );
  }
  const options: TaxProfile[] = profiles.data?.data ?? [];
  const chosen = options.find((profile) => profile.id === value);
  const label = leading && value === leading.value ? leading.label : (chosen?.name ?? null);
  return (
    <Select
      value={label === null ? "" : (value ?? "")}
      onValueChange={onChange}
      disabled={disabled}
      onOpenChange={(open) => {
        if (!open) onBlur?.();
      }}
    >
      <SelectTrigger id={id} ref={ref} {...aria} className={cn("w-full max-md:h-11", className)}>
        <SelectValue placeholder={placeholder}>{label}</SelectValue>
      </SelectTrigger>
      <SelectContent position="popper" align="start">
        {leading ? <SelectItem value={leading.value}>{leading.label}</SelectItem> : null}
        {options.map((profile) => (
          <SelectItem key={profile.id} value={profile.id} textValue={profile.name}>
            <span className="flex items-center gap-2">
              {profile.name}
              {profile.system_key ? (
                <>
                  <span className="sr-only">{`, ${SYSTEM_BADGE_LABEL}`}</span>
                  <span aria-hidden="true">
                    <SystemBadge />
                  </span>
                </>
              ) : null}
            </span>
          </SelectItem>
        ))}
      </SelectContent>
    </Select>
  );
}
