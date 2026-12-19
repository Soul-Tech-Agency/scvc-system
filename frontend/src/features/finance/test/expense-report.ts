import type { components } from "@/lib/api/schema";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { Served } from "./helpers";

type ExpenseReportData = components["schemas"]["ExpenseReportData"];
type ExpenseCategoryData = components["schemas"]["ExpenseCategoryData"];
type ExpenseAmountsData = components["schemas"]["ExpenseAmountsData"];

export const ENERGY_ID = "01960000-0000-7000-8000-0000000007a1";
export const FREIGHT_ID = "01960000-0000-7000-8000-0000000007a2";
export const OLD_ID = "01960000-0000-7000-8000-0000000007a3";
export const COPEL_ID = "01960000-0000-7000-8000-0000000007b1";

export function anExpenseCategory(overrides: Partial<ExpenseCategoryData> = {}): ExpenseCategoryData {
  return {
    category_id: ENERGY_ID,
    category_name: "Energia",
    removed: false,
    paid: 4_188_000,
    due: 4_400_000,
    previous_paid: 3_200_000,
    year_before_paid: 4_308_000,
    offset_paid: 0,
    ...overrides,
  };
}

export function sumOf(lines: readonly ExpenseAmountsData[] | readonly ExpenseCategoryData[]): ExpenseAmountsData {
  return lines.reduce<ExpenseAmountsData>(
    (sum, line) => ({
      paid: sum.paid + line.paid,
      due: sum.due + line.due,
      previous_paid: sum.previous_paid + line.previous_paid,
      year_before_paid: sum.year_before_paid + line.year_before_paid,
      offset_paid: sum.offset_paid + line.offset_paid,
    }),
    { paid: 0, due: 0, previous_paid: 0, year_before_paid: 0, offset_paid: 0 },
  );
}

export function anExpenseReport(overrides: Partial<ExpenseReportData> = {}): ExpenseReportData {
  const categories = overrides.categories ?? [
    anExpenseCategory(),
    anExpenseCategory({
      category_id: FREIGHT_ID,
      category_name: "Frete",
      paid: 2_830_000,
      due: 2_830_000,
      previous_paid: 2_830_000,
      year_before_paid: 0,
      offset_paid: 120_000,
    }),
  ];
  const personnel =
    overrides.personnel === undefined
      ? { paid: 6_240_000, due: 6_240_000, previous_paid: 6_030_000, year_before_paid: 5_840_000, offset_paid: 0 }
      : overrides.personnel;
  return {
    period: { from: "2026-10-01", to: "2026-10-31" },
    previous: { from: "2026-09-01", to: "2026-09-30" },
    year_before: { from: "2025-10-01", to: "2025-10-31" },
    compared_until: null,
    outside: { grain_purchase: null, withheld_taxes: null },
    suppliers: {
      top: [{ payee_id: COPEL_ID, payee_name: "Copel", paid: 4_188_000, previous_paid: 3_200_000 }],
      none: { paid: 320_000, previous_paid: 0 },
      others: { count: 23, paid: 3_041_050, previous_paid: 3_143_050 },
    },
    forgiven: null,
    ...overrides,
    categories,
    personnel,
    total: overrides.total ?? sumOf(personnel ? [...categories, personnel] : categories),
  };
}

export function serveExpenseReport(report: ExpenseReportData = anExpenseReport()): Served {
  const record: Served = { queries: [], bodies: [] };
  server.use(
    http.get("/finance/reports/expenses", ({ request, response }) => {
      record.queries.push(new URL(request.url).searchParams);
      return response(200).json({ data: report });
    }),
  );
  return record;
}
