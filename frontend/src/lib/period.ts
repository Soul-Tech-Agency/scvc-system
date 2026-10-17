import { TZDate } from "@date-fns/tz";
import { format } from "date-fns";
import { createParser, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useCallback, useMemo } from "react";

import { TIME_ZONE, formatCalendarDate, toCalendarDate } from "@/lib/formatters";
import { paginationParsers } from "@/lib/list-params";
import { isCalendarDate } from "@/lib/validators";

export const PERIOD_PRESETS = [
  "hoje",
  "ontem",
  "amanha",
  "7d",
  "30d",
  "proximos-7d",
  "proximos-30d",
  "mes",
  "mes-passado",
  "todos",
  "personalizado",
] as const;

export type PeriodPreset = (typeof PERIOD_PRESETS)[number];

export type PeriodKind = "past" | "due";

export type PeriodValue = {
  preset: PeriodPreset;
  from: string | null;
  to: string | null;
};

export type PeriodRange = { start: string | null; end: string | null };

export type PeriodApiParams = { from?: string; to?: string };

export const PERIOD_PRESET_LABELS: Record<PeriodPreset, string> = {
  hoje: "Hoje",
  ontem: "Ontem",
  amanha: "Amanhã",
  "7d": "Últimos 7 dias",
  "30d": "Últimos 30 dias",
  "proximos-7d": "Próximos 7 dias",
  "proximos-30d": "Próximos 30 dias",
  mes: "Este mês",
  "mes-passado": "Mês passado",
  todos: "Todo o período",
  personalizado: "Personalizado",
};

export const PERIOD_LABEL = "Período";
export const PERIOD_RANGE_ERROR = "A data final não pode ser antes da inicial.";

const DAY_MS = 86_400_000;
const INSTANT_FORMAT = "yyyy-MM-dd'T'HH:mm:ss.SSSxxx";

export function periodPresets(
  kind: PeriodKind,
  { allowAll = false }: { allowAll?: boolean } = {},
): PeriodPreset[] {
  if (kind === "due") {
    return ["hoje", "amanha", "proximos-7d", "proximos-30d", "mes", "todos", "personalizado"];
  }
  return [
    "hoje",
    "ontem",
    "7d",
    "30d",
    "mes",
    "mes-passado",
    ...(allowAll ? (["todos"] as const) : []),
    "personalizado",
  ];
}

function toUtcDay(date: string): number {
  const [year, month, day] = date.split("-").map(Number);
  return Date.UTC(year, month - 1, day);
}

function fromUtcDay(time: number): string {
  return new Date(time).toISOString().slice(0, 10);
}

export function addDays(date: string, days: number): string {
  return fromUtcDay(toUtcDay(date) + days * DAY_MS);
}

function startOfMonth(date: string): string {
  return `${date.slice(0, 8)}01`;
}

function endOfMonth(date: string): string {
  const [year, month] = date.split("-").map(Number);
  return fromUtcDay(Date.UTC(year, month, 0));
}

export function todayInBrasilia(now: Date = new Date()): string {
  return toCalendarDate(now);
}

export function periodRange(value: PeriodValue, today: string): PeriodRange {
  switch (value.preset) {
    case "hoje":
      return { start: today, end: today };
    case "ontem": {
      const yesterday = addDays(today, -1);
      return { start: yesterday, end: yesterday };
    }
    case "amanha": {
      const tomorrow = addDays(today, 1);
      return { start: tomorrow, end: tomorrow };
    }
    case "7d":
      return { start: addDays(today, -6), end: today };
    case "30d":
      return { start: addDays(today, -29), end: today };
    case "proximos-7d":
      return { start: today, end: addDays(today, 6) };
    case "proximos-30d":
      return { start: today, end: addDays(today, 29) };
    case "mes":
      return { start: startOfMonth(today), end: endOfMonth(today) };
    case "mes-passado": {
      const lastMonth = addDays(startOfMonth(today), -1);
      return { start: startOfMonth(lastMonth), end: lastMonth };
    }
    case "todos":
      return { start: null, end: null };
    case "personalizado":
      return { start: value.from, end: value.to };
  }
}

function instantInBrasilia(date: string, endOfDay: boolean): string {
  const [year, month, day] = date.split("-").map(Number);
  const instant = endOfDay
    ? new TZDate(year, month - 1, day, 23, 59, 59, 999, TIME_ZONE)
    : new TZDate(year, month - 1, day, 0, 0, 0, 0, TIME_ZONE);
  return format(instant, INSTANT_FORMAT);
}

export function periodApiParams(value: PeriodValue, today: string): PeriodApiParams {
  const { start, end } = periodRange(value, today);
  return {
    ...(start ? { from: instantInBrasilia(start, false) } : {}),
    ...(end ? { to: instantInBrasilia(end, true) } : {}),
  };
}

export function periodLabel(value: PeriodValue, label: string = PERIOD_LABEL): string {
  if (value.preset === "todos") {
    return `${label}: ${PERIOD_PRESET_LABELS.todos}`;
  }
  if (value.preset === "personalizado" && value.from && value.to) {
    return `${formatCalendarDate(value.from)} a ${formatCalendarDate(value.to)}`;
  }
  return PERIOD_PRESET_LABELS[value.preset];
}

export type DatePeriodParams = { from?: string; to?: string };

export function periodDateParams(value: PeriodValue, today: string): DatePeriodParams {
  const { start, end } = periodRange(value, today);
  return { ...(start ? { from: start } : {}), ...(end ? { to: end } : {}) };
}

export function isPeriodRangeValid(from: string, to: string): boolean {
  return from <= to;
}

const parseAsCalendarDate = createParser({
  parse: (value: string) => (isCalendarDate(value) ? value : null),
  serialize: (value: string) => value,
});

export type PeriodParamsOptions = {
  defaultPreset: PeriodPreset;
  kind?: PeriodKind;
  allowAll?: boolean;
};

export type PeriodParams = {
  value: PeriodValue;
  setValue: (value: PeriodValue) => void;
  apiParams: (today: string) => PeriodApiParams;
};

const periodParsers = {
  periodo: parseAsStringLiteral(PERIOD_PRESETS),
  de: parseAsCalendarDate,
  ate: parseAsCalendarDate,
  pagina: paginationParsers.pagina,
};

export function usePeriodParams({
  defaultPreset,
  kind = "past",
  allowAll = false,
}: PeriodParamsOptions): PeriodParams {
  const [params, setParams] = useQueryStates(periodParsers);

  const value = useMemo<PeriodValue>(() => {
    const allowed = periodPresets(kind, { allowAll });
    const preset = params.periodo;
    if (!preset || !allowed.includes(preset)) {
      return { preset: defaultPreset, from: null, to: null };
    }
    if (preset === "personalizado") {
      if (params.de && params.ate && isPeriodRangeValid(params.de, params.ate)) {
        return { preset, from: params.de, to: params.ate };
      }
      return { preset: defaultPreset, from: null, to: null };
    }
    return { preset, from: null, to: null };
  }, [params.periodo, params.de, params.ate, kind, allowAll, defaultPreset]);

  const setValue = useCallback(
    (next: PeriodValue) => {
      const isCustom = next.preset === "personalizado";
      void setParams({
        periodo: next.preset === defaultPreset && !isCustom ? null : next.preset,
        de: isCustom ? next.from : null,
        ate: isCustom ? next.to : null,
        pagina: null,
      });
    },
    [setParams, defaultPreset],
  );

  const apiParams = useCallback(
    (today: string) => periodApiParams(value, today),
    [value],
  );

  return { value, setValue, apiParams };
}
