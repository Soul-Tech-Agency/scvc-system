"use client";

import { UserRound } from "lucide-react";

import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { useCan } from "@/lib/account/active-company-context";

import { GRAIN_DEBT_TEXTS, partnerName } from "../lib/grain-debts";

export function ShareholderBadge() {
  return <StatusBadge variant="outline" icon={UserRound} label={GRAIN_DEBT_TEXTS.shareholderBadge} />;
}

export function OwnerName({
  ownerId,
  name,
  shareholder = false,
}: {
  ownerId: string;
  name: string | null;
  shareholder?: boolean;
}) {
  const canSeePartner = useCan("partner:read");
  const text = partnerName(name);
  return (
    <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
      {canSeePartner && name !== null ? (
        <TextLink href={`/parceiros/${ownerId}`}>{text}</TextLink>
      ) : (
        <span>{text}</span>
      )}
      {shareholder ? <ShareholderBadge /> : null}
    </span>
  );
}

export function PartnerFilter({
  value,
  onChange,
}: {
  value: string | null;
  onChange: (value: string | null) => void;
}) {
  return (
    <PartnerCombobox
      variant="filter"
      label="Dono"
      allOptionLabel="Todos os donos"
      value={value}
      onChange={(next) => onChange(next)}
    />
  );
}
