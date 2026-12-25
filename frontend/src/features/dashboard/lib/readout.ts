import type { Catalog, Formula, LayoutCard } from "../api/types";
import { formulaPlainText, printFormula } from "./formula-text/print";
import { FIGURE_WORDS } from "./formula-text/texts";
import { fixedNumberError, fixedNumberText, fixedNumberToApi } from "./fixed-number";
import { isPlainFormula } from "./leaves";
import { metricName } from "./metrics";
import { cardLabel } from "./references";
import { additiveTerms, formulaToRows, type Row, type Term } from "./rows";
import { OPERATIONS } from "./texts";

const SYMBOLS = Object.fromEntries(OPERATIONS.map(({ value, symbol }) => [value, symbol]));
const NOT_CHOSEN = "…";

export function operationSymbol(op: Row["op"]): string {
  return SYMBOLS[op];
}

function fixedName(text: string): string {
  if (fixedNumberError(text) === null) return fixedNumberText(fixedNumberToApi(text));
  return text.trim() || NOT_CHOSEN;
}

export function readRows(rows: readonly Row[], catalog?: Catalog): string {
  const nameOf = (term: Term): string => {
    if (term.kind === "const") return fixedName(term.text);
    if (term.kind === "metric") return term.metric ? metricName(term.metric, catalog) : NOT_CHOSEN;
    const inside = readRows(term.rows, catalog);
    return term.rows.length > 1 ? `(${inside})` : inside || NOT_CHOSEN;
  };
  const terms = additiveTerms(rows);
  return terms
    .map(({ negative, factors }, index) => {
      const chain = factors
        .map((row, position) => (position === 0 ? nameOf(row.term) : `${operationSymbol(row.op)} ${nameOf(row.term)}`))
        .join(" ");
      const text = factors.length > 1 && terms.length > 1 ? `(${chain})` : chain;
      if (index === 0) return text;
      return `${negative ? operationSymbol("sub") : operationSymbol("add")} ${text}`;
    })
    .join(" ");
}

export function readFormula(formula: Formula, catalog?: Catalog, cards: readonly LayoutCard[] = []): string {
  if (isPlainFormula(formula)) return readRows(formulaToRows(formula), catalog);
  return formulaPlainText(printFormula(formula), (leaf) =>
    "card" in leaf ? FIGURE_WORDS.card(cardLabel(leaf.card, cards) ?? FIGURE_WORDS.gone) : metricName(leaf.metric, catalog),
  );
}
