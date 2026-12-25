import { HARVEST_SEASON_LABELS } from "@/components/shared/harvest-select";
import { formatCalendarDate } from "@/lib/formatters";
import { isCalendarDate } from "@/lib/validators";

import type { Catalog, MetricLeaf } from "../../api/types";
import { catalogMetric, findProduct, metricName } from "../metrics";
import { CURRENT_HARVEST } from "../rows";
import { BUILDER, WORDS } from "../texts";
import type { Readable } from "../validation";
import { FIGURE_WORDS } from "./texts";

export type FigureInfo = { text: string; problem: "locked" | "gone" | "hidden" | null };

function lowerFirst(text: string): string {
  return text.charAt(0).toLocaleLowerCase("pt-BR") + text.slice(1);
}

export function figureInfo(leaf: MetricLeaf, catalog: Catalog, readable: Readable): FigureInfo {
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
    params.due_until && isCalendarDate(params.due_until) ? FIGURE_WORDS.due(formatCalendarDate(params.due_until)) : null,
  ];
  if (catalogMetric(catalog, leaf.metric) === null) {
    problem = "locked";
    words.push(FIGURE_WORDS.locked);
  }
  return { text: words.filter(Boolean).join(" · "), problem };
}
