import { useFormState, type Control } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { FieldLegend, FieldSet } from "@/components/ui/field";

import type { Catalog } from "../api/types";
import {
  availableCharts,
  choiceFields,
  goneChoices,
  type ChartChoice,
  type ReadableChoices,
} from "../lib/chart-choice";
import type { CardForm } from "../lib/form-values";
import { BUILDER, CHART, CHART_FIELDS, CHART_TITLES, WORDS } from "../lib/texts";
import { OptionSelect, type SelectOption } from "./builder-field";

const ALL = "all";

type FieldName = `choice.${keyof ChartChoice}`;

export function ChartFields({
  control,
  choice,
  catalog,
  readable,
  refusalOf,
  onChange,
}: {
  control: Control<CardForm>;
  choice: ChartChoice;
  catalog: Catalog;
  readable: ReadableChoices;
  refusalOf: (name: FieldName) => string | undefined;
  onChange: (name: FieldName, value: string | null) => void;
}) {
  const { chart, accountId, categoryId } = choice;
  const { errors } = useFormState({ control, name: "choice" });
  const available = availableCharts(catalog);
  const charts = chart && !available.includes(chart) ? [chart, ...available] : available;
  const takes = chart ? choiceFields(chart) : null;
  const gone = goneChoices(choice, catalog, readable);

  if (charts.length === 0) return <p className="text-sm text-muted-foreground">{CHART_FIELDS.none}</p>;

  const select = (field: keyof ChartChoice, label: string, options: readonly SelectOption[], placeholder?: string) => {
    const name: FieldName = `choice.${field}`;
    return (
      <FormField
        control={control}
        name={name}
        label={label}
        note={(errors.choice?.[field] ? undefined : gone[field]) ?? refusalOf(name)}
        render={({ field: { value, onBlur }, controlProps }) => (
          <OptionSelect
            {...controlProps}
            value={value ?? (options[0]?.value === ALL ? ALL : null)}
            options={options}
            placeholder={placeholder}
            onChange={(next) => onChange(name, next === ALL ? null : next)}
            onClose={onBlur}
          />
        )}
      />
    );
  };
  const named = (options: readonly { id: string; name: string }[], chosen: string | null, canRead: boolean) => [
    ...options.map(({ id, name }) => ({ value: id, label: name })),
    ...(chosen !== null && !canRead && !options.some(({ id }) => id === chosen)
      ? [{ value: chosen, label: CHART.hiddenName }]
      : []),
  ];

  return (
    <FieldSet className="min-w-0">
      <FieldLegend>{CHART_FIELDS.chart}</FieldLegend>
      {select("chart", CHART_FIELDS.which, charts.map((id) => ({ value: id, label: CHART_TITLES[id] })))}
      {takes?.category
        ? select("categoryId", CHART_FIELDS.category, named(catalog.categories, categoryId, readable.categories), CHART_FIELDS.chooseCategory)
        : null}
      {takes?.account
        ? select(
            "accountId",
            BUILDER.account,
            [{ value: ALL, label: WORDS.allAccounts }, ...named(catalog.accounts, accountId, readable.accounts)],
            BUILDER.chooseAccount,
          )
        : null}
      {takes?.months ? select("months", CHART_FIELDS.period, CHART_FIELDS.months) : null}
      {takes?.period ? select("period", CHART_FIELDS.period, CHART_FIELDS.periods) : null}
    </FieldSet>
  );
}
