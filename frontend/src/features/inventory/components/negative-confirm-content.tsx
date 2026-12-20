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

export const COMPANY_NEGATIVE_TEXTS = {
  title: "O estoque da companhia vai ficar negativo",
  titleDeeper: "O estoque da companhia vai ficar mais negativo",
  warning: "O estoque da companhia vai ficar negativo.",
  warningDeeper: "O estoque da companhia vai ficar mais negativo.",
  questionMerchant:
    "Lançar assim? No fechamento da safra, você escolhe se ele vira sobra técnica ou se cobre com uma entrada.",
  questionCover: "Lançar assim? Cubra depois com uma entrada ou um ajuste de «Aumentar o saldo».",
} as const;

export function sacksAndKilos(grams: number): string {
  return `${formatQuantity(grams, "sc")} (${formatQuantity(grams, "kg")})`;
}

export function afterThisPosting(resulting: number): string {
  return `Depois deste lançamento: ${sacksAndKilos(resulting)}.`;
}

export function companyAvailableText(available: number): string {
  return available < 0
    ? `Disponível: 0 sc. Saldo atual: ${sacksAndKilos(available)}.`
    : "Disponível: 0 sc.";
}

export function companyWarningText(current: number): string {
  return current < 0 ? COMPANY_NEGATIVE_TEXTS.warningDeeper : COMPANY_NEGATIVE_TEXTS.warning;
}

export function companyStockWhere(harvestId: string | null | undefined, harvestName: string | null): string {
  if (harvestId === null || harvestId === undefined) return "sem safra";
  return harvestName ? `safra ${harvestName}` : "nesta safra";
}

export type CompanyDestination = {
  ownStock: boolean;
  name: string;
  harvestId: string | null;
  harvestName: string | null;
  resulting: number;
};

export type CompanyConfirmInput = {
  balance: ErrorBalance;
  message: string;
  productName: string | null;
  harvestName: string | null;
  merchant: boolean;
  destination: CompanyDestination | null;
};

function destinationSentence(destination: CompanyDestination): string {
  const who = destination.ownStock
    ? `Estoque da companhia, ${companyStockWhere(destination.harvestId, destination.harvestName)},`
    : destination.name;
  return `${who} fica com ${sacksAndKilos(destination.resulting)}.`;
}

export function companyConfirmContent(input: CompanyConfirmInput): NegativeBalanceContent {
  const { balance, message, productName, harvestName, merchant, destination } = input;
  const current = balance.current ?? null;
  const resulting = balance.resulting ?? null;
  if (current === null || resulting === null) {
    return {
      title: COMPANY_NEGATIVE_TEXTS.title,
      description: (
        <>
          {message ? <span className="block">{message}</span> : null}
          <span className="mt-2 block">{CONFIRM_QUESTION}</span>
        </>
      ),
    };
  }
  const withoutHarvest = balance.harvest_id === null || balance.harvest_id === undefined;
  const where = `${productName ?? "este produto"}, ${companyStockWhere(balance.harvest_id, harvestName)}`;
  const question =
    merchant && !withoutHarvest
      ? COMPANY_NEGATIVE_TEXTS.questionMerchant
      : COMPANY_NEGATIVE_TEXTS.questionCover;
  return {
    title: current < 0 ? COMPANY_NEGATIVE_TEXTS.titleDeeper : COMPANY_NEGATIVE_TEXTS.title,
    description: (
      <>
        <span className="block tabular-nums">
          {`Estoque da companhia em ${where}: hoje ${sacksAndKilos(current)}; depois deste lançamento, ${sacksAndKilos(resulting)}.`}
        </span>
        {destination ? (
          <span className="mt-2 block tabular-nums">{destinationSentence(destination)}</span>
        ) : null}
        <span className="mt-2 block">{question}</span>
      </>
    ),
  };
}
