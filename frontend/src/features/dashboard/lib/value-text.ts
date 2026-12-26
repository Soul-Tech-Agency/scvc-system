import type { Card, CardValue, Catalog, LayoutCard } from "../api/types";
import { formatFigure, productUnitOf } from "./figure";
import { isKnownValue } from "./known-value";
import { isFormulaCard } from "./leaves";
import { findProduct } from "./metrics";
import { CARD } from "./texts";

export type StateText = { main: string; help: string | null };

function unavailableText(value: CardValue, catalog: Catalog | undefined): StateText {
  switch (value.reason?.code) {
    case "no_priced_purchase":
      return { main: CARD.noPricedPurchase, help: null };
    case "no_priced_sale":
      return { main: CARD.noPricedSale, help: null };
    case "no_board_price":
      return { main: CARD.noBoardPrice(findProduct(catalog, value.reason.product_id)?.name ?? null), help: null };
    case "card_removed":
      return { main: CARD.cardRemoved, help: null };
    case "card_not_usable":
      return { main: CARD.cardNotUsable, help: null };
    case "card_has_bills":
      return { main: CARD.cardHasBills, help: null };
    case "not_found":
      return { main: CARD.notFound, help: null };
    default:
      return { main: CARD.unavailable, help: CARD.unavailableHelp };
  }
}

export function stateText(card: Pick<Card, "formula">, value: CardValue, catalog: Catalog | undefined): StateText {
  switch (value.state) {
    case "no_permission":
      return {
        main: isFormulaCard(card) ? CARD.noPermissionFormula : CARD.noPermission,
        help: CARD.noPermissionHelp,
      };
    case "unavailable":
      return unavailableText(value, catalog);
    case "no_current_harvest":
      return { main: CARD.noHarvest, help: CARD.noHarvestHelp };
    case "division_by_zero":
      return { main: CARD.divisionByZero, help: null };
    case "too_large":
      return { main: CARD.tooLarge, help: null };
    default:
      return { main: CARD.failed, help: null };
  }
}

export function spokenValue(
  card: Pick<Card, "formula" | "format">,
  value: CardValue,
  catalog: Catalog | undefined,
  cards?: readonly LayoutCard[],
): string {
  if (!isKnownValue(value)) return CARD.unsupported;
  const productUnit = productUnitOf(card, catalog, cards);
  if (value.lines) {
    return value.lines
      .map((line) => `${line.harvest.name}, ${formatFigure(line.value, line.unit, card.format, productUnit).text}`)
      .join("; ");
  }
  if (value.state === "ok" && value.value !== null) {
    return formatFigure(value.value, value.unit, card.format, productUnit).text;
  }
  return stateText(card, value, catalog).main;
}
