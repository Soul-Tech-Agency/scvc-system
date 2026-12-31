import { formatMoney } from "@/lib/formatters";

export const CONTRACTS_BY_VALUE_OFFERED: boolean = false;

export const CONTRACT_BASES = ["quantity", "value"] as const;
export type ContractBasis = (typeof CONTRACT_BASES)[number];

export const LOAD_PRICES = ["board_price", "fixed"] as const;
export type LoadPrice = (typeof LOAD_PRICES)[number];

export const BY_VALUE_TEXTS = {
  basis: "O contrato é por",
  value: "Valor do contrato",
  loadPrice: "Preço de cada carga",
  boardPrice: "Lousa do dia",
  delivered: "Entregue",
  left: "Falta entregar",
  over: "Acima do contrato",
  countsWhenPriced: "Entra no valor quando tiver preço.",
};

export const BASIS_TEXTS: Readonly<Record<ContractBasis, string>> = {
  quantity: "Quantidade de sacas",
  value: "Valor em reais",
};

export const LOAD_PRICE_TEXTS: Readonly<Record<LoadPrice, { label: string; line: string }>> = {
  board_price: { label: "Lousa do dia", line: "O preço da lousa no dia da carga." },
  fixed: { label: "Preço fixo", line: "O mesmo preço em todas." },
};

export function valueLeftText({ contracts, value }: { contracts: number; value: number }): string | null {
  if (contracts <= 0) return null;
  return `Mais ${formatMoney(value)} em ${contracts} ${contracts === 1 ? "contrato" : "contratos"} por valor`;
}

type ValueFigures = {
  agreed_value: number | null;
  delivered_value: number | null;
  missing_value: number | null;
  delivered: number;
  unpriced_delivered: number | null;
};

export type ValueProgress = {
  agreed: number;
  delivered: number;
  missing: number;
  over: number;
  pricedGrams: number;
  unpricedGrams: number;
};

export function valueProgress(contract: ValueFigures): ValueProgress | null {
  if (contract.agreed_value == null) return null;
  const delivered = contract.delivered_value ?? 0;
  const unpricedGrams = contract.unpriced_delivered ?? 0;
  return {
    agreed: contract.agreed_value,
    delivered,
    missing: contract.missing_value ?? Math.max(0, contract.agreed_value - delivered),
    over: Math.max(0, delivered - contract.agreed_value),
    pricedGrams: contract.delivered - unpricedGrams,
    unpricedGrams,
  };
}

export function deliveredValueText(progress: Pick<ValueProgress, "agreed" | "delivered">): string {
  return `${formatMoney(progress.delivered)} de ${formatMoney(progress.agreed)}`;
}

export function overValueText(over: number): string {
  return `${BY_VALUE_TEXTS.over}: ${formatMoney(over)}`;
}

export function loadPriceText(contract: { pricing: string; price_per_sack: number | null; premium: number | null }): string {
  if (contract.pricing === "fixed") return `${formatMoney(contract.price_per_sack)} / sc`;
  return contract.premium ? `${BY_VALUE_TEXTS.boardPrice} + ${formatMoney(contract.premium)} / sc` : BY_VALUE_TEXTS.boardPrice;
}

export function deliveredAgainstText(progress: Pick<ValueProgress, "missing" | "over">): string {
  return progress.over > 0 ? overValueText(progress.over) : `${BY_VALUE_TEXTS.left} ${formatMoney(progress.missing)}`;
}

export function loadText(progress: Pick<ValueProgress, "agreed" | "delivered">, load: number): string {
  const left = progress.agreed - progress.delivered - load;
  return left >= 0
    ? `Esta carga: ${formatMoney(load)}. Depois dela, falta ${formatMoney(left)}.`
    : `Esta carga passa ${formatMoney(-left)} do contrato. Ela entra inteira.`;
}

export function contractTermsText(record: {
  contract_id: string | null;
  contract_pricing: string | null;
  contract_quantity: number | null;
  contract_price_per_sack: number | null;
}): string | null {
  if (record.contract_id === null || record.contract_pricing === null || record.contract_quantity !== null) return null;
  return record.contract_pricing === "fixed"
    ? `por valor, ${formatMoney(record.contract_price_per_sack)} / sc`
    : "por valor, lousa do dia";
}

export function byValueSummary(
  contract: ValueFigures & { pricing: string; price_per_sack: number | null; premium: number | null },
): string | null {
  const progress = valueProgress(contract);
  if (!progress) return null;
  if (progress.over > 0) return "Por valor · acima do contrato";
  return `Por valor · falta ${formatMoney(progress.missing)} · ${loadPriceText(contract)}`;
}
