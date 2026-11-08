"use client";

import { ChevronLeft, ChevronRight } from "lucide-react";
import { useId, useState, type Ref } from "react";

import { DateInput } from "@/components/shared/date-input";
import { MonthInput } from "@/components/shared/month-input";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { isYearMonth } from "@/lib/month";
import { isCalendarDate } from "@/lib/validators";

import {
  EXPENSE_PERIOD_KIND_LABELS,
  EXPENSE_PERIOD_KINDS,
  expensePeriodRange,
  isCurrentOrLater,
  periodOfKind,
  quarterLabel,
  rangeError,
  recentQuarters,
  recentYears,
  stepExpensePeriod,
  stepTargetLabel,
  type ExpensePeriod,
  type ExpensePeriodKind,
} from "../lib/expense-report";

export const PERIOD_KIND_LABEL = "Tipo de período";
export const PREVIOUS_PERIOD_LABEL = "Período anterior";
export const NEXT_PERIOD_LABEL = "Próximo período";
export const NEXT_PERIOD_UNAVAILABLE = "Próximo período (indisponível: o período atual é o último)";
export const APPLY_DATES_LABEL = "Aplicar";
const DATE_REQUIRED = "Informe a data.";

export type ReportPeriodPickerProps = {
  value: ExpensePeriod;
  today: string;
  onChange: (value: ExpensePeriod) => void;
  toError?: string | null;
  kindRef?: Ref<HTMLButtonElement>;
};

function isExpensePeriodKind(value: string): value is ExpensePeriodKind {
  return (EXPENSE_PERIOD_KINDS as readonly string[]).includes(value);
}

function DatesForm({
  value,
  onApply,
  apiError,
}: {
  value: { from: string; to: string };
  onApply: (from: string, to: string) => void;
  apiError?: string | null;
}) {
  const fromId = useId();
  const toId = useId();
  const errorId = useId();
  const [from, setFrom] = useState(value.from);
  const [to, setTo] = useState(value.to);
  const [error, setError] = useState<{ field: "from" | "to"; message: string } | null>(null);

  const apply = () => {
    if (!isCalendarDate(from)) return setError({ field: "from", message: DATE_REQUIRED });
    if (!isCalendarDate(to)) return setError({ field: "to", message: DATE_REQUIRED });
    const message = rangeError(from, to);
    if (message) return setError({ field: "to", message });
    setError(null);
    onApply(from, to);
  };

  const toMessage = error?.field === "to" ? error.message : (apiError ?? null);
  const fromMessage = error?.field === "from" ? error.message : null;

  return (
    <form
      noValidate
      className="flex flex-col gap-3 sm:flex-row sm:items-start"
      onSubmit={(event) => {
        event.preventDefault();
        apply();
      }}
    >
      <div className="flex flex-col gap-1.5">
        <Label htmlFor={fromId}>De</Label>
        <DateInput
          id={fromId}
          value={from}
          onChange={setFrom}
          aria-invalid={fromMessage ? true : undefined}
          aria-describedby={fromMessage ? `${errorId}-from` : undefined}
        />
        {fromMessage ? (
          <p id={`${errorId}-from`} className="text-sm text-destructive">
            {fromMessage}
          </p>
        ) : null}
      </div>
      <div className="flex flex-col gap-1.5">
        <Label htmlFor={toId}>Até</Label>
        <DateInput
          id={toId}
          value={to}
          onChange={setTo}
          aria-invalid={toMessage ? true : undefined}
          aria-describedby={toMessage ? `${errorId}-to` : undefined}
        />
        {toMessage ? (
          <p id={`${errorId}-to`} className="text-sm text-destructive">
            {toMessage}
          </p>
        ) : null}
      </div>
      <Button type="submit" variant="outline" className="max-md:h-11 sm:mt-6">
        {APPLY_DATES_LABEL}
      </Button>
    </form>
  );
}

