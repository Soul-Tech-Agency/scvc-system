import { parseAsString, useQueryStates } from "nuqs";
import { useEffect, useMemo } from "react";

import {
  defaultExpensePeriod,
  expensePeriodParams,
  parseExpensePeriod,
  type ExpensePeriod,
} from "./expense-report";

const periodParsers = {
  periodo: parseAsString,
  mes: parseAsString,
  trimestre: parseAsString,
  ano: parseAsString,
  de: parseAsString,
  ate: parseAsString,
};

export function useExpensePeriod(today: string): {
  period: ExpensePeriod;
  setPeriod: (next: ExpensePeriod) => void;
} {
  const [params, setParams] = useQueryStates(periodParsers, { history: "replace" });
  const parsed = useMemo(() => parseExpensePeriod(params), [params]);

  useEffect(() => {
    if (parsed === null) void setParams(expensePeriodParams(defaultExpensePeriod(today)));
  }, [parsed, setParams, today]);

  return {
    period: parsed ?? defaultExpensePeriod(today),
    setPeriod: (next) => void setParams(expensePeriodParams(next), { history: "push" }),
  };
}
