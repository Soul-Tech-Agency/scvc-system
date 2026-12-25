import type { Formula, MetricLeaf } from "../../api/types";
import { fixedNumberFromApi } from "../fixed-number";
import type { Operation } from "../rows";
import type { FormulaPiece } from "./tokens";

const SYMBOLS: Record<Operation, string> = { add: "+", sub: "-", mul: "*", div: "/" };
const SINGLE = 3;

function negated(formula: Formula): Formula | null {
  if (!("op" in formula) || formula.op !== "mul" || formula.args.length !== 2) return null;
  const [first, second] = formula.args;
  return "const" in first && first.const === "-1" ? second : null;
}

function strength(formula: Formula): number {
  if (!("op" in formula) || negated(formula)) return SINGLE;
  return formula.op === "mul" || formula.op === "div" ? 2 : 1;
}

export function printFormula(formula: Formula): FormulaPiece[] {
  const pieces: FormulaPiece[] = [];
  const write = (piece: FormulaPiece) => {
    const last = pieces.at(-1);
    if (typeof piece === "string" && typeof last === "string") pieces[pieces.length - 1] = last + piece;
    else pieces.push(piece);
  };
  const printPart = (part: Formula, weakest: number) => {
    const needsGroup = strength(part) < weakest;
    if (needsGroup) write("(");
    print(part);
    if (needsGroup) write(")");
  };
  const print = (part: Formula) => {
    if ("metric" in part) return write(part);
    if ("const" in part) return write(fixedNumberFromApi(part.const.replace("+", "")));
    const opposite = negated(part);
    if (opposite) {
      write("-");
      return printPart(opposite, SINGLE);
    }
    const own = strength(part);
    part.args.forEach((arg, index) => {
      if (index > 0) write(SYMBOLS[part.op]);
      printPart(arg, index === 0 ? own : own + 1);
    });
  };
  write("=");
  print(formula);
  return pieces;
}

export function formulaPlainText(
  pieces: readonly FormulaPiece[],
  nameOf: (leaf: MetricLeaf) => string | null,
): string {
  return pieces.map((piece) => (typeof piece === "string" ? piece : `[${nameOf(piece) ?? piece.metric}]`)).join("");
}
