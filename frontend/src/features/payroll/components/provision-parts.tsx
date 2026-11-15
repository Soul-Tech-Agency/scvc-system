"use client";

import { TriangleAlert } from "lucide-react";

import { Money } from "@/components/shared/formatted-values";
import { StatusBadge } from "@/components/shared/status-badge";

import type { AmountsData } from "../api/provisions-types";

export const PROVISION_PART_TEXTS = {
  negative: "Saldo negativo",
  negativeSpoken: "saldo negativo",
};

export function vacationOf(amounts: AmountsData): number {
  return amounts.vacation + amounts.vacation_charges;
}

export function thirteenthOf(amounts: AmountsData): number {
  return amounts.thirteenth + amounts.thirteenth_charges;
}

export function SignedMoney({ value }: { value: number }) {
  return (
    <span className="tabular-nums">
      {value > 0 ? "+" : null}
      <Money value={value} />
    </span>
  );
}

export function BalanceMoney({ value }: { value: number }) {
  return (
    <span className="tabular-nums">
      <Money value={value} />
      {value < 0 ? <span className="sr-only"> {PROVISION_PART_TEXTS.negativeSpoken}</span> : null}
    </span>
  );
}

export function NegativeBadge() {
  return <StatusBadge variant="warning" icon={TriangleAlert} label={PROVISION_PART_TEXTS.negative} />;
}