export function ReportPeriodPicker({ value, today, onChange, toError, kindRef }: ReportPeriodPickerProps) {
  const unitId = useId();
  const range = expensePeriodRange(value);
  const [monthText, setMonthText] = useState<string | null>(null);

  const changeKind = (kind: string) => {
    if (!isExpensePeriodKind(kind) || kind === value.kind) return;
    onChange(periodOfKind(kind, range));
  };

  const unit = (() => {
    switch (value.kind) {
      case "mes":
        return (
          <MonthInput
            id={unitId}
            value={monthText ?? value.month}
            onChange={(next) => {
              if (isYearMonth(next)) {
                setMonthText(null);
                onChange({ kind: "mes", month: next });
              } else {
                setMonthText(next);
              }
            }}
            onBlur={() => setMonthText(null)}
          />
        );
      case "trimestre": {
        const quarters = recentQuarters(today);
        const selected = `${value.year}-${value.quarter}`;
        const options = quarters.some((q) => `${q.year}-${q.quarter}` === selected)
          ? quarters
          : [{ year: value.year, quarter: value.quarter }, ...quarters];
        return (
          <Select
            value={selected}
            onValueChange={(next) => {
              const [year, quarter] = next.split("-").map(Number);
              onChange({ kind: "trimestre", year, quarter });
            }}
          >
            <SelectTrigger id={unitId} className="w-full max-md:h-11 sm:w-56">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {options.map((q) => (
                <SelectItem key={`${q.year}-${q.quarter}`} value={`${q.year}-${q.quarter}`}>
                  {quarterLabel(q.year, q.quarter)}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        );
      }
      case "ano": {
        const years = recentYears(today);
        const options = years.includes(value.year) ? years : [value.year, ...years];
        return (
          <Select value={String(value.year)} onValueChange={(next) => onChange({ kind: "ano", year: Number(next) })}>
            <SelectTrigger id={unitId} className="w-full max-md:h-11 sm:w-40">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {options.map((year) => (
                <SelectItem key={year} value={String(year)}>
                  {year}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        );
      }
      case "datas":
        return null;
    }
  })();

  const isLast = isCurrentOrLater(value, today);
  const unitLabel = value.kind === "mes" ? "Mês" : value.kind === "trimestre" ? "Trimestre" : "Ano";

  return (
    <div className="flex flex-col gap-3 md:flex-row md:flex-wrap md:items-end">
      <div className="flex flex-col gap-1.5">
        <Select value={value.kind} onValueChange={changeKind}>
          <SelectTrigger ref={kindRef} aria-label={PERIOD_KIND_LABEL} className="w-full max-md:h-11 md:w-36">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            {EXPENSE_PERIOD_KINDS.map((kind) => (
              <SelectItem key={kind} value={kind}>
                {EXPENSE_PERIOD_KIND_LABELS[kind]}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
      </div>
      {value.kind === "datas" ? (
        <DatesForm
          key={`${value.from}:${value.to}`}
          value={{ from: value.from, to: value.to }}
          apiError={toError}
          onApply={(from, to) => onChange({ kind: "datas", from, to })}
        />
      ) : (
        <div className="flex items-end gap-2">
          <Button
            type="button"
            variant="outline"
            size="icon"
            className="max-md:size-11"
            aria-label={`${PREVIOUS_PERIOD_LABEL}: ${stepTargetLabel(value, -1)}`}
            onClick={() => onChange(stepExpensePeriod(value, -1))}
          >
            <ChevronLeft aria-hidden="true" />
          </Button>
          <div className="flex min-w-0 flex-1 flex-col gap-1.5 md:flex-none">
            <Label htmlFor={unitId} className="sr-only">
              {unitLabel}
            </Label>
            {unit}
          </div>
          <Button
            type="button"
            variant="outline"
            size="icon"
            className="max-md:size-11"
            disabled={isLast}
            aria-label={isLast ? NEXT_PERIOD_UNAVAILABLE : `${NEXT_PERIOD_LABEL}: ${stepTargetLabel(value, 1)}`}
            onClick={() => onChange(stepExpensePeriod(value, 1))}
          >
            <ChevronRight aria-hidden="true" />
          </Button>
        </div>
      )}
    </div>
  );
}
