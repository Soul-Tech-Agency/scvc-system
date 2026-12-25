import type { Card, CardValue, Catalog, Formula, LayoutCard } from "../api/types";
import { plainName } from "./formula-text/tokens";
import { cardName, isKnownCard } from "./known-card";
import { answersByHarvest, depthOf, isCardLeaf, isMetric, leavesOf } from "./leaves";
import { MAX_DEPTH, MAX_NUMBERS } from "./limits";
import { UNTITLED } from "./texts";

export type Board = {
  cardId: string;
  cards: readonly LayoutCard[];
  values?: readonly CardValue[];
  unsaved?: readonly string[];
};

type ProblemKind = "removed" | "unsupported" | "too_deep" | "too_many" | "several" | "circle";
export type Problem = { kind: ProblemKind; cardId: string };
type Measure = { numbers: number; depth: number; problem: Problem | null };

const FROM_MILDEST: readonly ProblemKind[] = ["removed", "unsupported", "too_deep", "too_many", "several", "circle"];

function worst(known: Problem | null, found: Problem | null): Problem | null {
  if (!known || !found) return known ?? found;
  return FROM_MILDEST.indexOf(found.kind) > FROM_MILDEST.indexOf(known.kind) ? found : known;
}

function isNumberCard(card: LayoutCard | undefined): card is Card {
  return card !== undefined && isKnownCard(card);
}

export function blocksSaving(problem: Problem | null): problem is Problem {
  return problem !== null && problem.kind !== "removed" && problem.kind !== "unsupported";
}

function usedIn(formula: Formula): string[] {
  return leavesOf(formula)
    .filter(isCardLeaf)
    .map((leaf) => leaf.card);
}

export function measuresOf(cards: readonly LayoutCard[], catalog: Catalog | undefined, editing?: string) {
  const known = new Map<string, Measure>();
  const open = new Set(editing === undefined ? [] : [editing]);
  const measure = (id: string): Measure => {
    const measured = known.get(id);
    if (measured) return measured;
    const broken = (kind: ProblemKind): Measure => ({ numbers: 1, depth: 1, problem: { kind, cardId: id } });
    if (open.has(id)) return broken("circle");
    const card = cards.find((item) => item.id === id);
    if (!card) return broken("removed");
    if (!isNumberCard(card)) return broken(card.kind === "chart" ? "several" : "unsupported");
    open.add(id);
    const inside = new Map(usedIn(card.formula).map((used) => [used, measureUsed(used)]));
    open.delete(id);
    let problem = [...inside.values()].reduce<Problem | null>((found, used) => worst(found, used.problem), null);
    const numbers = leavesOf(card.formula)
      .map((leaf) => (isCardLeaf(leaf) ? (inside.get(leaf.card)?.numbers ?? 1) : 1))
      .reduce((total, count) => total + count, 0);
    const depth = depthOf(card.formula, (used) => inside.get(used)?.depth ?? 1);
    if (numbers > MAX_NUMBERS) problem = worst(problem, { kind: "too_many", cardId: id });
    if (depth > MAX_DEPTH) problem = worst(problem, { kind: "too_deep", cardId: id });
    const result = { numbers, depth, problem };
    known.set(id, result);
    return result;
  };
  const measureUsed = (id: string): Measure => {
    const measured = measure(id);
    if (measured.problem?.kind === "circle") return { ...measured, problem: { kind: "circle", cardId: id } };
    const card = cards.find((item) => item.id === id);
    const isSeveral = isNumberCard(card) && isMetric(card.formula) && answersByHarvest(card.formula, catalog);
    return isSeveral ? { ...measured, problem: worst(measured.problem, { kind: "several", cardId: id }) } : measured;
  };
  return { measure, measureUsed };
}

export function reachedFrom(formula: Formula, cards: readonly LayoutCard[]): Card[] {
  const seen = new Set<string>();
  const reached: Card[] = [];
  const next = usedIn(formula);
  for (let id = next.pop(); id !== undefined; id = next.pop()) {
    const wanted = id;
    const card = cards.find((item) => item.id === wanted);
    if (seen.has(wanted) || !isNumberCard(card)) continue;
    seen.add(wanted);
    reached.push(card);
    next.push(...usedIn(card.formula));
  }
  return reached;
}

export function usesRemovedCard(formula: Formula, cards: readonly LayoutCard[]): boolean {
  return [{ formula }, ...reachedFrom(formula, cards)].some((card) =>
    usedIn(card.formula).some((id) => !cards.some((item) => item.id === id)),
  );
}

export function cardsUsing(id: string, cards: readonly LayoutCard[]): Card[] {
  return cards.filter(isNumberCard).filter((card) => {
    if (card.id === id) return false;
    return [card, ...reachedFrom(card.formula, cards)].some((item) => usedIn(item.formula).includes(id));
  });
}

export function brokenByEdit(
  { cardId, cards }: Board,
  formula: Formula,
  catalog: Catalog | undefined,
): { card: Card; problem: Problem } | null {
  const users = cardsUsing(cardId, cards);
  if (users.length === 0) return null;
  const before = measuresOf(cards, catalog);
  const edited = cards.map((card) => (card.id === cardId && isNumberCard(card) ? { ...card, formula } : card));
  const after = measuresOf(edited, catalog);
  for (const card of users) {
    const { problem } = after.measure(card.id);
    if (blocksSaving(problem) && !blocksSaving(before.measure(card.id).problem)) return { card, problem };
  }
  return null;
}

export function usableCards({ cardId, cards }: Board, catalog: Catalog): Card[] {
  const { measureUsed } = measuresOf(cards, catalog, cardId);
  return cards.filter(isNumberCard).filter((card) => measureUsed(card.id).problem === null);
}

export function unsavedFor(formula: Formula, { cards, unsaved = [] }: Board): Card[] {
  return reachedFrom(formula, cards).filter((card) => unsaved.includes(card.id));
}

export function titleOf(card: LayoutCard): string {
  return cardName(card, [card]);
}

export function cardLabel(id: string, cards: readonly LayoutCard[]): string | null {
  const index = cards.findIndex((card) => card.id === id);
  if (index < 0) return null;
  const title = titleOf(cards[index]);
  const isRepeated = cards.some((card, position) => {
    const other = titleOf(card);
    return card.id !== id && [other, UNTITLED.repeated(other, position + 1)].some((name) => plainName(name) === plainName(title));
  });
  return isRepeated ? UNTITLED.repeated(title, index + 1) : title;
}
