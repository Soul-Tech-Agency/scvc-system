import { normalizeSearch } from "@/lib/normalize-search";
import { isCalendarDate } from "@/lib/validators";

import type { Catalog, Formula, MetricLeaf } from "../../api/types";
import { fixedNumberError, fixedNumberToApi } from "../fixed-number";
import { MAX_JOINED, MAX_NUMBERS } from "../limits";
import { findProduct, metricParams } from "../metrics";
import { CURRENT_HARVEST } from "../rows";
import { BUILDER } from "../texts";
import { FORMULA_ERRORS } from "./texts";
import { isClosedName, nameIn, tokenize, type FormulaText, type Place, type Token } from "./tokens";

export const MAX_DEPTH = 12;

export type NamedFigure = { name: string; leaf: MetricLeaf };
export type FormulaError = Place & { message: string };
export type ParsedFormula = { ok: true; formula: Formula } | { ok: false; error: FormulaError };
export type ParseOptions = { figures?: readonly NamedFigure[]; catalog?: Catalog };

class FormulaTextError extends Error {
  constructor(
    message: string,
    readonly place: Place,
  ) {
    super(message);
  }
}

function fail(message: string, { start, end }: Place): never {
  throw new FormulaTextError(message, { start, end });
}

export function findFigure(name: string, figures: readonly NamedFigure[]): MetricLeaf | null {
  const wanted = normalizeSearch(name);
  const found = figures.filter((figure) => normalizeSearch(figure.name) === wanted);
  return found.length === 1 ? found[0].leaf : null;
}

function isSeasonMissing({ metric, params = {} }: MetricLeaf, catalog: Catalog | undefined): boolean {
  if (!params.product_id || params.season || !metricParams(metric, catalog).includes("harvest")) return false;
  const grain = findProduct(catalog, params.product_id)?.grain ?? params.harvest !== undefined;
  return grain && (params.harvest ?? CURRENT_HARVEST) === CURRENT_HARVEST;
}

function figureProblem(leaf: MetricLeaf, alone: boolean, catalog: Catalog | undefined): string | null {
  const { product_id: productId, due_until: dueUntil } = leaf.params ?? {};
  if (dueUntil && !isCalendarDate(dueUntil)) return BUILDER.dueInvalid;
  if (alone || !isSeasonMissing(leaf, catalog)) return null;
  return BUILDER.seasonRequired(findProduct(catalog, productId)?.name ?? null);
}

function hundredth(text: string): string {
  const [whole, fraction = ""] = text.split(",");
  const digits = whole.padStart(3, "0");
  return `${digits.slice(0, -2)},${digits.slice(-2)}${fraction}`;
}

