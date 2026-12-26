import { formatCalendarDate } from "@/lib/formatters";
import { isCalendarDate } from "@/lib/validators";

import type { Card, CardValue, Catalog, LayoutCard, MetricLeaf } from "../api/types";
import { isFormulaCard, isMetric, metricLeavesOf } from "./leaves";
import { findProduct } from "./metrics";
import { readFormula } from "./readout";
import { CURRENT_HARVEST } from "./rows";
import { WORDS } from "./texts";

function harvestWords(leaf: MetricLeaf, value: CardValue | undefined, catalog: Catalog | undefined): string | null {
  const { harvest = CURRENT_HARVEST } = leaf.params ?? {};
  if (harvest !== CURRENT_HARVEST) {
    const name = catalog?.harvests.find((option) => option.id === harvest)?.name;
    return name ? WORDS.fixedHarvest(name) : null;
  }
  return value?.lines ? null : usedHarvestWords(value);
}

function usedHarvestWords(value: CardValue | undefined): string | null {
  const names = value?.harvests.map((harvest) => harvest.name) ?? [];
  if (names.length === 0) return null;
  return names.length === 1 ? WORDS.currentHarvest(names[0]) : WORDS.usedHarvests(names.join(" · "));
}

function leafWords(leaf: MetricLeaf, value: CardValue | undefined, catalog: Catalog | undefined): (string | null)[] {
  const params = leaf.params ?? {};
  switch (leaf.metric) {
    case "finance.account_balance": {
      if (!params.account_id) return [WORDS.allAccounts];
      const account = catalog?.accounts.find((option) => option.id === params.account_id);
      return [account ? WORDS.account(account.name) : null];
    }
    case "finance.receivable_open":
    case "finance.payable_open":
      return [
        params.due_until && isCalendarDate(params.due_until)
          ? WORDS.due(formatCalendarDate(params.due_until))
          : WORDS.noDue,
      ];
    case "finance.receiving_capacity": {
      if (!params.product_id) return [WORDS.capacityTotal];
      const product = findProduct(catalog, params.product_id);
      return [product ? WORDS.capacityOf(product.name) : null];
    }
    case "inventory.stock":
      return [
        harvestWords(leaf, value, catalog),
        params.owner === "third_parties" ? WORDS.thirdParties : WORDS.own,
        params.unit === "kg" ? WORDS.kg : params.unit === "t" ? WORDS.t : null,
      ];
    default:
      return [harvestWords(leaf, value, catalog)];
  }
}

export type FilterWords = { readout: string | null; lines: string[] };

export function filterWords(
  card: Pick<Card, "formula">,
  value: CardValue | undefined,
  catalog: Catalog | undefined,
  cards?: readonly LayoutCard[],
): FilterWords {
  if (!isFormulaCard(card) && isMetric(card.formula)) {
    return { readout: null, lines: leafWords(card.formula, value, catalog).filter((line) => line !== null) };
  }
  const used = usedHarvestWords(value);
  return { readout: readFormula(card.formula, catalog, cards), lines: used ? [used] : [] };
}

export function needsCatalog(card: Pick<Card, "formula">, value: CardValue | undefined): boolean {
  if (value?.reason?.code === "no_board_price") return true;
  if (value?.unit === "product_unit") return true;
  if (value?.warnings.some((warning) => warning.units.includes("product_unit"))) return true;
  if (isFormulaCard(card)) return false;
  return metricLeavesOf(card.formula).some(({ metric, params = {} }) => {
    const hasFixedHarvest = params.harvest !== undefined && params.harvest !== CURRENT_HARVEST;
    return Boolean(params.account_id) || hasFixedHarvest || (metric === "finance.receiving_capacity" && Boolean(params.product_id));
  });
}
