import { server } from "@/test/msw/server";
import { http } from "@/test/msw/http";
import type { components } from "@/lib/api/schema";
import type { EmployeePayment } from "@/lib/records/employee-payments";

import type { SalaryLaunch, SalaryStop } from "../api/salary";

type PreviousMonth = components["schemas"]["PreviousMonthData"];
type SalaryPreviewMonth = components["schemas"]["PreviewMonthData"];

export const SALARY_CATEGORY = "01960000-0000-7000-8000-00000000ca01";

export function aLaunch(overrides: Partial<SalaryLaunch> = {}): SalaryLaunch {
  return {
    id: "launch-1",
    due_month: "2026-10",
    reference_month: "2026-09",
    attempts: 1,
    category_id: "01960000-0000-7000-8000-00000000ca01",
    amount: 250000,
    pending_amount: null,
    due_on: "2026-10-07",
    status: "launched",
    failure_code: null,
    failure_message: null,
    cancel_reason: null,
    employee_payment_id: "payment-1",
    payment_status: "registered",
    title_id: "title-1",
    title_status: "open",
    open_amount: 250000,
    title_next_due_on: "2026-10-07",
    title_overdue: false,
    created_at: "2026-10-01T03:05:00Z",
    ...overrides,
  };
}

export function serveEmployeePayments(payments: EmployeePayment[], waiting_advances = 0) {
  const queries: URLSearchParams[] = [];
  const totals = { amount: 0, waiting_advances };
  server.use(
    http.get("/employee-payments", ({ request, response }) => {
      queries.push(new URL(request.url).searchParams);
      return response(200).json({ data: payments, meta: { page: 1, per_page: 100, total: payments.length, totals } });
    }),
  );
  return queries;
}

export function serveSalaryLaunches(launches: SalaryLaunch[], stops: SalaryStop[] = []) {
  serveEmployeePayments([]);
  server.use(
    http.get("/employees/{id}/salary-launches", ({ response }) =>
      response(200).json({ data: launches, stops, meta: { page: 1, per_page: 12, total: launches.length } }),
    ),
  );
}

export function serveSalaryPreview(
  months: SalaryPreviewMonth[],
  queries: URLSearchParams[] = [],
  paidReferenceMonth: string | null = null,
  previousMonth: PreviousMonth | null = null,
  alreadyInFinance: string[] = [],
) {
  server.use(
    http.get("/employees/salary-preview", ({ request, response }) => {
      queries.push(new URL(request.url).searchParams);
      return response(200).json({
        data: {
          today: "2026-10-16",
          months,
          already_in_finance: alreadyInFinance,
          paid_reference_month: paidReferenceMonth,
          previous_month: previousMonth,
        },
      });
    }),
  );
  return queries;
}
