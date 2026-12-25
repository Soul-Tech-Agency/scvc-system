"use client";

import { useState } from "react";

import { FieldDescription } from "@/components/ui/field";

import type { Catalog, MetricLeaf } from "../../api/types";
import { leafOfTerm } from "../../lib/formula-text/suggestions";
import { catalogMetric } from "../../lib/metrics";
import { formulaToRows, type MeasureTerm } from "../../lib/rows";
import { BUILDER } from "../../lib/texts";
import { fieldPath, validateRows, type Readable, type RowErrors } from "../../lib/validation";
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
  catalog,
  readable,
  onChange,
}: {
  leaf: MetricLeaf;
  alone: boolean;
  catalog: Catalog;
  readable: Readable;
  onChange: (leaf: MetricLeaf) => void;
}) {
  const [draft, setDraft] = useState<{ leaf: string; term: MeasureTerm } | null>(null);
  if (catalogMetric(catalog, leaf.metric) === null) return <FieldDescription>{BUILDER.measureLocked}</FieldDescription>;

  const term = draft?.leaf === JSON.stringify(leaf) ? draft.term : termOf(leaf, alone);
  const errorsOf = (next: MeasureTerm): RowErrors =>
    validateRows([{ key: KEY, op: "add", term: next }], catalog, readable);
  const errors = errorsOf(term);
  const builder: Builder = {
    catalog,
    readable,
    alone,
    isFull: false,
    isTooDeep: () => false,
    errorAt: (_, field) => errors.get(fieldPath(KEY, field)),
    levelError: () => undefined,
    touch: nothing,
    changeTerm: (_, next) => {
      if (next.kind !== "metric") return;
      const changed = errorsOf(next).size === 0 ? leafOfTerm(next, catalog) : leaf;
      setDraft({ leaf: JSON.stringify(changed), term: next });
      if (changed !== leaf) onChange(changed);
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
