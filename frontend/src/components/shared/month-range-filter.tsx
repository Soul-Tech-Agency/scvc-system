"use client";

import { ChevronDown } from "lucide-react";
import { useId, useRef, useState, type KeyboardEvent } from "react";

import { useFilterOnPaper, useInsideFilterSheet } from "@/components/shared/filter-bar";
import { FieldErrorMessage } from "@/components/shared/form-field";
import { MonthInput } from "@/components/shared/month-input";
import {
  APPLY_PERIOD_LABEL,
  FROM_LABEL,
  PERIOD_DESCRIPTION,
  PresetList,
  TO_LABEL,
} from "@/components/shared/period-filter";
import { Button } from "@/components/ui/button";
import { Field, FieldLabel } from "@/components/ui/field";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetHeader,
  SheetTitle,
  SheetTrigger,
} from "@/components/ui/sheet";
import { MONTH_MESSAGES, currentMonthInBrasilia, formatYearMonth, isYearMonth } from "@/lib/month";
import {
  MONTH_PERIOD_LABEL,
  MONTH_PERIOD_PRESET_LABELS,
  MONTH_RANGE_ERROR,
  isMonthRangeValid,
  monthPeriodLabel,
  monthPeriodPresets,
  monthRange,
  type MonthPeriodPreset,
  type MonthPeriodValue,
} from "@/lib/month-period";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

export type MonthRangeFilterProps = {
  value: MonthPeriodValue;
  onChange: (value: MonthPeriodValue) => void;
  allowAll?: boolean;
  label?: string;
  description?: string;
  active?: boolean;
  className?: string;
};

type RangeErrors = { from?: string; to?: string };

function monthError(value: string): string | undefined {
  if (value === "") return MONTH_MESSAGES.required;
  return isYearMonth(value) ? undefined : MONTH_MESSAGES.invalid;
}

export function MonthRangeFilter({
  value,
  onChange,
  allowAll = false,
  label = MONTH_PERIOD_LABEL,
  description,
  active,
  className,
}: MonthRangeFilterProps) {
  const fromId = useId();
  const toId = useId();
  const descriptionId = useId();
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const insideSheet = useInsideFilterSheet();
  const listRef = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const [custom, setCustom] = useState(false);
  const [focusFrom, setFocusFrom] = useState(false);
  const [from, setFrom] = useState("");
  const [to, setTo] = useState("");
  const [errors, setErrors] = useState<RangeErrors>({});
  const presets = monthPeriodPresets({ allowAll });
  const { start, end } = monthRange(value, currentMonthInBrasilia());
  useFilterOnPaper(label, start && end ? `${formatYearMonth(start)} a ${formatYearMonth(end)}` : null);

  const changeOpen = (next: boolean) => {
    if (next) {
      setCustom(value.preset === "personalizado");
      setFocusFrom(false);
      setFrom(value.from ?? "");
      setTo(value.to ?? "");
      setErrors({});
    }
    setOpen(next);
  };

  const focusSelected = (event: Event) => {
    event.preventDefault();
    listRef.current?.querySelector<HTMLElement>('[aria-checked="true"]')?.focus();
  };

  const choose = (preset: MonthPeriodPreset) => {
    if (!open) return;
    if (preset === "personalizado") {
      setCustom(true);
      setFocusFrom(true);
      return;
    }
    onChange({ preset, from: null, to: null });
    setOpen(false);
  };

  const apply = () => {
    if (!open) return;
    const next: RangeErrors = { from: monthError(from), to: monthError(to) };
    if (!next.from && !next.to && !isMonthRangeValid(from, to)) next.to = MONTH_RANGE_ERROR;
    setErrors(next);
    if (next.from || next.to) return;
    onChange({ preset: "personalizado", from, to });
    setOpen(false);
  };

  const applyOnEnter = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key !== "Enter" || !(event.target instanceof HTMLInputElement)) return;
    event.preventDefault();
    apply();
  };

  const isAll = value.preset === "todos";
  const trigger = (
    <Button
      type="button"
      variant="outline"
      data-active={active ?? !isAll}
      className={cn(
        "h-11 w-full justify-between border-input bg-transparent px-3 font-normal shadow-none md:h-10 dark:bg-input/30 md:w-auto",
        className,
      )}
    >
      {isAll ? null : (
        <>
          <span className="sr-only">{label}:</span>{" "}
        </>
      )}
      <span className="truncate tabular-nums">{monthPeriodLabel(value, label)}</span>
      <ChevronDown aria-hidden="true" data-icon="inline-end" className="text-muted-foreground" />
    </Button>
  );

  const content = (
    <div className="flex flex-col gap-4">
      {description ? (
        <p id={descriptionId} className="px-2 pt-1 text-sm text-muted-foreground">
          {description}
        </p>
      ) : null}
      <PresetList
        presets={presets}
        labels={MONTH_PERIOD_PRESET_LABELS}
        selected={custom ? "personalizado" : value.preset}
        onChoose={choose}
        listRef={listRef}
        label={label}
        describedBy={description ? descriptionId : undefined}
      />
      {custom ? (
        <div className="flex flex-col gap-4" onKeyDown={applyOnEnter}>
          <Field data-invalid={errors.from ? true : undefined}>
            <FieldLabel htmlFor={fromId}>{FROM_LABEL}</FieldLabel>
            <MonthInput
              id={fromId}
              value={from}
              onChange={setFrom}
              autoFocus={focusFrom}
              aria-invalid={errors.from ? true : undefined}
              aria-describedby={errors.from ? `${fromId}-error` : undefined}
            />
            {errors.from ? <FieldErrorMessage id={`${fromId}-error`} message={errors.from} /> : null}
          </Field>
          <Field data-invalid={errors.to ? true : undefined}>
            <FieldLabel htmlFor={toId}>{TO_LABEL}</FieldLabel>
            <MonthInput
              id={toId}
              value={to}
              onChange={setTo}
              aria-invalid={errors.to ? true : undefined}
              aria-describedby={errors.to ? `${toId}-error` : undefined}
            />
            {errors.to ? <FieldErrorMessage id={`${toId}-error`} message={errors.to} /> : null}
          </Field>
          <Button type="button" onClick={apply}>
            {APPLY_PERIOD_LABEL}
          </Button>
        </div>
      ) : null}
    </div>
  );

  if (!isDesktop && !insideSheet) {
    return (
      <Sheet open={open} onOpenChange={changeOpen}>
        <SheetTrigger asChild>{trigger}</SheetTrigger>
        <SheetContent side="bottom" onOpenAutoFocus={focusSelected} className="max-h-svh overflow-y-auto">
          <SheetHeader>
            <SheetTitle>{label}</SheetTitle>
            <SheetDescription className="sr-only">{PERIOD_DESCRIPTION}</SheetDescription>
          </SheetHeader>
          <div className="px-4 pb-4">{content}</div>
        </SheetContent>
      </Sheet>
    );
  }

  return (
    <Popover open={open} onOpenChange={changeOpen}>
      <PopoverTrigger asChild>{trigger}</PopoverTrigger>
      <PopoverContent
        aria-label={label}
        align="start"
        collisionPadding={8}
        className="max-h-(--radix-popover-content-available-height) w-72 overflow-y-auto p-2"
        onOpenAutoFocus={focusSelected}
      >
        {content}
      </PopoverContent>
    </Popover>
  );
}
