"use client";

import { FieldDescription } from "@/components/ui/field";

import type { Catalog, MetricLeaf } from "../../api/types";
import { catalogMetric } from "../../lib/metrics";
import { leafOfTerm, termOfLeaf } from "../../lib/rows";
import { BUILDER } from "../../lib/texts";
import { filterErrors, type Readable } from "../../lib/validation";
import { MeasureFilters } from "../measure-filters";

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

  const term = termOfLeaf(leaf, alone);
  const errors = filterErrors(term, alone, catalog, readable);
  return (
    <MeasureFilters
      term={term}
      alone={alone}
      errorAt={(field) => (field === "due" && !isSettled ? undefined : errors.get(field))}
      catalog={catalog}
      readable={readable}
      onChange={(next) => onChange(leafOfTerm(next, catalog))}
    />
  );
}
