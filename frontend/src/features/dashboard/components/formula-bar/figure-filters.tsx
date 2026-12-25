"use client";

import { FieldDescription } from "@/components/ui/field";

import type { Catalog, MetricLeaf } from "../../api/types";
import { leafOfTerm } from "../../lib/formula-text/suggestions";
import { catalogMetric } from "../../lib/metrics";
import { formulaToRows, type MeasureTerm } from "../../lib/rows";
import { BUILDER } from "../../lib/texts";
import { fieldPath, validateRows, type Readable } from "../../lib/validation";
import { BuilderContext, type Builder } from "../builder-context";
import { MeasureFilters } from "../measure-filters";

const KEY = "figure";
const nothing = () => {};

function termOf(leaf: MetricLeaf, alone: boolean): MeasureTerm {
  const term = formulaToRows(leaf)[0].term as MeasureTerm;
  return alone || term.filters.season !== "all" ? term : { ...term, filters: { ...term.filters, season: null } };
}

export function FigureFilters({
  leaf,
  alone,
  isSettled,
  catalog,
  readable,
  onChange,
}: {
  leaf: MetricLeaf;
  alone: boolean;
  isSettled: boolean;
  catalog: Catalog;
  readable: Readable;
  onChange: (leaf: MetricLeaf) => void;
}) {
  if (catalogMetric(catalog, leaf.metric) === null) return <FieldDescription>{BUILDER.measureLocked}</FieldDescription>;

  const term = termOf(leaf, alone);
  const errors = validateRows([{ key: KEY, op: "add", term }], catalog, readable);
  const builder: Builder = {
    catalog,
    readable,
    alone,
    isFull: false,
    isTooDeep: () => false,
    errorAt: (_, field) => (field === "due" && !isSettled ? undefined : errors.get(fieldPath(KEY, field))),
    levelError: () => undefined,
    touch: nothing,
    changeTerm: (_, next) => {
      if (next.kind === "metric") onChange(leafOfTerm(next, catalog));
    },
    changeOperation: nothing,
    add: nothing,
    move: nothing,
    remove: nothing,
    onMenuClosed: nothing,
  };
  return (
    <BuilderContext value={builder}>
      <MeasureFilters rowKey={KEY} term={term} />
    </BuilderContext>
  );
}
