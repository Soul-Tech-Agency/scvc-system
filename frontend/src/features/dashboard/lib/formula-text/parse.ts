import { isCalendarDate } from "@/lib/validators";

import type { CardLeaf, Catalog, Comparison, FigureLeaf, Formula, FunctionFormula, MetricLeaf } from "../../api/types";
import { fixedNumberError, fixedNumberToApi } from "../fixed-number";
import { answersByHarvest, depthOf, isMetric } from "../leaves";
import { MAX_DEPTH, MAX_JOINED, MAX_NUMBERS } from "../limits";
import { findProduct } from "../metrics";
import { blocksSaving, brokenByEdit, cardLabel, measuresOf, type Board, type Problem } from "../references";
import { BUILDER } from "../texts";
import { findFunction, FUNCTIONS, signatureOf, type FunctionInfo } from "./functions";
import { FORMULA_ERRORS } from "./texts";
import { isClosedName, nameIn, plainName, tokenize, type FormulaText, type Place, type Token } from "./tokens";

export type NamedFigure = { name: string; leaf: FigureLeaf; ambiguous?: boolean };
export type FormulaError = Place & { message: string };
export type ParsedFormula = { ok: true; formula: Formula } | { ok: false; error: FormulaError };
export type ParseOptions = { figures?: readonly NamedFigure[]; catalog?: Catalog; board?: Board };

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

function figuresNamed(name: string, figures: readonly NamedFigure[]): NamedFigure[] {
  const wanted = plainName(name);
  return figures.filter((figure) => plainName(figure.name) === wanted);
}

export function findFigure(name: string, figures: readonly NamedFigure[]): FigureLeaf | null {
  const found = figuresNamed(name, figures);
  return found.length === 1 && !found[0].ambiguous ? found[0].leaf : null;
}

function problemText({ kind, cardId }: Problem, board: Board): string {
  const title = cardLabel(cardId, board.cards) ?? "";
  if (kind === "circle") return FORMULA_ERRORS.circle(title);
  if (kind === "several") return FORMULA_ERRORS.several(title);
  return kind === "too_deep" ? FORMULA_ERRORS.tooDeep : BUILDER.tooManyNumbers;
}

function editProblem(formula: Formula, board: Board, catalog: Catalog | undefined): string | null {
  const broken = brokenByEdit(board, formula, catalog);
  if (!broken) return null;
  const title = cardLabel(broken.card.id, board.cards) ?? "";
  if (broken.problem.kind === "too_many") return FORMULA_ERRORS.tooManyThere(title);
  return broken.problem.kind === "several" ? FORMULA_ERRORS.severalHere(title) : problemText(broken.problem, board);
}

function figureProblem(leaf: MetricLeaf, alone: boolean, catalog: Catalog | undefined): string | null {
  const { product_id: productId, due_until: dueUntil } = leaf.params ?? {};
  if (dueUntil && !isCalendarDate(dueUntil)) return BUILDER.dueInvalid;
  if (alone || !answersByHarvest(leaf, catalog)) return null;
  return BUILDER.seasonRequired(findProduct(catalog, productId)?.name ?? null);
}

function hundredth(text: string): string {
  const [whole, fraction = ""] = text.split(",");
  const digits = whole.padStart(3, "0");
  return `${digits.slice(0, -2)},${digits.slice(-2)}${fraction}`;
}

function readTokens(tokens: readonly Token[], { figures = [], catalog, board }: ParseOptions): Formula {
  const leaves: { leaf: MetricLeaf; token: Token }[] = [];
  const references = board ? measuresOf(board.cards, catalog, board.cardId) : null;
  let position = tokens[0]?.kind === "start" ? 1 : 0;
  let numbers = 0;
  let depth = 0;
  let deepest = 0;
  let deepestOpen = tokens[0];
  let isArgument = false;
  let mayCompare = false;

  const count = (place: Place, added = 1) => {
    numbers += added;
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

  const readCard = (token: Token, leaf: CardLeaf): Formula => {
    const used = references?.measureUsed(leaf.card);
    if (board && used && blocksSaving(used.problem)) fail(problemText(used.problem, board), token);
    count(token, used?.numbers);
    const reached = depth + (used?.depth ?? 1);
    if (reached > deepest) {
      deepest = reached;
      deepestOpen = token;
    }
    return leaf;
  };

  const readFigure = (token: Token, leaf: FigureLeaf): Formula => {
    if ("card" in leaf) return readCard(token, leaf);
    count(token);
    leaves.push({ leaf, token });
    return leaf;
  };

  const readName = (token: Token): Formula => {
    const name = nameIn(token);
    const leaf = token.kind === "word" || isClosedName(token) ? findFigure(name, figures) : null;
    if (leaf) return readFigure(token, leaf);
    if (token.kind === "name") {
      const found = figuresNamed(name, figures).filter((figure) => "card" in figure.leaf);
      const isRepeated = found.length > 1 || found.some(({ ambiguous }) => ambiguous);
      return fail(isRepeated ? FORMULA_ERRORS.repeatedCard : FORMULA_ERRORS.unknown(name), token);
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
  if (depthOf(formula, (id) => references?.measureUsed(id).depth ?? 1) > MAX_DEPTH) fail(FORMULA_ERRORS.tooDeep, deepestOpen);
  for (const { leaf, token } of leaves) {
    const problem = figureProblem(leaf, isMetric(formula), catalog);
    if (problem) fail(problem, token);
  }
  const broken = board && editProblem(formula, board, catalog);
  if (broken) fail(broken, { start: tokens[0].start, end: tokens[tokens.length - 1].end });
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
