import type { NegativeBalanceContent } from "@/components/shared/negative-balance-confirm";
import { formatQuantity, type QuantityUnit } from "@/lib/units";

import type { ErrorBalance } from "../lib/error-balance";

export const CONFIRM_QUESTION = "Lançar assim?";

export function partnerSubject(name: string | null): string {
  return name ? `de ${name}` : "do parceiro";
}

export function negativeWarningText(name: string | null): string {
  return `O saldo ${partnerSubject(name)} vai ficar negativo.`;
}

export type NegativeConfirmInput = {
  balance: ErrorBalance;
  partnerName: string | null;
  productName: string | null;
  grain: boolean;
  harvestName: string | null;
  quantity: number;
  unit: QuantityUnit;
  destination: { name: string; harvest: string | null; resulting: number | null } | null;
};

function balanceWhere({ productName, grain, balance, harvestName }: NegativeConfirmInput): string {
  const product = productName ?? "este produto";
  if (!grain) return product;
  if (balance.harvest_id === null || balance.harvest_id === undefined) return `${product}, sem safra`;
  return harvestName ? `${product}, safra ${harvestName}` : `${product}, nesta safra`;
}

export function negativeConfirmContent(input: NegativeConfirmInput): NegativeBalanceContent | null {
  const { balance, partnerName, quantity, unit, destination } = input;
  const current = balance.current ?? null;
  const resulting = balance.resulting ?? null;
  if (current === null || resulting === null) return null;
  const subject = partnerSubject(partnerName);
  const title =
    current < 0
      ? `O saldo ${subject} vai ficar mais negativo`
      : `O saldo ${subject} vai ficar negativo`;
  const destinationWhere = destination
    ? [destination.name, destination.harvest].filter(Boolean).join(", ")
    : null;
  const destinationText = destination
    ? destination.resulting !== null
      ? `Destino: ${destinationWhere}, que fica com ${formatQuantity(destination.resulting, unit)}.`
      : `Destino: ${destinationWhere}.`
    : null;
  return {
    title,
    description: (
      <>
        <span className="block tabular-nums">
          {`Saldo ${subject} em ${balanceWhere(input)}: hoje ${formatQuantity(current, unit)}; depois deste lançamento, ${formatQuantity(resulting, unit)}.`}
        </span>
        <span className="mt-2 block tabular-nums">
          {`Quantidade deste lançamento: ${formatQuantity(quantity, unit)}.`}
        </span>
        {destinationText ? <span className="mt-2 block tabular-nums">{destinationText}</span> : null}
        <span className="mt-2 block">{CONFIRM_QUESTION}</span>
      </>
    ),
  };
}