function readTokens(tokens: readonly Token[], { figures = [], catalog }: ParseOptions): Formula {
  const leaves: { leaf: MetricLeaf; token: Token }[] = [];
  let position = tokens[0]?.kind === "start" ? 1 : 0;
  let numbers = 0;
  let depth = 0;

  const count = (place: Place) => {
    numbers += 1;
    if (numbers > MAX_NUMBERS) fail(BUILDER.tooManyNumbers, place);
  };

  const failMissing = (): never => {
    const before = tokens[position - 1] ?? { text: "=", start: 0, end: 0 };
    return fail(FORMULA_ERRORS.missingAfter(before.text), before);
  };

  const readNumber = (token: Token, sign: "" | "-"): Formula => {
    count(token);
    if (token.text.includes(".")) fail(FORMULA_ERRORS.dot, token);
    const problem = fixedNumberError(token.text);
    if (problem) fail(problem, token);
    const next = tokens[position];
    if (next?.text === "%") {
      fail(FORMULA_ERRORS.percent(token.text, hundredth(token.text)), { start: token.start, end: next.end });
    }
    return { const: `${sign}${fixedNumberToApi(token.text)}` };
  };

  const readFigure = (token: Token, leaf: MetricLeaf): Formula => {
    count(token);
    leaves.push({ leaf, token });
    return leaf;
  };

  const readName = (token: Token): Formula => {
    const name = nameIn(token);
    const leaf = token.kind === "word" || isClosedName(token) ? findFigure(name, figures) : null;
    if (leaf) return readFigure(token, leaf);
    const isFunction = token.kind === "word" && !/\s/.test(name) && tokens[position]?.kind === "open";
    const isCard = token.kind === "name" && /^card\s*:/i.test(name);
    return fail(isFunction || isCard ? FORMULA_ERRORS.notYet : FORMULA_ERRORS.unknown(name), token);
  };

  const readGroup = (open: Token): Formula => {
    depth += 1;
    if (depth > MAX_DEPTH) fail(FORMULA_ERRORS.tooDeep, open);
    const inside = readSum();
    if (!tokens[position]) fail(FORMULA_ERRORS.unclosed, open);
    position += 1;
    depth -= 1;
    return inside;
  };

  const readNegative = (minus: Token): Formula => {
    const next = tokens[position];
    if (next?.kind === "number") {
      position += 1;
      return readNumber(next, "-");
    }
    count(minus);
    return { op: "mul", args: [{ const: "-1" }, readValue()] };
  };

  const readValue = (): Formula => {
    const token = tokens[position];
    if (!token) return failMissing();
    if (token.kind === "close" && (tokens[position - 1]?.kind ?? "start") === "start") {
      return fail(FORMULA_ERRORS.unopened, token);
    }
    if (token.kind === "symbol") return fail(FORMULA_ERRORS.unknown(token.text), token);
    if (token.kind === "name" && nameIn(token) === "") return failMissing();
    if (token.kind === "close" || token.kind === "later" || token.kind === "start") return failMissing();
    if (token.kind === "operator" && token.op !== "sub") return failMissing();
    position += 1;
    if (token.kind === "operator") return readNegative(token);
    if (token.kind === "open") return readGroup(token);
    if (token.kind === "number") return readNumber(token, "");
    if (token.kind === "figure") return readFigure(token, token.leaf);
    return readName(token);
  };

  const readOperand = (): Formula => {
    const value = readValue();
    const next = tokens[position];
    if (!next || next.kind === "operator" || next.kind === "close") return value;
    if (next.kind === "later") fail(FORMULA_ERRORS.notHere(next.text), next);
    if (next.kind === "symbol") fail(FORMULA_ERRORS.unknown(next.text), next);
    return fail(FORMULA_ERRORS.missingOperation, next);
  };

  const readChain = (joins: "add" | "mul", splits: "sub" | "div", readPart: () => Formula): Formula => {
    let left = readPart();
    let run: Formula[] | null = null;
    for (let token = tokens[position]; token?.kind === "operator"; token = tokens[position]) {
      if (token.op !== joins && token.op !== splits) break;
      position += 1;
      const right = readPart();
      if (token.op === splits) {
        run = null;
        left = { op: splits, args: [left, right] };
      } else if (run && run.length < MAX_JOINED) {
        run.push(right);
      } else {
        run = [left, right];
        left = { op: joins, args: run };
      }
    }
    return left;
  };

  const readProduct = () => readChain("mul", "div", readOperand);
  const readSum = (): Formula => readChain("add", "sub", readProduct);

  const formula = readSum();
  if (tokens[position]) fail(FORMULA_ERRORS.unopened, tokens[position]);
  for (const { leaf, token } of leaves) {
    const problem = figureProblem(leaf, !("op" in formula), catalog);
    if (problem) fail(problem, token);
  }
  return formula;
}

export function parseFormula(text: FormulaText, options: ParseOptions = {}): ParsedFormula {
  try {
    return { ok: true, formula: readTokens(tokenize(text), options) };
  } catch (error) {
    if (!(error instanceof FormulaTextError)) throw error;
    return { ok: false, error: { message: error.message, ...error.place } };
  }
}
