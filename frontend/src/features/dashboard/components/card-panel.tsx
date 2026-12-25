"use client";

import { X } from "lucide-react";
import { useState } from "react";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

import type { Card, Catalog } from "../api/types";
import { filterProblem, titleProblem } from "../lib/gallery";
import { isMetric } from "../lib/leaves";
import { CARD_MENU, EDIT_GRID, EDITOR, FORMATS } from "../lib/texts";
import { suggestedTitle } from "../lib/title";
import type { Readable } from "../lib/validation";
import { BuilderField, OptionSelect } from "./builder-field";
import { FigureFilters } from "./formula-bar/figure-filters";

const LINE_BREAKS = /[\r\n]+/g;

export function CardPanel({
  card,
  catalog,
  readable,
  refusal,
  isChecked,
  disabled,
  onChange,
  onRemove,
  onClose,
}: {
  card: Card;
  catalog: Catalog;
  readable: Readable;
  refusal: string | null;
  isChecked: boolean;
  disabled: boolean;
  onChange: (card: Card) => void;
  onRemove?: () => void;
  onClose: () => void;
}) {
  const { formula } = card;
  const [isTitleLeft, setIsTitleLeft] = useState(false);
  const [isFilterLeft, setIsFilterLeft] = useState(() => filterProblem(card, catalog, readable) !== null);

  return (
    <fieldset disabled={disabled} className="flex min-w-0 flex-col gap-4">
      <div className="flex items-start justify-between gap-2">
        <h3 className="min-w-0 font-medium wrap-anywhere">{EDIT_GRID.details}</h3>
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
      {isMetric(formula) ? (
        <div className="*:grid-cols-1!" onBlur={() => setIsFilterLeft(true)} onFocus={() => setIsFilterLeft(false)}>
          <FigureFilters
            leaf={formula}
            alone
            isSettled={isFilterLeft || isChecked}
            catalog={catalog}
            readable={readable}
            onChange={(next) => {
              const isSuggested = card.title === suggestedTitle(formula, catalog);
              onChange({ ...card, formula: next, title: isSuggested ? suggestedTitle(next, catalog) : card.title });
            }}
          />
        </div>
      ) : null}
      <BuilderField
        label={EDITOR.format}
        error={refusal ?? undefined}
        help={card.format === "percent" ? EDITOR.percentHelp : undefined}
      >
        {(control) => (
          <OptionSelect
            {...control}
            value={card.format}
            options={FORMATS}
            onChange={(format) => onChange({ ...card, format: format as Card["format"] })}
          />
        )}
      </BuilderField>
      {onRemove ? (
        <Button type="button" variant="outline" className="max-md:h-11" onClick={onRemove}>
          {CARD_MENU.remove}
        </Button>
      ) : null}
    </fieldset>
  );
}
