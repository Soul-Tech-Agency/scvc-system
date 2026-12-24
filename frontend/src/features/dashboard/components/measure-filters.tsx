"use client";

import { DateInput } from "@/components/shared/date-input";
import { harvestSeasonLabel } from "@/components/shared/harvest-select";
import { OptionCombobox } from "@/components/shared/option-combobox";
import { FieldDescription } from "@/components/ui/field";
import { formatCalendarPeriod } from "@/lib/formatters";

import type { Catalog, CatalogHarvest, MetricParam } from "../api/types";
import { catalogMetric, findProduct, metricParams, requiresProduct, takesOnlyGrain } from "../lib/metrics";
import {
  CURRENT_HARVEST,
  changeProduct,
  isGrainTerm,
  readsHarvest,
  type Filters,
  type MeasureTerm,
  type SeasonChoice,
} from "../lib/rows";
import { BUILDER, GRAIN_UNITS, SEASONS, WORDS } from "../lib/texts";
import { useBuilder } from "./builder-context";
import { BuilderField, OptionSelect } from "./builder-field";

const ALL = "all";
const OWNERS = [
  { value: "company", label: BUILDER.own },
  { value: "third_parties", label: BUILDER.thirdParties },
] as const;

const names = new Intl.ListFormat("pt-BR", { type: "conjunction" });

function harvestLine(harvest: CatalogHarvest): string {
  const period = formatCalendarPeriod(harvest.starts_on, harvest.ends_on);
  const season = harvestSeasonLabel(harvest);
  return season ? `${period} · ${season}` : period;
}

function harvestsOf(catalog: Catalog, crop: string | null): CatalogHarvest[] {
  return catalog.harvests
    .filter((harvest) => harvest.crop === crop)
    .sort((one, other) => other.starts_on.localeCompare(one.starts_on));
}

function todayText(harvests: readonly CatalogHarvest[], season: SeasonChoice): string | null {
  if (season === null) return null;
  const read = harvests
    .filter((harvest) => harvest.current && (season === ALL || (harvest.season ?? "none") === season))
    .sort(
      (one, other) => one.starts_on.localeCompare(other.starts_on) || one.name.localeCompare(other.name, "pt-BR"),
    );
  return read.length > 0 ? BUILDER.today(names.format(read.map((harvest) => harvest.name))) : BUILDER.todayNone;
}

