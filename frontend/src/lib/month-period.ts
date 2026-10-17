import { createParser, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useCallback, useMemo } from "react";

import { paginationParsers } from "@/lib/list-params";
import { addMonths, formatYearMonth, isYearMonth, yearMonthParts } from "@/lib/month";

export const MONTH_PERIOD_PRESETS = [
  "mes",
  "mes-passado",
  "3m",
  "6m",
  "ano",
  "todos",
  "personalizado",
] as const;

export type MonthPeriodPreset = (typeof MONTH_PERIOD_PRESETS)[number];

export type MonthPeriodValue = {
  preset: MonthPeriodPreset;
  from: string | null;
  to: string | null;
};

export type MonthRange = { start: string | null; end: string | null };

export type MonthApiParams = { from_month?: string; to_month?: string };

export const MONTH_PERIOD_LABEL = "Meses";
export const MONTH_RANGE_ERROR = "O mês final não pode ser antes do inicial.";

export const MONTH_PERIOD_PRESET_LABELS: Record<MonthPeriodPreset, string> = {
  mes: "Este mês",
  "mes-passado": "Mês passado",
  "3m": "Últimos 3 meses",
  "6m": "Últimos 6 meses",
  ano: "Este ano",
  todos: "Todo o período",
  personalizado: "Personalizado",
};

export function monthPeriodPresets({ allowAll = false }: { allowAll?: boolean } = {}): MonthPeriodPreset[] {
  return MONTH_PERIOD_PRESETS.filter((preset) => preset !== "todos" || allowAll);
}

export function monthRange(value: MonthPeriodValue, currentMonth: string): MonthRange {
  switch (value.preset) {
    case "mes":
      return { start: currentMonth, end: currentMonth };
    case "mes-passado": {
      const last = addMonths(currentMonth, -1);
      return { start: last, end: last };
    }
    case "3m":
      return { start: addMonths(currentMonth, -2), end: currentMonth };
    case "6m":
      return { start: addMonths(currentMonth, -5), end: currentMonth };
    case "ano":
      return { start: `${yearMonthParts(currentMonth).year}-01`, end: currentMonth };
    case "todos":
      return { start: null, end: null };
    case "personalizado":
      return { start: value.from, end: value.to };
  }
}

export function monthApiParams(value: MonthPeriodValue, currentMonth: string): MonthApiParams {
  const { start, end } = monthRange(value, currentMonth);
  return { ...(start ? { from_month: start } : {}), ...(end ? { to_month: end } : {}) };
}

export function monthPeriodLabel(value: MonthPeriodValue, label: string = MONTH_PERIOD_LABEL): string {
  if (value.preset === "todos") return `${label}: ${MONTH_PERIOD_PRESET_LABELS.todos}`;
  if (value.preset === "personalizado" && value.from && value.to) {
    return `${formatYearMonth(value.from)} a ${formatYearMonth(value.to)}`;
  }
  return MONTH_PERIOD_PRESET_LABELS[value.preset];
}

export function isMonthRangeValid(from: string, to: string): boolean {
  return from <= to;
}

const parseAsYearMonth = createParser({
  parse: (value: string) => (isYearMonth(value) ? value : null),
  serialize: (value: string) => value,
});

const monthPeriodParsers = {
  periodo: parseAsStringLiteral(MONTH_PERIOD_PRESETS),
  mes_de: parseAsYearMonth,
  mes_ate: parseAsYearMonth,
  pagina: paginationParsers.pagina,
};

export type MonthPeriodParamsOptions = {
  defaultPreset: MonthPeriodPreset;
  allowAll?: boolean;
};

export type MonthPeriodParams = {
  value: MonthPeriodValue;
  setValue: (value: MonthPeriodValue) => void;
  apiParams: (currentMonth: string) => MonthApiParams;
};

export function useMonthPeriodParams({
  defaultPreset,
  allowAll = false,
}: MonthPeriodParamsOptions): MonthPeriodParams {
  const [params, setParams] = useQueryStates(monthPeriodParsers);

  const value = useMemo<MonthPeriodValue>(() => {
    const fallback: MonthPeriodValue = { preset: defaultPreset, from: null, to: null };
    const preset = params.periodo;
    if (!preset || !monthPeriodPresets({ allowAll }).includes(preset)) return fallback;
    if (preset !== "personalizado") return { preset, from: null, to: null };
    if (params.mes_de && params.mes_ate && isMonthRangeValid(params.mes_de, params.mes_ate)) {
      return { preset, from: params.mes_de, to: params.mes_ate };
    }
    return fallback;
  }, [params.periodo, params.mes_de, params.mes_ate, allowAll, defaultPreset]);

  const setValue = useCallback(
    (next: MonthPeriodValue) => {
      const isCustom = next.preset === "personalizado";
      void setParams({
        periodo: next.preset === defaultPreset && !isCustom ? null : next.preset,
        mes_de: isCustom ? next.from : null,
        mes_ate: isCustom ? next.to : null,
        pagina: null,
      });
    },
    [setParams, defaultPreset],
  );

  const apiParams = useCallback(
    (currentMonth: string) => monthApiParams(value, currentMonth),
    [value],
  );

  return { value, setValue, apiParams };
}
