import type { Comparator, Formula } from "../api/types";
import { MAX_DEPTH } from "../lib/limits";

const COMPARATORS: readonly Comparator[] = ["eq", "ne", "lt", "le", "gt", "ge"];
const CONSTANTS = ["-1", "0", "2", "0.10", "-3.5", "1000", "-1.0", "007", "-0", "1234567890123.123456"];

export function randomTrees(seed: number, count: number, figures: readonly Formula[]): Formula[] {
  let state = seed;
  const below = (limit: number) => {
    state = (Math.imul(state, 1_664_525) + 1_013_904_223) >>> 0;
    return Math.floor((state / 2 ** 32) * limit);
  };
  let isFilled = false;
  const pick = <T,>(items: readonly T[]): T => items[below(items.length)];
  const split = (leaves: number, parts: number, depth: number): Formula[] => {
    const sizes = Array<number>(parts).fill(1);
    for (let left = leaves - parts; left > 0; left -= 1) sizes[below(parts)] += 1;
    return sizes.map((size) => tree(size, depth));
  };
  const tree = (leaves: number, depth: number): Formula => {
    if (depth > leaves && (below(3) === 0 || (isFilled && leaves === 1))) return { fn: "abs", args: [tree(leaves, depth - 1)] };
    if (leaves === 1) return below(3) > 0 ? pick(figures) : { const: pick(CONSTANTS) };
    const inside = depth - 1;
    const kind = below(leaves >= 4 ? 7 : 6);
    if (kind === 0) return { op: "mul", args: [{ const: "-1" }, tree(leaves - 1, inside)] };
    if (kind === 1) return { fn: "round", args: [tree(leaves - 1, inside), { const: String(below(7)) }] };
    if (kind === 2) return { fn: "if_error", args: split(leaves, 2, inside) };
    if (kind === 3) return { fn: pick(["sum", "avg", "min", "max"]), args: split(leaves, 2 + below(leaves - 1), inside) };
    if (kind === 6) {
      const sides = 2 + below(leaves - 3);
      const condition = { cmp: pick(COMPARATORS), args: split(sides, 2, inside - 1) };
      return { fn: "if", args: [condition, ...split(leaves - sides, 2, inside)] };
    }
    const name = pick(["add", "sub", "mul", "div"] as const);
    const parts = name === "add" || name === "mul" ? 2 + below(Math.min(leaves, 8) - 1) : 2;
    return { op: name, args: split(leaves, parts, inside) };
  };
  return Array.from({ length: count }, () => {
    const leaves = 1 + below(12);
    isFilled = below(2) === 0;
    return tree(leaves, pick([leaves, leaves + 1, MAX_DEPTH]));
  });
}
