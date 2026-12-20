import { COMPANY_STOCK_LABEL } from "@/components/shared/partner-combobox";
import { WITHOUT_HARVEST_LABEL } from "@/components/shared/harvest-select";
import type { components } from "@/lib/api/schema";
import { formatCount } from "@/lib/formatters";
import { isGrain } from "@/lib/product-categories";
import type { MovementKind } from "@/lib/records/movements";
import { type ProductUnit } from "@/lib/units";

export type MovementOrigin = components["schemas"]["MovementOriginData"];
export type TransferPurpose = components["schemas"]["TransferPurpose"];

export const REMOVED_PARTNER_LABEL = "Parceiro removido";
export const OTHER_COMPANY_LABEL = "Outra companhia";
export const NOT_FOR_GRAIN_TEXT = "não se aplica a grãos";

export { COMPANY_STOCK_LABEL, WITHOUT_HARVEST_LABEL };

export const MOVEMENT_KIND_LABELS: Readonly<Record<MovementKind, string>> = {
  entry: "Entrada",
  exit: "Saída",
  transfer: "Transferência",
  adjustment: "Ajuste",
  loss: "Perda",
  reversal: "Estorno",
};

export const MOVEMENT_KINDS: readonly MovementKind[] = [
  "entry",
  "exit",
  "transfer",
  "adjustment",
  "loss",
  "reversal",
];

export const ORIGIN_LABELS: Readonly<Record<MovementOrigin, string>> = {
  manual: "Manual",
  ticket: "Ticket",
  purchase: "Compra",
  input_purchase: "Compra de insumo",
  harvest_closing: "Fechamento de safra",
  field_application: "Aplicação na lavoura",
  reversal: "Estorno",
  grain_debt: "Dívida de grão",
  ticket_residue: "Resíduo da limpeza",
};

export const MOVEMENT_ORIGINS: readonly MovementOrigin[] = [
  "manual",
  "ticket",
  "purchase",
  "input_purchase",
  "harvest_closing",
  "field_application",
  "reversal",
];

export const TRANSFER_PURPOSE_LABELS: Readonly<Record<TransferPurpose, string>> = {
  purchase: "Compra",
  sale: "Venda",
  correction: "Correção",
  debt_waived: "Dívida de grão não cobrada",
};

export const UNIT_NAMES: Readonly<Record<ProductUnit, string>> = {
  kilogram: "quilograma",
  liter: "litro",
  unit: "unidade",
};

type OwnerFields = { owner_id: string | null; owner_name: string | null };
type HarvestFields = {
  category: string | null;
  harvest_id: string | null;
  harvest_name: string | null;
};

export function ownerText({ owner_id, owner_name }: OwnerFields): string {
  if (owner_id === null) return COMPANY_STOCK_LABEL;
  return owner_name ?? REMOVED_PARTNER_LABEL;
}

export function harvestText({ category, harvest_id, harvest_name }: HarvestFields): string | null {
  if (!isGrain(category)) return null;
  if (harvest_id === null) return WITHOUT_HARVEST_LABEL;
  return harvest_name ?? WITHOUT_HARVEST_LABEL;
}

function plural(count: number, one: string, many: string): string {
  return count === 1 ? `1 ${one}` : `${formatCount(count)} ${many}`;
}

export function optionCountText(one: string, many: string): (count: number) => string {
  return (count) => plural(count, one, many);
}

export function balanceCountText(count: number): string {
  return plural(count, "saldo", "saldos");
}

export const NEGATIVE_FILTER_VALUE = "sim";

export const NEGATIVE_BALANCE_TEXTS = {
  badge: "Saldo negativo",
  onlyNegative: "Só saldos negativos",
  chipValue: "só negativos",
  helper: "Mostrando só os saldos abaixo de zero.",
  hiddenQuantity: "negativo:",
  zeroDisabled: "Não vale com saldos negativos.",
  notice:
    "Algum saldo está abaixo de zero. Para cobrir o de um parceiro, registre a entrada do produto para ele, a venda da empresa para ele ou uma transferência de outro parceiro. Para cobrir o do estoque da companhia, registre uma entrada ou um ajuste de «Aumentar o saldo».",
  noticeMerchant:
    "Algum saldo está abaixo de zero. Para cobrir o de um parceiro, registre a entrada do produto para ele, a venda da empresa para ele ou uma transferência de outro parceiro. Para cobrir o do estoque da companhia, registre uma entrada ou um ajuste de «Aumentar o saldo»; no fechamento da safra, você escolhe se ele vira sobra técnica ou se cobre com uma entrada.",
  noticeAction: "Ver saldos negativos",
  emptyTitle: "Nenhum saldo negativo",
  emptyText: "Nenhum saldo está negativo agora.",
} as const;

export function negativeBalanceCountText(count: number): string {
  return `${plural(count, "saldo negativo", "saldos negativos")}.`;
}

export function movementCountText(count: number): string {
  return plural(count, "movimento", "movimentos");
}

export function productCountText(count: number): string {
  return plural(count, "produto", "produtos");
}

export function harvestCountText(count: number): string {
  return plural(count, "safra", "safras");
}

export const HARVEST_SEASON_TEXTS: Readonly<Record<string, { label: string; word: string }>> = {
  first: { label: "1ª safra (verão)", word: "verão" },
  second: { label: "2ª safra (safrinha)", word: "safrinha" },
  third: { label: "3ª safra (inverno)", word: "inverno" },
};

export function harvestSeasonText(season: string | null | undefined): string | null {
  return season ? (HARVEST_SEASON_TEXTS[season]?.label ?? null) : null;
}
