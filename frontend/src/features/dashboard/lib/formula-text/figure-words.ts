import { HARVEST_SEASON_LABELS } from "@/components/shared/harvest-select";
import { formatCalendarDate } from "@/lib/formatters";
import { normalizeSearch } from "@/lib/normalize-search";
import { isCalendarDate } from "@/lib/validators";

import type { Catalog, FigureLeaf, LayoutCard, MetricLeaf } from "../../api/types";
import { catalogMetric, findProduct, metricName } from "../metrics";
import { CURRENT_HARVEST } from "../rows";
import { cardLabel, titleOf } from "../references";
import { BUILDER, WORDS } from "../texts";
import type { Readable } from "../validation";
import type { NamedFigure } from "./parse";
import { plainFigures } from "./suggestions";
import { FIGURE_WORDS } from "./texts";

export type FigureInfo = { text: string; problem: "locked" | "gone" | "hidden" | null };

function lowerFirst(text: string): string {
  return text.charAt(0).toLocaleLowerCase("pt-BR") + text.slice(1);
}

export function figureInfo(
  leaf: FigureLeaf,
  catalog: Catalog,
  readable: Readable,
  cards: readonly LayoutCard[] = [],
): FigureInfo {
  if ("card" in leaf) {
    const label = cardLabel(leaf.card, cards);
    return { text: FIGURE_WORDS.card(label ?? FIGURE_WORDS.gone), problem: label === null ? "gone" : null };
  }
  const params = leaf.params ?? {};
  let problem: FigureInfo["problem"] = null;
  const nameOf = (id: string | null | undefined, options: readonly { id: string; name: string }[], canRead: boolean) => {
    if (!id) return null;
    const name = options.find((option) => option.id === id)?.name;
    if (name) return name;
    problem = canRead ? "gone" : "hidden";
    return canRead ? FIGURE_WORDS.gone : FIGURE_WORDS.hidden;
  };
  const harvestWords = () => {
    if (!params.harvest) return null;
    if (params.harvest !== CURRENT_HARVEST) return nameOf(params.harvest, catalog.harvests, readable.harvests);
    const current = lowerFirst(BUILDER.currentHarvest);
    if (!params.season) return current;
    return `${current}, ${HARVEST_SEASON_LABELS[params.season] ?? FIGURE_WORDS.untyped}`;
  };
  const account = nameOf(params.account_id, catalog.accounts, readable.accounts);
  const isGrain = findProduct(catalog, params.product_id)?.grain ?? true;
  const words = [
    metricName(leaf.metric, catalog),
    nameOf(params.product_id, catalog.products, readable.products),
    harvestWords(),
    params.owner === "third_parties" ? lowerFirst(BUILDER.thirdParties) : null,
    isGrain && params.unit === "kg" ? lowerFirst(WORDS.kg) : null,
    isGrain && params.unit === "t" ? lowerFirst(WORDS.t) : null,
    account === null ? null : WORDS.account(account),
    params.due_until
      ? FIGURE_WORDS.due(isCalendarDate(params.due_until) ? formatCalendarDate(params.due_until) : params.due_until)
      : null,
  ];
  if (catalogMetric(catalog, leaf.metric) === null) {
    problem = "locked";
    words.push(FIGURE_WORDS.locked);
  }
  return { text: words.filter(Boolean).join(" · "), problem };
}

export function leafKey(leaf: FigureLeaf): string {
  if ("card" in leaf) return leaf.card;
  const { metric, params } = leaf;
  return JSON.stringify([metric, Object.entries(params ?? {}).filter(([, value]) => value != null).sort()]);
}

function sharesItsName(leaf: MetricLeaf, catalog: Catalog): boolean {
  const { account_id: accountId, product_id: productId, harvest } = leaf.params ?? {};
  const isRepeated = (id: string | null | undefined, options: readonly { id: string; name: string }[]) => {
    const name = options.find((option) => option.id === id)?.name;
    if (name === undefined) return false;
    return options.filter((option) => normalizeSearch(option.name) === normalizeSearch(name)).length > 1;
  };
  return (
    isRepeated(accountId, catalog.accounts) ||
    isRepeated(productId, catalog.products) ||
    isRepeated(harvest, catalog.harvests)
  );
}

export function namedFigures(
  used: readonly MetricLeaf[],
  catalog: Catalog,
  readable: Readable,
  cards: readonly LayoutCard[] = [],
): NamedFigure[] {
  const plain = plainFigures(catalog);
  const known = new Set(plain.map(({ leaf }) => leafKey(leaf)));
  const others = used.flatMap((leaf) => {
    const { text, problem } = figureInfo(leaf, catalog, readable);
    return problem || known.has(leafKey(leaf)) || sharesItsName(leaf, catalog) ? [] : [{ name: text, leaf }];
  });
  const ofCards = cards.flatMap((card) => {
    const title = titleOf(card);
    const label = cardLabel(card.id, cards) ?? title;
    const leaf = { card: card.id };
    const named = { name: FIGURE_WORDS.card(title), leaf };
    return label === title ? [named] : [named, { name: FIGURE_WORDS.card(label), leaf, ambiguous: true }];
  });
  return [...plain, ...others, ...ofCards];
}
