import { isCalendarDate } from "@/lib/validators";

import type { Catalog } from "../api/types";
import { fixedNumberError } from "./fixed-number";
import { MAX_GROUP_LEVELS, MAX_JOINED, MAX_NUMBERS } from "./limits";
import { findProduct, requiresProduct } from "./metrics";
import { operationSymbol } from "./readout";
import {
  CURRENT_HARVEST,
  additiveTerms,
  countTerms,
  groupLevels,
  readsHarvest,
  rowsAreAlone,
  type MeasureTerm,
  type Row,
} from "./rows";
import { BUILDER } from "./texts";

export const ROOT = "root";
export const FOOTER = "footer";

export type RowField = "metric" | "account" | "due" | "product" | "harvest" | "season" | "fixed" | "group";

export type RowErrors = ReadonlyMap<string, string>;

export type Readable = { accounts: boolean; products: boolean; harvests: boolean };

export function fieldPath(rowKey: string, field: RowField): string {
  return `${rowKey}:${field}`;
}

export function levelPath(groupKey: string | null): string {
  return `level:${groupKey ?? ROOT}`;
}

const GONE: readonly string[] = [BUILDER.accountGone, BUILDER.productGone, BUILDER.harvestGone];

export function isGone(message: string): boolean {
  return GONE.includes(message);
}

function measureErrors(
  key: string,
  term: MeasureTerm,
  alone: boolean,
  catalog: Catalog,
  readable: Readable,
): [string, string][] {
  const metric = term.metric;
  if (!metric) return [];
  const errors: [string, string][] = [];
  const add = (field: RowField, message: string) => errors.push([fieldPath(key, field), message]);
  const { accountId, dueUntil, productId, harvest, season } = term.filters;
  if (accountId && readable.accounts && !catalog.accounts.some((account) => account.id === accountId)) {
    add("account", BUILDER.accountGone);
  }
  if (dueUntil && !isCalendarDate(dueUntil)) add("due", BUILDER.dueInvalid);
  const product = findProduct(catalog, productId);
  if (requiresProduct(metric, catalog) && !productId) add("product", BUILDER.productRequired);
  if (productId && !product && readable.products) add("product", BUILDER.productGone);
  if (!readsHarvest(term, catalog)) return errors;
  if (harvest !== CURRENT_HARVEST) {
    if (readable.harvests && !catalog.harvests.some((option) => option.id === harvest)) {
      add("harvest", BUILDER.harvestGone);
    }
  } else if (season === null || (season === "all" && !alone)) {
    add("season", BUILDER.seasonRequired(product?.name ?? null));
  }
  return errors;
}

function tooManyJoined(rows: readonly Row[]): string | null {
  const terms = additiveTerms(rows);
  const negatives = terms.filter((term) => term.negative).length;
  if (Math.max(negatives, terms.length - negatives) > MAX_JOINED) return BUILDER.tooManySums;
  const crowded = terms.some(({ factors }) => {
    const denominators = factors.filter((row, index) => index > 0 && row.op === "div").length;
    return Math.max(denominators, factors.length - denominators) > MAX_JOINED;
  });
  return crowded ? BUILDER.tooManyProducts : null;
}

export function validateRows(rows: readonly Row[], catalog: Catalog, readable: Readable): RowErrors {
  const alone = rowsAreAlone(rows);
  const errors = new Map<string, string>();
  const visit = (level: readonly Row[], groupKey: string | null) => {
    level.forEach((row, index) => {
      if (row.term.kind === "group") {
        if (row.term.rows.length === 0) errors.set(fieldPath(row.key, "group"), BUILDER.emptyGroup);
        else visit(row.term.rows, row.key);
        return;
      }
      if (row.term.kind === "const") {
        const message = fixedNumberError(row.term.text);
        if (message) errors.set(fieldPath(row.key, "fixed"), message);
        return;
      }
      if (row.term.metric === null) {
        errors.set(
          fieldPath(row.key, "metric"),
          index === 0 ? BUILDER.measureRequired : BUILDER.missingAfter(operationSymbol(row.op)),
        );
      }
      for (const [path, message] of measureErrors(row.key, row.term, alone, catalog, readable)) {
        errors.set(path, message);
      }
    });
    const crowded = tooManyJoined(level);
    if (crowded) errors.set(levelPath(groupKey), crowded);
  };
  visit(rows, null);
  if (countTerms(rows) > MAX_NUMBERS) errors.set(FOOTER, BUILDER.tooManyNumbers);
  else if (groupLevels(rows) > MAX_GROUP_LEVELS) errors.set(FOOTER, BUILDER.tooManyLevels);
  return errors;
}
