import type { Control } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { FieldLegend, FieldSet } from "@/components/ui/field";

import type { ChartId } from "../api/chart-types";
import type { Catalog } from "../api/types";
import { availableCharts, choiceFields } from "../lib/chart-choice";
import type { CardForm } from "../lib/form-values";
import { BUILDER, CHART_FIELDS, CHART_TITLES, WORDS } from "../lib/texts";
import { OptionSelect, type SelectOption } from "./builder-field";

const ALL = "all";

type FieldName = `choice.${"chart" | "months" | "period" | "accountId" | "categoryId"}`;

export function ChartFields({
  control,
  chart,
  accountId,
  catalog,
  canReadAccounts,
  refusalOf,
  onChange,
}: {
  control: Control<CardForm>;
  chart: ChartId | null;
  accountId: string | null;
  catalog: Catalog;
  canReadAccounts: boolean;
  refusalOf: (name: FieldName) => string | undefined;
  onChange: (name: FieldName, value: string | null) => void;
}) {
  const available = availableCharts(catalog);
  const charts = chart && !available.includes(chart) ? [chart, ...available] : available;
  const takes = chart ? choiceFields(chart) : null;
  const isAccountGone = canReadAccounts && accountId !== null && !catalog.accounts.some(({ id }) => id === accountId);

  if (charts.length === 0) return <p className="text-sm text-muted-foreground">{CHART_FIELDS.none}</p>;

  const select = (name: FieldName, label: string, options: readonly SelectOption[], placeholder?: string, gone?: string) => (
    <FormField
      control={control}
      name={name}
      label={label}
      note={gone ?? refusalOf(name)}
      render={({ field, controlProps }) => (
        <OptionSelect
          {...controlProps}
          value={field.value ?? (name === "choice.accountId" ? ALL : null)}
          options={options}
          placeholder={placeholder}
          onChange={(value) => onChange(name, value === ALL ? null : value)}
          onClose={field.onBlur}
        />
      )}
    />
  );
  const named = (options: readonly { id: string; name: string }[]) =>
    options.map(({ id, name }) => ({ value: id, label: name }));

  return (
    <FieldSet className="min-w-0">
      <FieldLegend>{CHART_FIELDS.chart}</FieldLegend>
      {select("choice.chart", CHART_FIELDS.which, charts.map((id) => ({ value: id, label: CHART_TITLES[id] })))}
      {takes?.category
        ? select("choice.categoryId", CHART_FIELDS.category, named(catalog.categories), CHART_FIELDS.chooseCategory)
        : null}
      {takes?.account
        ? select(
            "choice.accountId",
            BUILDER.account,
            [{ value: ALL, label: WORDS.allAccounts }, ...named(catalog.accounts)],
            BUILDER.chooseAccount,
            isAccountGone ? BUILDER.accountGone : undefined,
          )
        : null}
      {takes?.months ? select("choice.months", CHART_FIELDS.period, CHART_FIELDS.months) : null}
      {takes?.period ? select("choice.period", CHART_FIELDS.period, CHART_FIELDS.periods) : null}
    </FieldSet>
  );
}
