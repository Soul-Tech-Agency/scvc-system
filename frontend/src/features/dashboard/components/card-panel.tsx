"use client";

import { X } from "lucide-react";
import { useState } from "react";
import { useForm } from "react-hook-form";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

import type { ChartCard, ReadyChart } from "../api/chart-types";
import type { Card, Catalog, LayoutCard } from "../api/types";
import {
  chartDefaults,
  choiceToReady,
  drawableCharts,
  readyToChoice,
  suggestedChartTitle,
  withHarvestOfChoice,
  type ChartChoice,
  type ReadableChoices,
} from "../lib/chart-choice";
import { cardToForm, type CardForm } from "../lib/form-values";
import { filterProblem, titleProblem } from "../lib/gallery";
import { isMetric } from "../lib/leaves";
import { CARD_MENU, EDIT_GRID, EDITOR, FORMATS } from "../lib/texts";
import { suggestedTitle } from "../lib/title";
import type { ChartRefusal } from "../lib/use-chart-queue";
import { BuilderField, OptionSelect } from "./builder-field";
import { ChartFields, type FieldName } from "./chart-fields";
import { FigureFilters } from "./formula-bar/figure-filters";

const LINE_BREAKS = /[\r\n]+/g;

function ChartOptions({
  card,
  catalog,
  readable,
  refusal,
  before,
  onChange,
}: {
  card: ChartCard;
  catalog: Catalog;
  readable: ReadableChoices;
  refusal: ChartRefusal | null;
  before?: LayoutCard;
  onChange: (card: ChartCard) => void;
}) {
  const choice = readyToChoice(card);
  const { control } = useForm<CardForm>({ values: cardToForm(card) });
  const modelBefore = ({ chart }: ReadyChart) =>
    before?.kind === "chart" && before.ready.chart === chart ? before.model : undefined;
  const change = (name: FieldName, value: string | null) => {
    const field = name.slice("choice.".length) as keyof ChartChoice;
    let next: ChartChoice = { ...choice, [field]: value };
    if (field === "chart" && next.chart) next = chartDefaults(next.chart, catalog, next);
    if (field === "productId" || field === "crop") next = withHarvestOfChoice(next, catalog);
    const ready = choiceToReady(next);
    if (!ready) return;
    const isSuggested = card.title === suggestedChartTitle(choice, catalog);
    onChange({
      ...card,
      ready,
      title: isSuggested ? suggestedChartTitle(next, catalog) : card.title,
      model: field === "chart" ? modelBefore(ready) : card.model,
    });
  };
  return (
    <ChartFields
      control={control}
      choice={choice}
      catalog={catalog}
      readable={readable}
      available={drawableCharts(catalog)}
      refusalOf={(name) => (refusal?.name === name ? refusal.message : undefined)}
      onChange={change}
    />
  );
}

export function CardPanel({
  card,
  catalog,
  readable,
  refusal,
  before,
  isChecked,
  disabled,
  onChange,
  onRemove,
  onClose,
}: {
  card: Card | ChartCard;
  catalog: Catalog;
  readable: ReadableChoices;
  refusal: ChartRefusal | null;
  before?: LayoutCard;
  isChecked: boolean;
  disabled: boolean;
  onChange: (card: Card | ChartCard) => void;
  onRemove?: () => void;
  onClose: () => void;
}) {
  const number = card.kind === "number" ? card : null;
  const formula = number?.formula;
  const [isTitleLeft, setIsTitleLeft] = useState(false);
  const [isFilterLeft, setIsFilterLeft] = useState(() => number !== null && filterProblem(number, catalog, readable) !== null);

  return (
    <fieldset disabled={disabled} className="flex min-w-0 flex-col gap-4">
      <div className="flex items-start justify-between gap-2">
        <h3 className="min-w-0 font-medium wrap-anywhere">{number ? EDIT_GRID.details : EDIT_GRID.chartDetails}</h3>
        <Button
          type="button"
          variant="ghost"
          size="icon-sm"
          className="max-md:size-11"
          aria-label={EDIT_GRID.close}
          onClick={onClose}
        >
          <X aria-hidden="true" />
        </Button>
      </div>
      <BuilderField label={EDITOR.title} error={isTitleLeft || isChecked ? (titleProblem(card) ?? undefined) : undefined}>
        {(control) => (
          <Input
            {...control}
            value={card.title}
            autoComplete="off"
            onBlur={() => setIsTitleLeft(true)}
            onChange={(event) => onChange({ ...card, title: event.target.value.replace(LINE_BREAKS, " ") })}
          />
        )}
      </BuilderField>
      {card.kind === "chart" ? (
        <ChartOptions card={card} catalog={catalog} readable={readable} refusal={refusal} before={before} onChange={onChange} />
      ) : null}
      {number && formula && isMetric(formula) ? (
        <div className="*:grid-cols-1!" onBlur={() => setIsFilterLeft(true)} onFocus={() => setIsFilterLeft(false)}>
          <FigureFilters
            leaf={formula}
            alone
            isSettled={isFilterLeft || isChecked}
            catalog={catalog}
            readable={readable}
            onChange={(next) => {
              const isSuggested = card.title === suggestedTitle(formula, catalog);
              onChange({ ...number, formula: next, title: isSuggested ? suggestedTitle(next, catalog) : card.title });
            }}
          />
        </div>
      ) : null}
      {number ? (
        <BuilderField
          label={EDITOR.format}
          error={refusal?.message}
          help={number.format === "percent" ? EDITOR.percentHelp : undefined}
        >
          {(control) => (
            <OptionSelect
              {...control}
              value={number.format}
              options={FORMATS}
              onChange={(format) => onChange({ ...number, format: format as Card["format"] })}
            />
          )}
        </BuilderField>
      ) : null}
      {onRemove ? (
        <Button type="button" variant="outline" className="max-md:h-11" onClick={onRemove}>
          {CARD_MENU.remove}
        </Button>
      ) : null}
    </fieldset>
  );
}
