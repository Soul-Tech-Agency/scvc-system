import { createContext, useContext } from "react";

import type { Catalog } from "../api/types";
import type { NewTerm, Row, Term } from "../lib/rows";
import type { Readable, RowField } from "../lib/validation";

export type Builder = {
  catalog: Catalog;
  readable: Readable;
  alone: boolean;
  isFull: boolean;
  isTooDeep: (groupKey: string | null) => boolean;
  errorAt: (rowKey: string, field: RowField) => string | undefined;
  levelError: (groupKey: string | null) => string | undefined;
  touch: (rowKey: string, field: RowField) => void;
  changeTerm: (rowKey: string, term: Term) => void;
  changeOperation: (rowKey: string, op: Row["op"]) => void;
  add: (groupKey: string | null, kind: NewTerm) => void;
  move: (groupKey: string | null, from: number, to: number) => void;
  remove: (groupKey: string | null, index: number) => void;
  onMenuClosed: (event: Event) => void;
};

export const BuilderContext = createContext<Builder | null>(null);

export function useBuilder(): Builder {
  const builder = useContext(BuilderContext);
  if (!builder) throw new Error("useBuilder needs a FormulaBuilder above it");
  return builder;
}

export function termControlId(rowKey: string): string {
  return `termo-${rowKey}`;
}

export function combineButtonId(groupKey: string | null): string {
  return `combinar-${groupKey ?? "card"}`;
}
