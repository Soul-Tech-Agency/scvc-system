"use client";

import { TriangleAlert } from "lucide-react";
import { useId, useImperativeHandle, useRef, useState, type Ref } from "react";

import { FieldErrorMessage } from "@/components/shared/form-field";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { FieldLegend, FieldSet } from "@/components/ui/field";

import type { Catalog } from "../api/types";
import { MAX_GROUP_LEVELS, MAX_NUMBERS } from "../lib/limits";
import { readRows } from "../lib/readout";
import {
  addTerm,
  countTerms,
  levelOf,
  moveRow,
  removeRow,
  rowsAreAlone,
  updateRow,
  type Row,
} from "../lib/rows";
import { BUILDER, CARD, ROW } from "../lib/texts";
import { focusElement, useNextFocus, type FindTarget } from "../lib/use-next-focus";
import {
  FOOTER,
  fieldPath,
  isGone,
  levelPath,
  validateRows,
  type Readable,
  type RowErrors,
} from "../lib/validation";
import { BuilderContext, combineButtonId, termControlId, type Builder } from "./builder-context";
import { TermList } from "./term-list";

function rowsAt(rows: readonly Row[], groupKey: string | null): readonly Row[] {
  if (groupKey === null) return rows;
  for (const { key, term } of rows) {
    if (term.kind !== "group") continue;
    if (key === groupKey) return term.rows;
    const inside = rowsAt(term.rows, groupKey);
    if (inside.length > 0) return inside;
  }
  return [];
}

function seasonPaths(errors: RowErrors): string[] {
  return [...errors.keys()].filter((path) => path.endsWith(":season"));
}

export function FormulaBuilder({
  ref,
  rows,
  errors,
  submitted,
  apiError,
  mixedUnits,
  catalog,
  readable,
  onChange,
}: {
  ref?: Ref<HTMLFieldSetElement>;
  rows: Row[];
  errors: RowErrors;
  submitted: boolean;
  apiError: string | null;
  mixedUnits: string | null;
  catalog: Catalog;
  readable: Readable;
  onChange: (rows: Row[]) => void;
}) {
  const [touched, setTouched] = useState<ReadonlySet<string>>(new Set());
  const [status, setStatus] = useState("");
  const fields = useRef<HTMLFieldSetElement>(null);
  useImperativeHandle(ref, () => fields.current as HTMLFieldSetElement, []);
  const footerId = useId();
  const afterMenu = useRef<FindTarget | null>(null);
  const focusNext = useNextFocus();
  const total = countTerms(rows);
  const isFull = total >= MAX_NUMBERS;
  const footerError = errors.get(FOOTER) ?? apiError;

  const touchPaths = (paths: readonly string[]) => setTouched((current) => new Set([...current, ...paths]));

  const builder: Builder = {
    catalog,
    readable,
    alone: rowsAreAlone(rows),
    isFull,
    isTooDeep: (groupKey) => levelOf(rows, groupKey) >= MAX_GROUP_LEVELS,
    errorAt(rowKey, field) {
      const path = fieldPath(rowKey, field);
      const message = errors.get(path);
      return message && (submitted || touched.has(path) || isGone(message)) ? message : undefined;
    },
    levelError: (groupKey) => errors.get(levelPath(groupKey)),
    touch: (rowKey, field) => touchPaths([fieldPath(rowKey, field)]),
    changeTerm: (rowKey, term) => onChange(updateRow(rows, rowKey, (row) => ({ ...row, term }))),
    changeOperation: (rowKey, op) => onChange(updateRow(rows, rowKey, (row) => ({ ...row, op }))),
    add(groupKey, kind) {
      const next = addTerm(rows, groupKey, kind);
      onChange(next.rows);
      touchPaths(seasonPaths(validateRows(next.rows, catalog, readable)));
      afterMenu.current = () => document.getElementById(termControlId(next.focus));
    },
    move(groupKey, from, to) {
      const level = rowsAt(rows, groupKey);
      const goesUp = to < from;
      const reachedTheEnd = goesUp ? to === 0 : to === level.length - 1;
      const pressed = goesUp === reachedTheEnd ? "down" : "up";
      onChange(moveRow(rows, groupKey, from, to));
      setStatus(ROW.moved(from + 1, to + 1, level.length));
      focusNext(() => fields.current?.querySelector<HTMLElement>(`[data-move="${level[from].key}:${pressed}"]`));
    },
    remove(groupKey, index) {
      const level = rowsAt(rows, groupKey);
      const next = removeRow(rows, groupKey, level[index].key);
      const isNewStart = groupKey === null && level.length === 1;
      const following = isNewStart ? next[0] : level[index + 1];
      const target = following ? termControlId(following.key) : combineButtonId(groupKey);
      onChange(next);
      focusNext(() => document.getElementById(target));
    },
    onMenuClosed(event) {
      const find = afterMenu.current;
      if (!find) return;
      afterMenu.current = null;
      event.preventDefault();
      focusElement(find());
    },
  };

  return (
    <BuilderContext value={builder}>
      <FieldSet
        ref={fields}
        tabIndex={-1}
        aria-describedby={footerError ? footerId : undefined}
        className="min-w-0 gap-4 rounded-sm outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-4 focus-visible:ring-offset-background"
      >
        <FieldLegend>{BUILDER.legend}</FieldLegend>
        <TermList rows={rows} groupKey={null} groupPosition={null} />
        {total > 1 || rows.length > 1 ? (
          <div className="flex flex-col gap-1 text-sm">
            <p className="font-medium">{BUILDER.readout}</p>
            <p className="wrap-anywhere">{readRows(rows, catalog)}</p>
            <p className="text-muted-foreground tabular-nums">
              {total === MAX_NUMBERS ? BUILDER.counterFull : BUILDER.counter(total)}
            </p>
          </div>
        ) : null}
        {footerError ? <FieldErrorMessage id={footerId} message={footerError} /> : null}
        {mixedUnits ? (
          <Alert variant="warning" role="status">
            <TriangleAlert aria-hidden="true" />
            <AlertDescription>{CARD.mixedUnits(mixedUnits)}</AlertDescription>
          </Alert>
        ) : null}
        <p role="status" className="sr-only">
          {status}
        </p>
      </FieldSet>
    </BuilderContext>
  );
}
