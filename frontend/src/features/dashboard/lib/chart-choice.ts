import { cropLabel } from "@/lib/product-categories";

import type { ChartCard, ChartId, ChartPeriod, ReadyChart } from "../api/chart-types";
import type { Catalog, CatalogHarvest, CatalogProduct } from "../api/types";
import { CHART_DEFINITIONS, isKnownChart } from "./chart-model";
import { MAX_TITLE } from "./limits";
import { findProduct, harvestsOf } from "./metrics";
import { BUILDER, CHART_FIELDS, CHART_TITLES } from "./texts";
import { cutText } from "./title";
import type { Readable } from "./validation";

export type ChartChoice = {
  chart: ChartId | null;
  months: "6" | "12";
  period: ChartPeriod;
  accountId: string | null;
  categoryId: string | null;
  productId: string | null;
  crop: string | null;
  harvestId: string | null;
};

export type ReadableChoices = Readable & { categories: boolean };

export const CHOICE_FIELDS: Partial<Record<string, `choice.${keyof ChartChoice}`>> = {
  chart: "choice.chart",
  months: "choice.months",
  period: "choice.period",
  account_id: "choice.accountId",
  category_id: "choice.categoryId",
  product_id: "choice.productId",
  crop: "choice.crop",
  harvest: "choice.harvestId",
};

export const NEW_CHOICE: ChartChoice = {
  chart: null,
  months: "6",
  period: "this_month",
  accountId: null,
  categoryId: null,
  productId: null,
  crop: null,
  harvestId: null,
};

export const LAST_YEAR_ACTIVE = false;

export function periodOptions(chosen: ChartPeriod, offersLastYear: boolean = LAST_YEAR_ACTIVE) {
  return CHART_FIELDS.periods.filter(({ value }) => value !== "last_year" || offersLastYear || chosen === value);
}

export function availableCharts(catalog: Catalog): ChartId[] {
  return catalog.charts.map(({ id }) => id).filter(isKnownChart);
}

export function choiceFields(chart: ChartId) {
  const definition = CHART_DEFINITIONS[chart];
  const isColumns = definition.shape === "columns";
  return {
    months: isColumns && definition.columns === null,
    period: !isColumns && definition.hasPeriod,
    account: isColumns && definition.takesAccount === true,
    category: chart === "category_by_month",
    product: definition.takesProduct === true,
    crop: definition.takesCrop === true,
    harvest: Boolean(definition.takesHarvest),
    harvestRequired: definition.takesHarvest === "required",
  };
}

export function grainProducts(catalog: Catalog): CatalogProduct[] {
  return catalog.products
    .filter(({ grain }) => grain)
    .sort((one, other) => one.name.localeCompare(other.name, "pt-BR"));
}

function newestHarvests(catalog: Catalog): CatalogHarvest[] {
  return [...catalog.harvests].sort((one, other) => other.starts_on.localeCompare(one.starts_on));
}

function firstHarvest(catalog: Catalog): CatalogHarvest | undefined {
  const harvests = newestHarvests(catalog);
  return harvests.find(({ current }) => current) ?? harvests.at(0);
}

export function choiceHarvests({ chart, productId, crop, harvestId }: ChartChoice, catalog: Catalog): CatalogHarvest[] {
  const takes = chart && choiceFields(chart);
  if (takes?.harvestRequired) return newestHarvests(catalog);
  if (takes?.crop) return harvestsOf(catalog, crop);
  const product = findProduct(catalog, productId);
  return product ? harvestsOf(catalog, product.crop) : catalog.harvests.filter(({ id }) => id === harvestId);
}

export function withFirstChoices(choice: ChartChoice, catalog: Catalog): ChartChoice {
  if (!choice.chart) return choice;
  const takes = choiceFields(choice.chart);
  const harvest = catalog.harvests.find(({ id }) => id === choice.harvestId);
  const next = { ...choice };
  if (takes.product) next.productId ||= grainProducts(catalog).at(0)?.id ?? null;
  if (takes.crop) next.crop ||= (harvest ?? firstHarvest(catalog) ?? grainProducts(catalog).at(0))?.crop ?? null;
  if (takes.harvestRequired) next.harvestId ||= firstHarvest(catalog)?.id ?? null;
  return harvest ? withHarvestOfChoice(next, catalog) : next;
}

