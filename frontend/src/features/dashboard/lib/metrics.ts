import { CREDIT_CARDS_OFFERED } from "@/lib/credit-cards";

import type { Catalog, CatalogHarvest, CatalogMetric, CatalogProduct, MetricParam } from "../api/types";

export type MetricGroup = "money" | "stock" | "contracts" | "trades" | "position" | "board" | "field";

type MetricInfo = {
  name: string;
  group: MetricGroup;
  params: readonly MetricParam[];
  grainOnly?: boolean;
  optionalProduct?: boolean;
};

export const METRIC_GROUPS: readonly { id: MetricGroup; label: string }[] = [
  { id: "money", label: "Dinheiro" },
  { id: "stock", label: "Estoque" },
  { id: "contracts", label: "Contratos" },
  { id: "trades", label: "Compras e vendas" },
  { id: "position", label: "Posição da safra" },
  { id: "board", label: "Recebimento e lousa" },
  { id: "field", label: "Lavoura" },
];

const BY_HARVEST = ["product_id", "harvest", "season"] as const;

const METRICS: Readonly<Record<string, MetricInfo>> = {
  "finance.account_balance": { name: "Saldo das contas", group: "money", params: ["account_id"] },
  "finance.receivable_open": { name: "A receber em aberto", group: "money", params: ["due_until"] },
  "finance.payable_open": { name: "A pagar em aberto", group: "money", params: ["due_until"] },
  "finance.receivable_overdue": { name: "Vencidos a receber", group: "money", params: [] },
  "finance.payable_overdue": { name: "Vencidos a pagar", group: "money", params: [] },
  "finance.cards_owed": { name: "Total devido nos cartões", group: "money", params: [] },
  "finance.interest_paid": { name: "Juros e multas pagos no mês", group: "money", params: [] },
  "finance.interest_received": { name: "Juros e multas recebidos no mês", group: "money", params: [] },
  "finance.discount_obtained": { name: "Descontos obtidos no mês", group: "money", params: [] },
  "finance.discount_given": { name: "Descontos dados no mês", group: "money", params: [] },
  "inventory.stock": {
    name: "Estoque",
    group: "stock",
    params: ["product_id", "harvest", "season", "owner", "unit"],
  },
  "inventory.negative_count": { name: "Saldos negativos (quantidade)", group: "stock", params: [] },
  "finance.contracts_to_deliver": {
    name: "Contratos: a entregar",
    group: "contracts",
    params: BY_HARVEST,
    grainOnly: true,
  },
  "finance.contracts_to_receive": {
    name: "Contratos: a receber",
    group: "contracts",
    params: BY_HARVEST,
    grainOnly: true,
  },
  "finance.unsigned_contracts": { name: "Contratos sem via assinada", group: "contracts", params: [] },
  "finance.position_bought": { name: "Comprado", group: "position", params: BY_HARVEST, grainOnly: true },
  "finance.position_sold": { name: "Vendido", group: "position", params: BY_HARVEST, grainOnly: true },
  "finance.position_uncovered": { name: "Descoberto", group: "position", params: BY_HARVEST, grainOnly: true },
  "finance.average_purchase_price": {
    name: "Preço médio de compra",
    group: "position",
    params: BY_HARVEST,
    grainOnly: true,
  },
  "finance.average_sale_price": {
    name: "Preço médio de venda",
    group: "position",
    params: BY_HARVEST,
    grainOnly: true,
  },
  "finance.receiving_capacity": {
    name: "Capacidade de recebimento",
    group: "board",
    params: ["product_id"],
    optionalProduct: true,
  },
  "finance.board_price": {
    name: "Preço da lousa em vigor",
    group: "board",
    params: ["product_id"],
    grainOnly: true,
  },
};

const UNIT_WORDS: Record<CatalogMetric["unit"], string> = {
  brl: "R$",
  quantity: "sc",
  count: "quantidade",
  brl_per_sc: "R$/sc",
  brl_or_quantity: "R$ ou sc",
};

function infoOf(id: string): MetricInfo | null {
  return Object.hasOwn(METRICS, id) ? METRICS[id] : null;
}

export function catalogMetric(catalog: Catalog | undefined, id: string): CatalogMetric | null {
  return catalog?.metrics.find((metric) => metric.id === id) ?? null;
}

export function metricName(id: string, catalog?: Catalog): string {
  return catalogMetric(catalog, id)?.name ?? infoOf(id)?.name ?? id;
}

export function metricParams(id: string, catalog?: Catalog): readonly MetricParam[] {
  return catalogMetric(catalog, id)?.params ?? infoOf(id)?.params ?? [];
}

export function takesOnlyGrain(id: string): boolean {
  return infoOf(id)?.grainOnly ?? false;
}

export function requiresProduct(id: string, catalog?: Catalog): boolean {
  return metricParams(id, catalog).includes("product_id") && !infoOf(id)?.optionalProduct;
}

export function metricUnitText(metric: CatalogMetric): string {
  return UNIT_WORDS[metric.unit];
}

export function groupedMetrics(
  metrics: readonly CatalogMetric[],
): { id: string; label: string | null; metrics: CatalogMetric[] }[] {
  const offered = metrics.filter(({ id }) => CREDIT_CARDS_OFFERED || id !== "finance.cards_owed");
  const known = METRIC_GROUPS.map((group) => ({
    id: group.id as string,
    label: group.label as string | null,
    metrics: offered.filter((metric) => infoOf(metric.id)?.group === group.id),
  }));
  const others = offered.filter((metric) => infoOf(metric.id) === null);
  return [...known, { id: "others", label: null, metrics: others }].filter((group) => group.metrics.length > 0);
}

export function harvestsOf(catalog: Catalog, crop: string | null): CatalogHarvest[] {
  return catalog.harvests
    .filter((harvest) => harvest.crop === crop)
    .sort((one, other) => other.starts_on.localeCompare(one.starts_on));
}

export function findProduct(catalog: Catalog | undefined, id: string | null | undefined): CatalogProduct | null {
  return id ? (catalog?.products.find((product) => product.id === id) ?? null) : null;
}
