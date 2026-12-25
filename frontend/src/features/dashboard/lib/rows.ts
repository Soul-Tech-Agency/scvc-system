import type { Catalog, MetricLeaf, MetricParams, PlainFormula, Season } from "../api/types";
import { fixedNumberFromApi, fixedNumberToApi } from "./fixed-number";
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
export type Row = { key: string; op: Operation; term: Term };

export type NewTerm = Term["kind"];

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

function newRow(term: Term, op: Operation = "add"): Row {
  return { key: crypto.randomUUID(), op, term };
}

function emptyMeasure(season: SeasonChoice): MeasureTerm {
  return { kind: "metric", metric: null, filters: newFilters(season) };
}

export function firstRows(): Row[] {
  return [newRow(emptyMeasure("all"))];
}

export function countTerms(rows: readonly Row[]): number {
  return rows.reduce((total, row) => total + (row.term.kind === "group" ? countTerms(row.term.rows) : 1), 0);
}

export function groupLevels(rows: readonly Row[]): number {
  return rows.reduce(
    (deepest, row) => (row.term.kind === "group" ? Math.max(deepest, 1 + groupLevels(row.term.rows)) : deepest),
    0,
  );
}

export function levelOf(rows: readonly Row[], groupKey: string | null): number {
  if (groupKey === null) return 0;
  for (const { key, term } of rows) {
    if (term.kind !== "group") continue;
    if (key === groupKey) return 1;
    const inside = levelOf(term.rows, groupKey);
    if (inside > 0) return inside + 1;
  }
  return 0;
}

function mapMeasures(rows: readonly Row[], change: (term: MeasureTerm) => MeasureTerm): Row[] {
  return rows.map((row) => {
    if (row.term.kind === "metric") return { ...row, term: change(row.term) };
    if (row.term.kind === "group") return { ...row, term: { ...row.term, rows: mapMeasures(row.term.rows, change) } };
    return row;
  });
}

function requireOneSeason(rows: readonly Row[]): Row[] {
  return mapMeasures(rows, (term) =>
    term.filters.season === "all" ? { ...term, filters: { ...term.filters, season: null } } : term,
  );
}

function startWithAdd([first, ...others]: Row[]): Row[] {
  return first ? [{ ...first, op: "add" }, ...others] : [];
}

function changeLevel(rows: readonly Row[], groupKey: string | null, change: (level: Row[]) => Row[]): Row[] {
  if (groupKey === null) return startWithAdd(change([...rows]));
  return rows.map((row) => {
    if (row.term.kind !== "group") return row;
    const inside = row.key === groupKey ? startWithAdd(change([...row.term.rows])) : changeLevel(row.term.rows, groupKey, change);
    return { ...row, term: { ...row.term, rows: inside } };
  });
}

export function addTerm(
  rows: readonly Row[],
  groupKey: string | null,
  kind: NewTerm,
): { rows: Row[]; added: string; focus: string } {
  const measure = newRow(emptyMeasure(null));
  const added =
    kind === "metric"
      ? measure
      : newRow(kind === "const" ? { kind: "const", text: "" } : { kind: "group", rows: [measure] });
  const next = changeLevel(rows, groupKey, (level) => [...level, added]);
  return {
    rows: countTerms(next) > 1 ? requireOneSeason(next) : next,
    added: added.key,
    focus: kind === "group" ? measure.key : added.key,
  };
}

export function updateRow(rows: readonly Row[], key: string, change: (row: Row) => Row): Row[] {
  return rows.map((row) => {
    if (row.key === key) return change(row);
    if (row.term.kind !== "group") return row;
    return { ...row, term: { ...row.term, rows: updateRow(row.term.rows, key, change) } };
  });
}

export function moveRow(rows: readonly Row[], groupKey: string | null, from: number, to: number): Row[] {
  return changeLevel(rows, groupKey, (level) => {
    const [moved] = level.splice(from, 1);
    level.splice(to, 0, moved);
    return level;
  });
}

export function removeRow(rows: readonly Row[], groupKey: string | null, key: string): Row[] {
  const next = changeLevel(rows, groupKey, (level) => level.filter((row) => row.key !== key));
  return next.length > 0 ? next : firstRows();
}

export function rowsAreAlone(rows: readonly Row[]): boolean {
  return countTerms(rows) <= 1;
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

function leafOf(term: MeasureTerm, catalog: Catalog): MetricLeaf {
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

function joined(op: "add" | "mul", parts: PlainFormula[]): PlainFormula {
  return parts.length === 1 ? parts[0] : { op, args: parts };
}

function chainOf(factors: readonly { op: Operation; formula: PlainFormula }[]): PlainFormula {
  const denominators = factors.filter((factor, index) => index > 0 && factor.op === "div");
  const numerators = factors.filter((factor) => !denominators.includes(factor));
  const top = joined("mul", numerators.map((factor) => factor.formula));
  if (denominators.length === 0) return top;
  return { op: "div", args: [top, joined("mul", denominators.map((factor) => factor.formula))] };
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

export function rowsToFormula(rows: readonly Row[], catalog: Catalog): PlainFormula {
  const formulaOf = (term: Term): PlainFormula => {
    if (term.kind === "group") return rowsToFormula(term.rows, catalog);
    if (term.kind === "const") return { const: fixedNumberToApi(term.text) };
    return leafOf(term, catalog);
  };
  const terms = additiveTerms(rows).map(({ negative, factors }) => ({
    negative,
    formula: chainOf(factors.map((row) => ({ op: row.op, formula: formulaOf(row.term) }))),
  }));
  const positives = joined("add", terms.filter((term) => !term.negative).map((term) => term.formula));
  const negatives = terms.filter((term) => term.negative).map((term) => term.formula);
  return negatives.length === 0 ? positives : { op: "sub", args: [positives, joined("add", negatives)] };
}

function measureOf({ metric, params = {} }: MetricLeaf, alone: boolean): MeasureTerm {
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
    return measureOf(part, alone);
  };
  const factorsOf = (part: PlainFormula, op: Operation): Row[] => {
    const [top, bottom] = "op" in part && part.op === "div" ? part.args : [part];
    return [
      ...partsOf(top, "mul").map((factor, index) => newRow(termOf(factor), index === 0 ? op : "mul")),
      ...(bottom ? partsOf(bottom, "mul").map((factor) => newRow(termOf(factor), "div")) : []),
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
