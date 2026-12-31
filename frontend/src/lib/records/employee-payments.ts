import { api, dataOf } from "@/lib/api/client";
import type { components, operations } from "@/lib/api/schema";
import { formatYearMonth } from "@/lib/month";

type Schemas = components["schemas"];
type Meta = Schemas["EmployeePaymentListMeta"];
type ListParams = NonNullable<operations["finance_employee_payment_list"]["parameters"]["query"]>;

export type AdvancePart = { month: string; amount: number };

export type EmployeePayment = Schemas["EmployeePaymentData"] & {
  advance_carry?: { deductions: readonly { salary_id: string }[] } | null;
  advances_from_other_months?: readonly AdvancePart[];
};

export type EmployeePaymentPage = {
  data: EmployeePayment[];
  meta: Omit<Meta, "totals"> & { totals: Meta["totals"] & { waiting_advances?: number } };
};

export const EMPLOYEE_PAYMENTS_PER_PAGE = 100;

const MONTHS = new Intl.ListFormat("pt-BR", { type: "conjunction" });

export async function fetchEmployeePayments(query: ListParams, signal?: AbortSignal): Promise<EmployeePaymentPage> {
  return dataOf(await api.GET("/employee-payments", { params: { query }, signal }));
}

export function advanceMonthsText(parts: readonly Pick<AdvancePart, "month">[]): string {
  const months = [...new Set(parts.map((part) => part.month))].sort();
  return `do vale ${MONTHS.format(months.map((month) => `de ${formatYearMonth(month)}`))}`;
}
