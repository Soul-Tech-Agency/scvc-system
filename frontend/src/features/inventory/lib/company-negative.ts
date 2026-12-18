import { formatQuantity } from "@/lib/units";

import { COMPANY_STOCK_LABEL } from "./labels";

export const COMPANY_NEGATIVE_TEXTS = {
  warning: "O estoque da companhia vai ficar negativo.",
  warningMore: "O estoque da companhia vai ficar mais negativo.",
  title: "O estoque da companhia vai ficar negativo",
  titleMore: "O estoque da companhia vai ficar mais negativo",
  closesAsSurplus:
    "O saldo negativo vira sobra técnica quando a safra for fechada; ou cubra antes com uma entrada.",
  coverLater: "Cubra depois com uma entrada ou um ajuste de «Aumentar o saldo».",
  availableNone: "Disponível: nenhum.",
} as const;

export function grainQuantity(grams: number): string {
  return `${formatQuantity(grams, "sc")} (${formatQuantity(grams, "kg")})`;
}

export function grainKgAndSacks(grams: number): string {
  return `${formatQuantity(grams, "kg")} (${formatQuantity(grams, "sc")})`;
}

export function companyNegativeTitle(current: number | null | undefined): string {
  return current != null && current < 0 ? COMPANY_NEGATIVE_TEXTS.titleMore : COMPANY_NEGATIVE_TEXTS.title;
}

export function grainHarvestWhere(harvestId: string | null | undefined, harvestName: string | null): string {
  if (harvestId === null || harvestId === undefined) return "sem safra";
  return harvestName ? `safra ${harvestName}` : "nesta safra";
}

export function companyDestinationSubject(harvestId: string | null, harvestName: string | null): string {
  const where = harvestId === null ? "sem safra" : `safra ${harvestName ?? "de destino"}`;
  return `${COMPANY_STOCK_LABEL}, ${where},`;
}
