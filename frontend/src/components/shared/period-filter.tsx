"use client";

import { Check, ChevronDown } from "lucide-react";
import { useId, useRef, useState, type KeyboardEvent, type RefObject } from "react";

import { DateInput } from "@/components/shared/date-input";
import { useFilterOnPaper, useInsideFilterSheet } from "@/components/shared/filter-bar";
import { FieldErrorMessage } from "@/components/shared/form-field";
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
import { DATE_MESSAGES } from "@/lib/form-schemas";
import { formatCalendarPeriod } from "@/lib/formatters";
import {
  PERIOD_LABEL,
  PERIOD_PRESET_LABELS,
  PERIOD_RANGE_ERROR,
  isPeriodRangeValid,
  periodLabel,
  periodPresets,
  periodRange,
  todayInBrasilia,
  type PeriodKind,
  type PeriodPreset,
  type PeriodValue,
} from "@/lib/period";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";
import { isCalendarDate } from "@/lib/validators";

export const FROM_LABEL = "De";
export const TO_LABEL = "Até";
export const APPLY_PERIOD_LABEL = "Aplicar";
export const PERIOD_DESCRIPTION = "Escolha o período da lista.";

export type PeriodFilterProps = {
  value: PeriodValue;
  onChange: (value: PeriodValue) => void;
  kind?: PeriodKind;
  allowAll?: boolean;
  label?: string;
  description?: string;
  active?: boolean;
  error?: string;
  errorField?: "from" | "to";
  className?: string;
};

type RangeErrors = { from?: string; to?: string };

function dateError(value: string): string | undefined {
  if (value === "") return DATE_MESSAGES.required;
  return isCalendarDate(value) ? undefined : DATE_MESSAGES.invalid;
}

export function PresetList<P extends string>({
  presets,
  labels,
  selected,
  onChoose,
  listRef,
  label,
  describedBy,
}: {
  presets: readonly P[];
  labels: Readonly<Record<P, string>>;
  selected: P;
  onChoose: (preset: P) => void;
  listRef: RefObject<HTMLDivElement | null>;
  label: string;
  describedBy?: string;
}) {
  const selectedIndex = Math.max(presets.indexOf(selected), 0);
  const [active, setActive] = useState(selectedIndex);
  const options = useRef<(HTMLDivElement | null)[]>([]);

  const move = (index: number) => {
    const next = (index + presets.length) % presets.length;
    setActive(next);
    options.current[next]?.focus();
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLDivElement>, index: number) => {
    switch (event.key) {
      case "ArrowDown":
        event.preventDefault();
        move(index + 1);
        break;
      case "ArrowUp":
        event.preventDefault();
        move(index - 1);
        break;
      case "Home":
        event.preventDefault();
        move(0);
        break;
      case "End":
        event.preventDefault();
        move(presets.length - 1);
        break;
      case "Enter":
      case " ":
        event.preventDefault();
        onChoose(presets[index]);
        break;
    }
  };

  return (
    <div
      ref={listRef}
      role="radiogroup"
      aria-label={label}
      aria-describedby={describedBy}
      className="flex flex-col gap-0.5"
    >
      {presets.map((preset, index) => {
        const isSelected = preset === selected;
        return (
          <div
            key={preset}
            ref={(node) => {
              options.current[index] = node;
            }}
            role="radio"
            aria-checked={isSelected}
            tabIndex={index === active ? 0 : -1}
            onFocus={() => setActive(index)}
            onClick={() => onChoose(preset)}
            onKeyDown={(event) => handleKeyDown(event, index)}
            className={cn(
              "flex cursor-default items-center gap-2 rounded-md px-2 py-1.5 text-sm outline-none select-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring max-md:min-h-11",
              isSelected && "font-medium",
            )}
          >
            <Check
              aria-hidden="true"
              className={cn("size-4 shrink-0", !isSelected && "invisible")}
            />
            {labels[preset]}
          </div>
        );
      })}
    </div>
  );
}

export function PeriodFilter({
  value,
  onChange,
  kind = "past",
  allowAll = false,
  label = PERIOD_LABEL,
  description,
  active,
  error,
  errorField = "to",
  className,
}: PeriodFilterProps) {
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
  const presets = periodPresets(kind, { allowAll });
  const { start, end } = periodRange(value, todayInBrasilia());
  useFilterOnPaper(label, start && end ? formatCalendarPeriod(start, end) : null);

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

  const choose = (preset: PeriodPreset) => {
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
    const next: RangeErrors = { from: dateError(from), to: dateError(to) };
    if (!next.from && !next.to && !isPeriodRangeValid(from, to)) {
      next.to = PERIOD_RANGE_ERROR;
    }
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

  const fromApiError = errorField === "from" ? error : undefined;
  const toApiError = errorField === "to" ? error : undefined;
  const isAll = value.preset === "todos";
  const trigger = (
    <Button
      type="button"
      variant="outline"
      aria-invalid={error ? true : undefined}
      aria-describedby={error ? `${toId}-api-error` : undefined}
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
      <span className="truncate tabular-nums">{periodLabel(value, label)}</span>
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
        labels={PERIOD_PRESET_LABELS}
        selected={custom ? "personalizado" : value.preset}
        onChoose={choose}
        listRef={listRef}
        label={label}
        describedBy={description ? descriptionId : undefined}
      />
      {custom ? (
        <div className="flex flex-col gap-4" onKeyDown={applyOnEnter}>
          <Field data-invalid={errors.from || fromApiError ? true : undefined}>
            <FieldLabel htmlFor={fromId}>{FROM_LABEL}</FieldLabel>
            <DateInput
              id={fromId}
              value={from}
              onChange={setFrom}
              autoFocus={focusFrom}
              aria-invalid={errors.from || fromApiError ? true : undefined}
              aria-describedby={errors.from || fromApiError ? `${fromId}-error` : undefined}
            />
            {errors.from || fromApiError ? (
              <FieldErrorMessage id={`${fromId}-error`} message={errors.from ?? fromApiError} />
            ) : null}
          </Field>
          <Field data-invalid={errors.to || toApiError ? true : undefined}>
            <FieldLabel htmlFor={toId}>{TO_LABEL}</FieldLabel>
            <DateInput
              id={toId}
              value={to}
              onChange={setTo}
              aria-invalid={errors.to || toApiError ? true : undefined}
              aria-describedby={errors.to || toApiError ? `${toId}-error` : undefined}
            />
            {errors.to || toApiError ? <FieldErrorMessage id={`${toId}-error`} message={errors.to ?? toApiError} /> : null}
          </Field>
          <Button type="button" onClick={apply}>
            {APPLY_PERIOD_LABEL}
          </Button>
        </div>
      ) : null}
    </div>
  );

  const apiError = error ? <FieldErrorMessage id={`${toId}-api-error`} message={error} /> : null;

  if (!isDesktop && !insideSheet) {
    return (
      <Sheet open={open} onOpenChange={changeOpen}>
        <SheetTrigger asChild>{trigger}</SheetTrigger>
        <SheetContent
          side="bottom"
          onOpenAutoFocus={focusSelected}
          className="max-h-svh overflow-y-auto"
        >
          <SheetHeader>
            <SheetTitle>{label}</SheetTitle>
            <SheetDescription className="sr-only">{PERIOD_DESCRIPTION}</SheetDescription>
          </SheetHeader>
          <div className="px-4 pb-4">{content}</div>
        </SheetContent>
        {apiError}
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
      {apiError}
    </Popover>
  );
}
