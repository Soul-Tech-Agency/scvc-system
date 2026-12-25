import { normalizeSearch } from "@/lib/normalize-search";
import { isCalendarDate } from "@/lib/validators";

import type { Catalog, Comparison, Formula, FunctionFormula, MetricLeaf } from "../../api/types";
import { fixedNumberError, fixedNumberToApi } from "../fixed-number";
import { depthOf, isMetric } from "../leaves";
import { MAX_JOINED, MAX_NUMBERS } from "../limits";
import { findProduct, metricParams } from "../metrics";
import { CURRENT_HARVEST } from "../rows";
import { BUILDER } from "../texts";
import { findFunction, FUNCTIONS, signatureOf, type FunctionInfo } from "./functions";
import { FORMULA_ERRORS } from "./texts";
import { isClosedName, nameIn, tokenize, type FormulaText, type Place, type Token } from "./tokens";

export const MAX_DEPTH = 24;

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
  let deepest = 0;
  let deepestOpen = tokens[0];
  let isArgument = false;
  let mayCompare = false;

  const count = (place: Place) => {
    numbers += 1;
    if (numbers > MAX_NUMBERS) fail(BUILDER.tooManyNumbers, place);
  };

  const failMissing = (): never => {
    const before = tokens[position - 1] ?? { text: "=", start: 0, end: 0 };
    return fail(FORMULA_ERRORS.missingAfter(before.text), before);
  };

  const isCommaBetween = ({ text }: Token): boolean => {
    const isFollowed = ["number", "figure", "name", "word", "open"].includes(tokens[position]?.kind);
    return isArgument && (text.split(",").length > 2 || (text.endsWith(",") && isFollowed));
  };

  const readNumber = (token: Token, sign: "" | "-"): Formula => {
    count(token);
    if (token.text.includes(".")) fail(FORMULA_ERRORS.dot, token);
    if (isCommaBetween(token)) fail(FORMULA_ERRORS.commaBetween, token);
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
    if (token.kind === "name") {
      return fail(/^card\s*:/i.test(name) ? FORMULA_ERRORS.noCards : FORMULA_ERRORS.unknown(name), token);
    }
    const info = findFunction(name);
    const open = tokens[position];
    if (open?.kind !== "open") {
      return fail(info ? FORMULA_ERRORS.missingOpen(info.name) : FORMULA_ERRORS.unknown(name), token);
    }
    if (/\s/.test(name)) return fail(FORMULA_ERRORS.unknown(name), token);
    if (!info) return fail(FORMULA_ERRORS.noFunction(name, FUNCTIONS.map((item) => item.name).join(", ")), token);
    position += 1;
    return readFunction(info, token, open);
  };

  const placeFrom = (first: number): Place => ({ start: tokens[first].start, end: tokens[position - 1].end });

  const readInside = (open: Token, asArguments: boolean, readContent: () => Formula): Formula => {
    const outside = { isArgument, mayCompare };
    isArgument = asArguments;
    mayCompare = false;
    depth += 1;
    if (depth > MAX_DEPTH) fail(FORMULA_ERRORS.tooDeep, open);
    if (depth > deepest) {
      deepest = depth;
      deepestOpen = open;
    }
    const inside = readContent();
    if (!tokens[position]) fail(FORMULA_ERRORS.unclosed, open);
    position += 1;
    depth -= 1;
    ({ isArgument, mayCompare } = outside);
    return inside;
  };

  const readGroup = (open: Token): Formula => readInside(open, false, () => readSum());

  const readCondition = (open: Token): Comparison => {
    const first = position;
    mayCompare = true;
    const left = readSum();
    mayCompare = false;
    const comparison = tokens[position];
    if (!comparison) return fail(FORMULA_ERRORS.unclosed, open);
    if (comparison.kind !== "comparison") return fail(FORMULA_ERRORS.condition, placeFrom(first));
    position += 1;
    return { cmp: comparison.cmp, args: [left, readSum()] };
  };

  const readFunction = (info: FunctionInfo, token: Token, open: Token): Formula =>
    readInside(open, true, () => {
      const args: FunctionFormula["args"] = [];
      do {
        if (args.length > 0) position += 1;
        const first = position;
        const arg = info.fn === "if" && args.length === 0 ? readCondition(open) : readSum();
        const isPlaces = info.fn === "round" && args.length === 1;
        if (isPlaces && !("const" in arg && /^[0-6]$/.test(arg.const))) fail(FORMULA_ERRORS.places, placeFrom(first));
        args.push(arg);
      } while (tokens[position]?.kind === "separator");
      if (!tokens[position]) fail(FORMULA_ERRORS.unclosed, open);
      if (info.repeats && args.length < info.args.length) fail(FORMULA_ERRORS.twoNumbers(info.name), token);
      if (!info.repeats && args.length !== info.args.length) {
        fail(FORMULA_ERRORS.writeLike(info.name, signatureOf(info)), token);
      }
      return { fn: info.fn, args };
    });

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
    if (token.kind === "close" || token.kind === "separator" || token.kind === "comparison") return failMissing();
    if (token.kind === "start") return failMissing();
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
    if (next.kind === "separator") return isArgument ? value : fail(FORMULA_ERRORS.separatorOutside, next);
    if (next.kind === "comparison") return mayCompare ? value : fail(FORMULA_ERRORS.comparisonOutside, next);
    if (next.kind === "symbol") fail(FORMULA_ERRORS.unknown(next.text), next);
    const isComma = isArgument && next.kind === "number" && next.text.startsWith(",");
    return fail(isComma ? FORMULA_ERRORS.commaBetween : FORMULA_ERRORS.missingOperation, next);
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
  if (depthOf(formula) > MAX_DEPTH) fail(FORMULA_ERRORS.tooDeep, deepestOpen);
  for (const { leaf, token } of leaves) {
    const problem = figureProblem(leaf, isMetric(formula), catalog);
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