export function MeasureFilters({ rowKey, term }: { rowKey: string; term: MeasureTerm }) {
  const { catalog, readable, alone, errorAt, touch, changeTerm } = useBuilder();
  const { metric, filters } = term;
  if (metric === null || catalogMetric(catalog, metric) === null) return null;

  const params = metricParams(metric, catalog);
  if (params.length === 0) return <FieldDescription>{BUILDER.noFilters}</FieldDescription>;

  const takes = (param: MetricParam) => params.includes(param);
  const change = (next: Partial<Filters>) => changeTerm(rowKey, { ...term, filters: { ...filters, ...next } });
  const product = findProduct(catalog, filters.productId);
  const needsProduct = requiresProduct(metric, catalog);
  const isGrain = filters.productId !== null && isGrainTerm(term, catalog);
  const harvests = harvestsOf(catalog, product?.crop ?? null);
  const hasHarvest = readsHarvest(term, catalog);
  const isCurrent = filters.harvest === CURRENT_HARVEST;
  const products = catalog.products.filter((option) => option.grain || !takesOnlyGrain(metric));
  const seasonOptions = alone ? [{ value: ALL, label: BUILDER.allSeasons }, ...SEASONS] : SEASONS;
  const today = readable.harvests && product ? todayText(harvests, filters.season) : null;

  return (
    <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
      {takes("account_id") ? (
        <BuilderField label={BUILDER.account} error={errorAt(rowKey, "account")}>
          {(control) => (
            <OptionSelect
              {...control}
              value={filters.accountId ?? ALL}
              placeholder={BUILDER.chooseAccount}
              options={[
                { value: ALL, label: WORDS.allAccounts },
                ...catalog.accounts.map((account) => ({ value: account.id, label: account.name })),
              ]}
              onChange={(value) => change({ accountId: value === ALL ? null : value })}
              onClose={() => touch(rowKey, "account")}
            />
          )}
        </BuilderField>
      ) : null}
      {takes("due_until") ? (
        <BuilderField label={BUILDER.due} optional error={errorAt(rowKey, "due")} help={BUILDER.dueHelp}>
          {(control) => (
            <DateInput
              {...control}
              value={filters.dueUntil}
              onChange={(value) => change({ dueUntil: value })}
              onBlur={() => touch(rowKey, "due")}
            />
          )}
        </BuilderField>
      ) : null}
      {takes("product_id") ? (
        <BuilderField
          label={BUILDER.product}
          optional={!needsProduct}
          error={readable.products ? errorAt(rowKey, "product") : undefined}
          help={
            !readable.products
              ? BUILDER.productNoPermission
              : needsProduct
                ? undefined
                : BUILDER.capacityHelp
          }
        >
          {(control) => (
            <OptionCombobox
              {...control}
              aria-required={needsProduct || undefined}
              value={filters.productId}
              selectedLabel={BUILDER.chooseProduct}
              options={products.map((option) => ({ value: option.id, label: option.name }))}
              onChange={(value) => changeTerm(rowKey, changeProduct(term, value, catalog))}
              onBlur={() => touch(rowKey, "product")}
              placeholder={BUILDER.chooseProduct}
              searchLabel={BUILDER.searchProduct}
              emptyText={BUILDER.noProduct}
              countText={BUILDER.productCount}
              clearLabel={needsProduct ? undefined : BUILDER.clearProduct}
              disabled={!readable.products}
            />
          )}
        </BuilderField>
      ) : null}
      {hasHarvest ? (
        <BuilderField label={BUILDER.harvest} error={errorAt(rowKey, "harvest")}>
          {(control) => (
            <OptionSelect
              {...control}
              value={filters.harvest}
              placeholder={BUILDER.chooseHarvest}
              options={[
                {
                  value: CURRENT_HARVEST,
                  label: BUILDER.currentHarvest,
                  description: BUILDER.currentHarvestHelp,
                },
                ...harvests.map((harvest) => ({
                  value: harvest.id,
                  label: harvest.name,
                  description: harvestLine(harvest),
                })),
              ]}
              onChange={(value) => change({ harvest: value })}
              onClose={() => touch(rowKey, "harvest")}
            />
          )}
        </BuilderField>
      ) : null}
      {hasHarvest && isCurrent ? (
        <BuilderField
          label={BUILDER.season}
          error={errorAt(rowKey, "season")}
          help={
            today || filters.season === "none" ? (
              <>
                {today}
                {today && filters.season === "none" ? " " : null}
                {filters.season === "none" ? BUILDER.untypedHelp : null}
              </>
            ) : undefined
          }
        >
          {(control) => (
            <OptionSelect
              {...control}
              value={filters.season}
              placeholder={BUILDER.chooseSeason}
              options={seasonOptions}
              onChange={(value) => change({ season: value as SeasonChoice })}
              onClose={() => touch(rowKey, "season")}
            />
          )}
        </BuilderField>
      ) : null}
      {takes("owner") ? (
        <BuilderField label={BUILDER.owner}>
          {(control) => (
            <OptionSelect
              {...control}
              value={filters.owner}
              options={OWNERS}
              onChange={(value) => change({ owner: value as Filters["owner"] })}
            />
          )}
        </BuilderField>
      ) : null}
      {takes("unit") && isGrain ? (
        <BuilderField label={BUILDER.unit}>
          {(control) => (
            <OptionSelect
              {...control}
              value={filters.unit}
              options={GRAIN_UNITS}
              onChange={(value) => change({ unit: value as Filters["unit"] })}
            />
          )}
        </BuilderField>
      ) : null}
      {takes("unit") && product && !product.grain ? (
        <FieldDescription className="self-end">{BUILDER.ownUnit(product.unit_label)}</FieldDescription>
      ) : null}
    </div>
  );
}
