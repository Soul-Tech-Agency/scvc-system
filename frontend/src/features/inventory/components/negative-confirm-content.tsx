import type { NegativeBalanceContent } from "@/components/shared/negative-balance-confirm";
import { isApiError } from "@/lib/api/api-error";
import { formatQuantity, type QuantityUnit } from "@/lib/units";

import type { ErrorBalance } from "../lib/error-balance";
import { COMPANY_STOCK_LABEL } from "../lib/labels";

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

export const COMPANY_NEGATIVE_TEXTS = {
  warning: "O estoque da companhia vai ficar negativo.",
  warningMore: "O estoque da companhia vai ficar mais negativo.",
  title: "O estoque da companhia vai ficar negativo",
  titleMore: "O estoque da companhia vai ficar mais negativo",
  questionHarvest:
    "Lançar assim? O saldo negativo vira sobra técnica quando a safra for fechada; ou cubra antes com uma entrada.",
  questionWithoutHarvest: "Lançar assim? Cubra depois com uma entrada ou um ajuste de «Aumentar o saldo».",
  availableNone: "Disponível: nenhum.",
} as const;

export function grainKgAndSacks(grams: number): string {
  return `${formatQuantity(grams, "kg")} (${formatQuantity(grams, "sc")})`;
}

export function grainSacksAndKg(grams: number): string {
  return `${formatQuantity(grams, "sc")} (${formatQuantity(grams, "kg")})`;
}

export function companyWarningText(current: number): string {
  return current < 0 ? COMPANY_NEGATIVE_TEXTS.warningMore : COMPANY_NEGATIVE_TEXTS.warning;
}

export function companyAfterText(resulting: number): string {
  return `Depois deste lançamento: ${grainKgAndSacks(resulting)}.`;
}

export function companyNegativeAvailableText(current: number): string {
  return `${COMPANY_NEGATIVE_TEXTS.availableNone} Saldo atual: ${grainKgAndSacks(current)}.`;
}

export type CompanyConfirmInput = {
  refusal: unknown;
  balance: ErrorBalance | null;
  productName: string | null;
  grain: boolean;
  harvestName: string | null;
  unit: QuantityUnit;
  destination: { name: string; resulting: number | null } | null;
};

export function companyConfirmContent(input: CompanyConfirmInput): NegativeBalanceContent {
  const { refusal, balance, productName, grain, harvestName, unit, destination } = input;
  const current = balance?.current ?? null;
  const resulting = balance?.resulting ?? null;
  const title =
    current !== null && current < 0 ? COMPANY_NEGATIVE_TEXTS.titleMore : COMPANY_NEGATIVE_TEXTS.title;
  if (balance === null || current === null || resulting === null) {
    const message = isApiError(refusal) ? refusal.message : "";
    return {
      title,
      description: (
        <>
          {message ? <span className="block">{message}</span> : null}
          <span className="mt-2 block">{CONFIRM_QUESTION}</span>
        </>
      ),
    };
  }
  const amount = (value: number) => (grain ? grainSacksAndKg(value) : formatQuantity(value, unit));
  const withoutHarvest = balance.harvest_id === null || balance.harvest_id === undefined;
  const product = productName ?? "este produto";
  const where = !grain
    ? product
    : withoutHarvest
      ? `${product}, sem safra`
      : harvestName
        ? `${product}, safra ${harvestName}`
        : `${product}, nesta safra`;
  return {
    title,
    description: (
      <>
        <span className="block tabular-nums">
          {`${COMPANY_STOCK_LABEL} em ${where}: hoje ${amount(current)}; depois deste lançamento, ${amount(resulting)}.`}
        </span>
        {destination && destination.resulting !== null ? (
          <span className="mt-2 block tabular-nums">
            {`${destination.name} fica com ${amount(destination.resulting)}.`}
          </span>
        ) : null}
        <span className="mt-2 block">
          {grain && !withoutHarvest
            ? COMPANY_NEGATIVE_TEXTS.questionHarvest
            : COMPANY_NEGATIVE_TEXTS.questionWithoutHarvest}
        </span>
      </>
    ),
  };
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
