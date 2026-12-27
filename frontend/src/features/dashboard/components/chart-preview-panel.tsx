"use client";

import { ArrowLeft, Plus } from "lucide-react";
import { useId, useState, type MouseEvent } from "react";

import { Button } from "@/components/ui/button";
import { errorMessage, isApiError } from "@/lib/api/api-error";

import type { ChartId } from "../api/chart-types";
import { isBusy, useChartPreview } from "../api/dashboard";
import type { Catalog } from "../api/types";
import { chartDefaults, choiceFields, choiceToReady, grainProducts, type ChartChoice } from "../lib/chart-choice";
import { newChart, type GalleryItem } from "../lib/gallery";
import { BUILDER, CHART_FIELDS, CHART_LINES, CHART_TITLES, EDIT_GRID, FULL_PANEL } from "../lib/texts";
import { BuilderField, OptionSelect } from "./builder-field";
import { ChartPreview } from "./card-preview";

const PREVIEW_ID = "previa";

function keepFocus(event: MouseEvent) {
  if (event.target instanceof Element && event.target.closest('[data-slot="button"]')) event.preventDefault();
}

function fieldOf(chart: ChartId, catalog: Catalog) {
  const { product, category } = choiceFields(chart);
  const title = CHART_TITLES[chart];
  if (product) {
    return {
      name: "productId",
      label: BUILDER.product,
      placeholder: BUILDER.chooseProduct,
      records: grainProducts(catalog),
      missing: EDIT_GRID.missingProduct(title),
    } as const;
  }
  if (!category) return null;
  return {
    name: "categoryId",
    label: CHART_FIELDS.category,
    placeholder: CHART_FIELDS.chooseCategory,
    records: catalog.categories,
    missing: EDIT_GRID.missingCategory(title),
  } as const;
}

export function ChartPreviewPanel({
  chart,
  titleId,
  catalog,
  isFull,
  disabled,
  onAdd,
  onBack,
}: {
  chart: ChartId;
  titleId: string;
  catalog: Catalog;
  isFull: boolean;
  disabled: boolean;
  onAdd: (card: GalleryItem["card"]) => void;
  onBack: () => void;
}) {
  const [choice, setChoice] = useState<ChartChoice>(() => ({
    ...chartDefaults(chart, catalog),
    productId: null,
    categoryId: null,
  }));
  const [isChecked, setIsChecked] = useState(false);
  const ownId = useId();
  const [fieldId, lineId, reasonId] = [`${ownId}-field`, `${ownId}-line`, `${ownId}-reason`];
  const field = fieldOf(chart, catalog);
  const ready = choiceToReady(choice);
  const preview = useChartPreview(ready);
  const error = preview.isFetching ? null : preview.error;
  const refusal = isApiError(error) && error.status === 422 ? errorMessage(error) : null;
  const unfixable = field ? null : refusal;
  const reason = isFull ? FULL_PANEL : unfixable;
  const failure = isBusy(error) ? "busy" : "failed";

  const add = () => {
    if (reason) return;
    if (ready && !refusal) {
      onAdd((cardId) => newChart(choice, catalog, cardId));
      return;
    }
    setIsChecked(true);
    document.getElementById(fieldId)?.focus();
  };

  return (
    <div
      role="group"
      aria-labelledby={titleId}
      data-chart-preview=""
      className="relative flex min-w-0 flex-col gap-4 max-lg:**:data-[slot=button]:min-h-11 max-lg:**:data-[slot=select-trigger]:min-h-11"
      onMouseDown={keepFocus}
      onKeyDown={(event) => {
        if (event.key !== "Escape" || event.defaultPrevented) return;
        if (!event.currentTarget.contains(event.target as Node)) return;
        event.preventDefault();
        onBack();
      }}
    >
      <Button
        type="button"
        variant="ghost"
        size="sm"
        className="-ml-2 self-start max-lg:h-11"
        onClick={onBack}
      >
        <ArrowLeft aria-hidden="true" />
        {EDIT_GRID.back}
      </Button>
      <div className="flex flex-col gap-1">
        <h3
          id={titleId}
          tabIndex={-1}
          aria-describedby={lineId}
          className="rounded-sm font-medium wrap-anywhere outline-none focus-visible:ring-2 focus-visible:ring-ring"
        >
          {CHART_TITLES[chart]}
        </h3>
        <p id={lineId} className="text-sm text-muted-foreground">
          {CHART_LINES[chart]}
        </p>
      </div>
      {field ? (
        <BuilderField id={fieldId} label={field.label} error={(isChecked && !ready ? field.missing : refusal) ?? undefined}>
          {(control) => (
            <OptionSelect
              {...control}
              value={choice[field.name]}
              options={field.records.map(({ id, name }) => ({ value: id, label: name }))}
              placeholder={field.placeholder}
              onChange={(id) => setChoice({ ...choice, [field.name]: id })}
            />
          )}
        </BuilderField>
      ) : null}
      {unfixable ? null : (
        <ChartPreview
          bare
          card={ready && newChart(choice, catalog, PREVIEW_ID)}
          value={preview.data?.data}
          catalog={catalog}
          updating={preview.isFetching}
          problem={error && (refusal ? "refused" : failure)}
          onRetry={() => void preview.refetch()}
          className="min-w-0 lg:**:data-card-fill:min-h-60"
        />
      )}
      {reason ? (
        <p id={reasonId} role={isFull ? undefined : "alert"} className="text-sm text-muted-foreground">
          {reason}
        </p>
      ) : null}
      <div data-bottom-actions className="sticky bottom-0 z-10 -mx-4 border-t bg-card p-4">
        <Button
          type="button"
          className="w-full aria-disabled:cursor-not-allowed aria-disabled:opacity-50"
          disabled={disabled}
          aria-disabled={reason !== null || undefined}
          aria-describedby={reason ? reasonId : titleId}
          onClick={add}
        >
          <Plus aria-hidden="true" />
          {EDIT_GRID.add}
        </Button>
      </div>
    </div>
  );
}