export function chartDefaults(chart: ChartId, catalog: Catalog, choice = NEW_CHOICE): ChartChoice {
  const next = withFirstChoices({ ...choice, chart }, catalog);
  if (!choiceFields(chart).category || next.categoryId) return next;
  return { ...next, categoryId: catalog.categories.at(0)?.id ?? null };
}

export function drawableCharts(catalog: Catalog): ChartId[] {
  return availableCharts(catalog).filter((chart) => choiceToReady(chartDefaults(chart, catalog)) !== null);
}

export function withHarvestOfChoice(choice: ChartChoice, catalog: Catalog): ChartChoice {
  const isOffered = choiceHarvests(choice, catalog).some(({ id }) => id === choice.harvestId);
  return isOffered ? choice : { ...choice, harvestId: null };
}

export function goneChoices(
  choice: ChartChoice,
  catalog: Catalog,
  readable: ReadableChoices,
): Partial<Record<keyof ChartChoice, string>> {
  const { chart, accountId, categoryId, productId, harvestId } = choice;
  if (!chart) return {};
  const takes = choiceFields(chart);
  const isGone = (id: string | null, options: readonly { id: string }[]) =>
    id !== null && !options.some((option) => option.id === id);
  return {
    ...(takes.account && readable.accounts && isGone(accountId, catalog.accounts) ? { accountId: BUILDER.accountGone } : {}),
    ...(takes.category && readable.categories && isGone(categoryId, catalog.categories)
      ? { categoryId: CHART_FIELDS.categoryGone }
      : {}),
    ...(takes.product && readable.products && isGone(productId, grainProducts(catalog))
      ? { productId: BUILDER.productGone }
      : {}),
    ...(takes.harvest && readable.harvests && isGone(harvestId, choiceHarvests(choice, catalog))
      ? { harvestId: BUILDER.harvestGone }
      : {}),
  };
}

export function missingChoice({ chart, categoryId, productId, crop, harvestId }: ChartChoice): Partial<Record<keyof ChartChoice, string>> {
  if (!chart) return { chart: CHART_FIELDS.none };
  const takes = choiceFields(chart);
  if (takes.category && !categoryId) return { categoryId: CHART_FIELDS.chooseCategory };
  if (takes.crop && !crop) return { crop: CHART_FIELDS.chooseCrop };
  if (takes.harvestRequired && !harvestId) return { harvestId: CHART_FIELDS.chooseHarvest };
  return takes.product && !productId ? { productId: BUILDER.productRequired } : {};
}

export function choiceToReady(choice: ChartChoice): ReadyChart | null {
  const { chart, months, period, accountId, categoryId, productId, crop, harvestId } = choice;
  if (!chart || Object.keys(missingChoice(choice)).length > 0) return null;
  const takes = choiceFields(chart);
  return {
    chart,
    options: {
      ...(takes.months ? { months: months === "12" ? 12 : 6 } : {}),
      ...(takes.period ? { period } : {}),
      ...(takes.account && accountId ? { account_id: accountId } : {}),
      ...(takes.category && categoryId ? { category_id: categoryId } : {}),
      ...(takes.product && productId ? { product_id: productId } : {}),
      ...(takes.crop && crop ? { crop } : {}),
      ...(takes.harvest && harvestId ? { harvest: harvestId } : {}),
    },
  };
}

export function readyToChoice({ ready: { chart, options } }: ChartCard): ChartChoice {
  return {
    chart,
    months: options.months === 12 ? "12" : "6",
    period: options.period ?? NEW_CHOICE.period,
    accountId: options.account_id ?? null,
    categoryId: options.category_id ?? null,
    productId: options.product_id ?? null,
    crop: options.crop ?? null,
    harvestId: options.harvest ?? null,
  };
}

export function suggestedChartTitle(
  { chart, accountId, categoryId, productId, crop, harvestId }: ChartChoice,
  catalog: Catalog,
): string {
  if (!chart) return "";
  const takes = choiceFields(chart);
  const category = takes.category && catalog.categories.find(({ id }) => id === categoryId)?.name;
  if (category) return cutText(CHART_FIELDS.ofCategory(category), MAX_TITLE);
  const account = takes.account && catalog.accounts.find(({ id }) => id === accountId)?.name;
  const product = takes.product && findProduct(catalog, productId)?.name;
  const cropName = takes.crop && crop && cropLabel(crop);
  const harvest = takes.harvest && catalog.harvests.find(({ id }) => id === harvestId)?.name;
  return cutText([CHART_TITLES[chart], account, product, cropName, harvest].filter(Boolean).join(" · "), MAX_TITLE);
}
