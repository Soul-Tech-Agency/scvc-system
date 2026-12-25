import type { Catalog, MetricLeaf, MetricParams, PlainFormula, Season } from "../api/types";
import { fixedNumberFromApi } from "./fixed-number";
import { findProduct, metricParams, takesOnlyGrain } from "./metrics";

export type Operation = "add" | "sub" | "mul" | "div";
export type SeasonChoice = Season | "all" | null;

export const CURRENT_HARVEST = "current";

export type Filters = {
  accountId: string | null;
  dueUntil: string;
  productId: string | null;
  harvest: string;
  season: SeasonChoice;
  owner: "company" | "third_parties";
  unit: "sc" | "kg" | "t";
};

export type MeasureTerm = {
  kind: "metric";
  metric: string | null;
  filters: Filters;
  storedWithoutHarvest?: boolean;
};
export type FixedTerm = { kind: "const"; text: string };
export type GroupTerm = { kind: "group"; rows: Row[] };
export type Term = MeasureTerm | FixedTerm | GroupTerm;
export type Row = { op: Operation; term: Term };

function newFilters(season: SeasonChoice): Filters {
  return {
    accountId: null,
    dueUntil: "",
    productId: null,
    harvest: CURRENT_HARVEST,
    season,
    owner: "company",
    unit: "sc",
  };
}

export function newMeasure(): MeasureTerm {
  return { kind: "metric", metric: null, filters: newFilters("all") };
}

export function isGrainTerm(term: MeasureTerm, catalog: Catalog): boolean {
  return findProduct(catalog, term.filters.productId)?.grain ?? !term.storedWithoutHarvest;
}

export function readsHarvest(term: MeasureTerm, catalog: Catalog): boolean {
  if (!term.metric || !metricParams(term.metric, catalog).includes("harvest")) return false;
  return term.filters.productId !== null && isGrainTerm(term, catalog);
}

export function changeMetric(term: MeasureTerm, metric: string, catalog: Catalog): MeasureTerm {
  const takes = metricParams(metric, catalog);
  const { productId, harvest, season } = term.filters;
  const product = findProduct(catalog, productId);
  const keepsProduct = takes.includes("product_id") && !(takesOnlyGrain(metric) && product !== null && !product.grain);
  const keepsHarvest = keepsProduct && takes.includes("harvest");
  return {
    kind: "metric",
    metric,
    filters: {
      ...newFilters(season),
      productId: keepsProduct ? productId : null,
      harvest: keepsHarvest ? harvest : CURRENT_HARVEST,
    },
  };
}

export function changeProduct(term: MeasureTerm, productId: string | null, catalog: Catalog): MeasureTerm {
  const crop = findProduct(catalog, productId)?.crop ?? null;
  const harvest = catalog.harvests.find((option) => option.id === term.filters.harvest);
  const keeps = harvest !== undefined && harvest.crop === crop;
  return {
    kind: "metric",
    metric: term.metric,
    filters: { ...term.filters, productId, harvest: keeps ? term.filters.harvest : CURRENT_HARVEST },
  };
}

export function leafOfTerm(term: MeasureTerm, catalog: Catalog): MetricLeaf {
  const metric = term.metric ?? "";
  const { filters } = term;
  const takes = metricParams(metric, catalog);
  const params: MetricParams = {};
  if (takes.includes("account_id") && filters.accountId) params.account_id = filters.accountId;
  if (takes.includes("due_until") && filters.dueUntil) params.due_until = filters.dueUntil;
  if (takes.includes("product_id") && filters.productId) params.product_id = filters.productId;
  if (takes.includes("owner")) params.owner = filters.owner;
  if (readsHarvest(term, catalog)) {
    params.harvest = filters.harvest;
    if (filters.harvest === CURRENT_HARVEST && filters.season !== null && filters.season !== "all") {
      params.season = filters.season;
    }
  }
  if (takes.includes("unit") && isGrainTerm(term, catalog)) params.unit = filters.unit;
  return Object.keys(params).length > 0 ? { metric, params } : { metric };
}

export type AdditiveTerm = { negative: boolean; factors: Row[] };

export function additiveTerms(rows: readonly Row[]): AdditiveTerm[] {
  const terms: AdditiveTerm[] = [];
  rows.forEach((row, index) => {
    const current = terms.at(-1);
    if (index > 0 && current && (row.op === "mul" || row.op === "div")) current.factors.push(row);
    else terms.push({ negative: index > 0 && row.op === "sub", factors: [row] });
  });
  return terms;
}

export function termOfLeaf({ metric, params = {} }: MetricLeaf, alone: boolean): MeasureTerm {
  const harvest = params.harvest ?? CURRENT_HARVEST;
  return {
    kind: "metric",
    metric,
    filters: {
      accountId: params.account_id ?? null,
      dueUntil: params.due_until ?? "",
      productId: params.product_id ?? null,
      harvest,
      season: params.season ?? (alone ? "all" : null),
      owner: params.owner ?? "company",
      unit: params.unit ?? "sc",
    },
    storedWithoutHarvest: params.product_id !== undefined && params.harvest === undefined,
  };
}

function partsOf(formula: PlainFormula, op: "add" | "mul"): PlainFormula[] {
  return "op" in formula && formula.op === op ? formula.args : [formula];
}

export function formulaToRows(formula: PlainFormula): Row[] {
  const alone = !("op" in formula);
  const termOf = (part: PlainFormula): Term => {
    if ("op" in part) return { kind: "group", rows: rowsOf(part) };
    if ("const" in part) return { kind: "const", text: fixedNumberFromApi(part.const) };
    return termOfLeaf(part, alone);
  };
  const factorsOf = (part: PlainFormula, op: Operation): Row[] => {
    const [top, bottom] = "op" in part && part.op === "div" ? part.args : [part];
    return [
      ...partsOf(top, "mul").map((factor, index) => ({ term: termOf(factor), op: index === 0 ? op : "mul" as const })),
      ...(bottom ? partsOf(bottom, "mul").map((factor) => ({ term: termOf(factor), op: "div" as const })) : []),
    ];
  };
  const rowsOf = (level: PlainFormula): Row[] => {
    const [positives, negatives] = "op" in level && level.op === "sub" ? level.args : [level];
    return [
      ...partsOf(positives, "add").flatMap((part) => factorsOf(part, "add")),
      ...(negatives ? partsOf(negatives, "add").flatMap((part) => factorsOf(part, "sub")) : []),
    ];
  };
  return rowsOf(formula);
}
