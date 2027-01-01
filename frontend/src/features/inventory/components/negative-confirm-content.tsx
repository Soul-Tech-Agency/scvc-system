import type { NegativeBalanceContent } from "@/components/shared/negative-balance-confirm";
import { harvestText } from "@/lib/records/harvests";
import { formatQuantity, type QuantityUnit } from "@/lib/units";

import type { ErrorBalance } from "../lib/error-balance";
import { grainQuantity } from "../lib/manual-reversal";

export const CONFIRM_QUESTION = "Lançar assim?";

export function partnerSubject(name: string | null): string {
  return name ? `de ${name}` : "do parceiro";
}

const COMPANY_SUBJECT = "do estoque da companhia";
const COMPANY_WITHOUT_NUMBERS =
  "O estoque da companhia não tem essa quantidade nesse saldo. Se lançar assim, ele fica negativo.";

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
  return harvestName ? `${product}, ${harvestText(harvestName)}` : `${product}, nesta safra`;
}

export function exitBalanceText({
  balance,
  partnerName,
  productName,
  grain,
  harvestName,
  unit,
}: Omit<NegativeConfirmInput, "quantity" | "destination">): string | null {
  const resulting = balance.resulting ?? null;
  if (resulting === null) return null;
  const product = productName ? `em ${productName}` : "neste produto";
  const harvest =
    (balance.harvest_id ?? null) === null
      ? "sem safra"
      : harvestName
        ? `na ${harvestText(harvestName)}`
        : "nesta safra";
  const where = grain ? `${product} ${harvest}` : product;
  return `O saldo ${partnerSubject(partnerName)} ${where} vai ficar em ${grain ? grainQuantity(resulting) : formatQuantity(resulting, unit)}.`;
}

export function negativeConfirmContent(input: NegativeConfirmInput): NegativeBalanceContent | null {
  const { balance, partnerName, quantity, unit, destination } = input;
  const current = balance.current ?? null;
  const resulting = balance.resulting ?? null;
  const ofCompany = (balance.owner_id ?? null) === null;
  if (current === null || resulting === null) {
    if (!ofCompany) return null;
    return {
      title: `O saldo ${COMPANY_SUBJECT} vai ficar negativo`,
      description: (
        <>
          <span className="block">{COMPANY_WITHOUT_NUMBERS}</span>
          <span className="mt-2 block">{CONFIRM_QUESTION}</span>
        </>
      ),
    };
  }
  const subject = ofCompany ? COMPANY_SUBJECT : partnerSubject(partnerName);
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
