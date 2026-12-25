import { useMemo } from "react";

import { useCan } from "@/lib/account/active-company-context";

import type { ReadableChoices } from "./chart-choice";

export function useReadable(): ReadableChoices {
  const accounts = useCan("account:read");
  const products = useCan("product:read");
  const harvests = useCan("harvest:read");
  const readsCategories = useCan("category:read");
  const readsPayrollSummary = useCan("payroll_summary:read");
  const readsPayroll = useCan("payroll:read");
  const categories = readsCategories && (readsPayrollSummary || readsPayroll);
  return useMemo(() => ({ accounts, products, harvests, categories }), [accounts, products, harvests, categories]);
}
