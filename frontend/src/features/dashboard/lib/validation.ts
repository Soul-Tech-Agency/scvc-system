import { isCalendarDate } from "@/lib/validators";

import type { Catalog } from "../api/types";
import { findProduct, requiresProduct } from "./metrics";
import { CURRENT_HARVEST, readsHarvest, type MeasureTerm } from "./rows";
import { BUILDER } from "./texts";

export type FilterField = "account" | "due" | "product" | "harvest" | "season";

export type Readable = { accounts: boolean; products: boolean; harvests: boolean };

export function filterErrors(
  term: MeasureTerm,
  alone: boolean,
  catalog: Catalog,
  readable: Readable,
): ReadonlyMap<FilterField, string> {
  const errors = new Map<FilterField, string>();
  const { metric } = term;
  if (!metric) return errors;
  const { accountId, dueUntil, productId, harvest, season } = term.filters;
  if (accountId && readable.accounts && !catalog.accounts.some((account) => account.id === accountId)) {
    errors.set("account", BUILDER.accountGone);
  }
  if (dueUntil && !isCalendarDate(dueUntil)) errors.set("due", BUILDER.dueInvalid);
  const product = findProduct(catalog, productId);
  if (requiresProduct(metric, catalog) && !productId) errors.set("product", BUILDER.productRequired);
  if (productId && !product && readable.products) errors.set("product", BUILDER.productGone);
  if (!readsHarvest(term, catalog)) return errors;
  if (harvest !== CURRENT_HARVEST) {
    if (readable.harvests && !catalog.harvests.some((option) => option.id === harvest)) {
      errors.set("harvest", BUILDER.harvestGone);
    }
  } else if (season === null || (season === "all" && !alone)) {
    errors.set("season", BUILDER.seasonRequired(product?.name ?? null));
  }
  return errors;
}
