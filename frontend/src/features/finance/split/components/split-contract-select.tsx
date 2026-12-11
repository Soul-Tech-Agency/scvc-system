"use client";

import { Select as SelectPrimitive } from "radix-ui";
import { CheckIcon } from "lucide-react";
import type { Ref } from "react";

import { Select, SelectContent, SelectTrigger, SelectValue } from "@/components/ui/select";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { cn } from "@/lib/utils";

import { TO_BE_FIXED_LABEL, contractTitle } from "../../lib/contracts";
import type { SplitCandidate } from "../api/types";
import { SPLIT_TEXTS, deliveryFromText, remainingText } from "../lib/texts";
import { ContractFlagBadges } from "./split-badges";

export const SPOT_VALUE = "spot";

export const SPLIT_SELECT_TEXTS = {
  placeholder: "Escolha o contrato",
  spot: "Pela lousa do dia",
  spotNoPermission: "Você não tem permissão para ver a lousa.",
  closed: "Encerrado",
};

export type ExtraContract = { contract_id: string; name: string; closed: boolean };

export function candidatePriceText(candidate: Pick<SplitCandidate, "pricing" | "price_per_sack">): string {
  return candidate.pricing === "fixed" && candidate.price_per_sack !== null
    ? `${formatMoney(candidate.price_per_sack)} / sc`
    : TO_BE_FIXED_LABEL;
}

export function candidateName(kind: "sale" | "purchase", candidate: Pick<SplitCandidate, "number" | "partner_name">): string {
  return contractTitle({ kind, number: candidate.number, partner_name: candidate.partner_name });
}

function Item({
  value,
  disabled,
  name,
  children,
}: {
  value: string;
  disabled?: boolean;
  name: string;
  children?: React.ReactNode;
}) {
  return (
    <SelectPrimitive.Item
      value={value}
      disabled={disabled}
      className="relative flex w-full cursor-default flex-col items-start gap-1 rounded-sm py-2 pr-8 pl-2 text-sm outline-hidden select-none focus:bg-accent focus:text-accent-foreground data-disabled:pointer-events-none data-disabled:opacity-60 max-md:min-h-11"
    >
      <span className="pointer-events-none absolute top-2.5 right-2 flex size-4 items-center justify-center">
        <SelectPrimitive.ItemIndicator>
          <CheckIcon className="size-4" />
        </SelectPrimitive.ItemIndicator>
      </span>
      <SelectPrimitive.ItemText>{name}</SelectPrimitive.ItemText>
      {children}
    </SelectPrimitive.Item>
  );
}

export function SplitContractSelect({
  id,
  kind,
  value,
  onChange,
  candidates,
  takenBy,
  extra,
  spot,
  disabled,
  invalid,
  describedBy,
  label,
  ref,
}: {
  id?: string;
  kind: "sale" | "purchase";
  value: string | null;
  onChange: (value: string) => void;
  candidates: readonly SplitCandidate[];
  takenBy?: ReadonlyMap<string, number>;
  extra?: ExtraContract | null;
  spot?: { allowed: boolean } | null;
  disabled?: boolean;
  invalid?: boolean;
  describedBy?: string;
  label: string;
  ref?: Ref<HTMLButtonElement>;
}) {
  return (
    <Select value={value ?? ""} onValueChange={onChange} disabled={disabled}>
      <SelectTrigger
        id={id}
        ref={ref}
        aria-label={label}
        aria-invalid={invalid || undefined}
        aria-describedby={describedBy}
        className={cn("w-full min-w-0 max-w-full")}
      >
        <SelectValue placeholder={SPLIT_SELECT_TEXTS.placeholder} />
      </SelectTrigger>
      <SelectContent className="max-w-[min(32rem,calc(100vw-2rem))]">
        {candidates.map((candidate) => {
          const line = takenBy?.get(candidate.contract_id);
          const taken = line !== undefined && candidate.contract_id !== value;
          return (
            <Item
              key={candidate.contract_id}
              value={candidate.contract_id}
              disabled={taken}
              name={candidateName(kind, candidate)}
            >
              <span className="text-xs text-muted-foreground">
                {[
                  candidatePriceText(candidate),
                  candidate.delivery_from ? deliveryFromText(formatCalendarDate(candidate.delivery_from)) : null,
                  remainingText(candidate.remaining),
                ]
                  .filter(Boolean)
                  .join(" · ")}
              </span>
              {candidate.complete || candidate.over_delivered ? (
                <span className="flex flex-wrap gap-1">
                  <ContractFlagBadges complete={candidate.complete} overDelivered={candidate.over_delivered} />
                </span>
              ) : null}
              {candidate.complete ? <span className="text-xs">{SPLIT_TEXTS.completeOption}</span> : null}
              {taken ? <span className="text-xs">{`Já está na linha ${line}.`}</span> : null}
            </Item>
          );
        })}
        {extra ? (
          <Item value={extra.contract_id} name={extra.name}>
            {extra.closed ? <span className="text-xs">{SPLIT_SELECT_TEXTS.closed}</span> : null}
          </Item>
        ) : null}
        {spot ? (
          <Item value={SPOT_VALUE} disabled={!spot.allowed} name={SPLIT_SELECT_TEXTS.spot}>
            {spot.allowed ? null : <span className="text-xs">{SPLIT_SELECT_TEXTS.spotNoPermission}</span>}
          </Item>
        ) : null}
      </SelectContent>
    </Select>
  );
}
