import type { Card, CardValue, Catalog, Dashboard, LayoutCard, MetricLeaf } from "../api/types";

export const IDS = {
  account: "01960000-0000-7000-8000-000000000101",
  soy: "01960000-0000-7000-8000-000000000201",
  corn: "01960000-0000-7000-8000-000000000202",
  diesel: "01960000-0000-7000-8000-000000000203",
  soyHarvest: "01960000-0000-7000-8000-000000000301",
  cornHarvest: "01960000-0000-7000-8000-000000000302",
  cornSecond: "01960000-0000-7000-8000-000000000303",
  soyPast: "01960000-0000-7000-8000-000000000304",
  gone: "01960000-0000-7000-8000-0000000009ff",
};

export function cardId(position: number): string {
  return `01960000-0000-4000-8000-0000000004${String(position).padStart(2, "0")}`;
}

export const BALANCE: MetricLeaf = { metric: "finance.account_balance" };
export const RECEIVABLE: MetricLeaf = { metric: "finance.receivable_open" };
export const PAYABLE: MetricLeaf = { metric: "finance.payable_open" };

export function aCard(position: number, change: Partial<Card> = {}): Card {
  return {
    id: cardId(position),
    kind: "number",
    title: `Card ${position}`,
    width: 1,
    format: "auto",
    formula: BALANCE,
    ...change,
  };
}

export function anUnsupportedCard(position: number): LayoutCard {
  return { id: cardId(position), kind: "unsupported", title: "Vendas por mês", width: 2 };
}

export function aValue(change: Partial<CardValue> = {}): CardValue {
  return {
    id: cardId(1),
    state: "ok",
    value: "182340.55",
    unit: "brl",
    warnings: [],
    harvests: [],
    lines: null,
    reason: null,
    ...change,
  };
}

export function aDashboard(cards: Card[], version = 3): Dashboard {
  return { version, cards };
}

export const UNKNOWN_VALUES: readonly [string, object][] = [
  ["an unknown state", { state: "partial" }],
  ["an unknown reason", { state: "unavailable", value: null, unit: null, reason: { code: "no_payroll" } }],
  ["an unknown unit", { unit: "bushel" }],
  ["an unknown warning", { warnings: [{ code: "estimated", units: ["brl"] }] }],
  ["a warning with an unknown unit", { warnings: [{ code: "mixed_units", units: ["brl", "bushel"] }] }],
  ["a warning without units", { warnings: [{ code: "mixed_units" }] }],
  ["no warnings", { warnings: undefined }],
  ["no harvests", { harvests: undefined }],
  ["a line without its harvest", { value: null, unit: null, lines: [{ value: "1.00", unit: "sc" }] }],
  ["a value that is not a text", { value: 1200 }],
  ["a value that is not a number", { value: "1e3" }],
  ["another shape", { value: undefined, points: [{ month: "2026-12", value: "1.00" }] }],
  ["nothing in an ok answer", { value: null, unit: null }],
];

export function aCatalog(change: Partial<Catalog> = {}): Catalog {
  return {
    charts: [],
    categories: [],
    metrics: [
      { id: "finance.account_balance", name: "Saldo das contas", unit: "brl", params: ["account_id"], reads: ["now"] },
      { id: "finance.receivable_open", name: "A receber em aberto", unit: "brl", params: ["due_until"], reads: ["now"] },
      { id: "finance.payable_open", name: "A pagar em aberto", unit: "brl", params: ["due_until"], reads: ["now"] },
      { id: "finance.receivable_overdue", name: "Vencidos a receber", unit: "brl", params: [], reads: ["now"] },
      {
        id: "inventory.stock",
        name: "Estoque",
        unit: "quantity",
        params: ["product_id", "harvest", "season", "owner", "unit"],
        reads: ["now"],
      },
      {
        id: "finance.contracts_to_deliver",
        name: "Contratos: a entregar",
        unit: "quantity",
        params: ["product_id", "harvest", "season"],
        reads: ["now"],
      },
      {
        id: "finance.receiving_capacity",
        name: "Capacidade de recebimento",
        unit: "brl_or_quantity",
        params: ["product_id"],
        reads: ["now"],
      },
    ],
    accounts: [{ id: IDS.account, name: "Banco Exemplo" }],
    products: [
      { id: IDS.soy, name: "Soja", grain: true, crop: "soybean", unit_label: "sc" },
      { id: IDS.corn, name: "Milho", grain: true, crop: "corn", unit_label: "sc" },
      { id: IDS.diesel, name: "Diesel", grain: false, crop: null, unit_label: "L" },
    ],
    harvests: [
      {
        id: IDS.soyHarvest,
        name: "Soja 2026/27",
        crop: "soybean",
        season: "first",
        starts_on: "2026-09-01",
        ends_on: "2027-08-31",
        current: true,
      },
      {
        id: IDS.soyPast,
        name: "Soja 2025/26",
        crop: "soybean",
        season: "first",
        starts_on: "2025-09-01",
        ends_on: "2026-08-31",
        current: false,
      },
      {
        id: IDS.cornHarvest,
        name: "Milho 2026/27",
        crop: "corn",
        season: null,
        starts_on: "2026-09-01",
        ends_on: "2027-08-31",
        current: true,
      },
      {
        id: IDS.cornSecond,
        name: "Milho safrinha 2027",
        crop: "corn",
        season: "second",
        starts_on: "2026-12-01",
        ends_on: "2027-11-30",
        current: true,
      },
    ],
    ...change,
  };
}
