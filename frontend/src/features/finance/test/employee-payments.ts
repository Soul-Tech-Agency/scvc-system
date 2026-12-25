import type { components } from "@/lib/api/schema";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { EXPENSE_ID, TITLE_ID } from "./factories";
import type { Served } from "./helpers";

type EmployeePaymentData = components["schemas"]["EmployeePaymentData"];
type EmployeeMonthData = components["schemas"]["EmployeeMonthData"];
type HarvestPositionData = components["schemas"]["HarvestPositionData"];
type ProductPositionData = components["schemas"]["ProductPositionData"];

export const EMPLOYEE_ID = "01960000-0000-7000-8000-0000000005a1";
export const DAY_LABORER_ID = "01960000-0000-7000-8000-0000000005a2";
export const EMPLOYEE_PAYMENT_ID = "01960000-0000-7000-8000-0000000005b1";
export const POSITION_HARVEST_ID = "01960000-0000-7000-8000-0000000000f1";
export const POSITION_PRODUCT_ID = "01960000-0000-7000-8000-0000000000d1";

export function anEmployeePayment(overrides: Partial<EmployeePaymentData> = {}): EmployeePaymentData {
  return {
    id: EMPLOYEE_PAYMENT_ID,
    employee_id: EMPLOYEE_ID,
    employee_name: "José da Silva",
    kind: "salary",
    reference_month: "2026-09",
    amount: 250_000,
    days: null,
    due_on: "2026-10-05",
    category_id: EXPENSE_ID,
    category_name: "Salários",
    notes: null,
    status: "registered",
    origin: "manual",
    open_amount: 250_000,
    created_at: "2026-10-05T12:00:00Z",
    title_id: TITLE_ID,
    title_status: "open",
    title_amount: 250_000,
    title_description: "Salário 09/2026",
    title_has_settlements: false,
    title_installments_count: 1,
    title_next_due_on: "2026-10-05",
    title_overdue: false,
    ...overrides,
  };
}

export function aDailyWage(overrides: Partial<EmployeePaymentData> = {}): EmployeePaymentData {
  return anEmployeePayment({
    id: "01960000-0000-7000-8000-0000000005b2",
    employee_id: DAY_LABORER_ID,
    employee_name: "Antônio Lima",
    kind: "daily_wage",
    amount: 45_000,
    days: 4.5,
    open_amount: 0,
    title_status: "settled",
    title_has_settlements: true,
    title_next_due_on: null,
    title_description: "Diárias 09/2026 (4,5 dias)",
    ...overrides,
  });
}

export function anEmployeeMonth(overrides: Partial<EmployeeMonthData> = {}): EmployeeMonthData {
  return {
    employee_id: EMPLOYEE_ID,
    employee_name: "José da Silva",
    month: "2026-09",
    total: 250_000,
    by_kind: { salary: 250_000 },
    days: 0,
    ...overrides,
  };
}

export function aProductPosition(overrides: Partial<ProductPositionData> = {}): ProductPositionData {
  return {
    product_id: POSITION_PRODUCT_ID,
    product_name: "Soja",
    bought: 240_000_000,
    bought_unpriced: 0,
    average_purchase_price: 11_550,
    sold: 180_000_000,
    sold_unpriced: 0,
    average_sale_price: 12_000,
    gain_per_sack: 450,
    gross_result: 1_350_000,
    to_deliver: 120_000_000,
    company_stock: 60_000_000,
    to_receive: 30_000_000,
    uncovered: 30_000_000,
    owners: null,
    house_total: null,
    third_party_total: null,
    owing_total: null, silo_total: null,
    ...overrides,
  };
}

export function aHarvestPosition(overrides: Partial<HarvestPositionData> = {}): HarvestPositionData {
  return {
    harvest_id: POSITION_HARVEST_ID,
    harvest_name: "Soja 2025/26",
    closing: null,
    products: [aProductPosition()],
    partner_contracts: null,
    totals: { bought: 240_000_000, sold: 180_000_000, owing_total: null, silo_total: null },
    ...overrides,
  };
}

function served(): Served {
  return { queries: [], bodies: [] };
}

export function serveEmployeePayments(
  pick: (query: URLSearchParams) => EmployeePaymentData[],
  amount?: (rows: EmployeePaymentData[]) => number,
): Served {
  const record = served();
  server.use(
    http.get("/employee-payments", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const rows = pick(query);
      const total = amount ? amount(rows) : rows.reduce((sum, row) => sum + row.amount, 0);
      return response(200).json({
        data: rows,
        meta: {
          page: Number(query.get("page") ?? 1),
          per_page: Number(query.get("per_page") ?? 20),
          total: rows.length,
          totals: { amount: total },
        },
      });
    }),
  );
  return record;
}

export function serveEmployeePayment(read: () => EmployeePaymentData): Served {
  const record = served();
  server.use(
    http.get("/employee-payments/{id}", ({ response }) => {
      record.queries.push(new URLSearchParams());
      return response(200).json({ data: read() });
    }),
  );
  return record;
}

export function serveEmployeePaymentSummary(rows: (query: URLSearchParams) => EmployeeMonthData[]): Served {
  const record = served();
  server.use(
    http.get("/employee-payments/summary", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      return response(200).json({ data: rows(query) });
    }),
  );
  return record;
}

export function serveHarvestPosition(read: (harvestId: string) => HarvestPositionData): Served {
  const record = served();
  server.use(
    http.get("/finance/reports/harvest-position", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      return response(200).json({ data: read(query.get("harvest_id") ?? "") });
    }),
  );
  return record;
}

export function serveEmploymentKind(kindOf: (partnerId: string) => "registered" | "day_laborer" | null): void {
  server.use(
    http.get("/employees", ({ request, response }) => {
      const partnerId = new URL(request.url).searchParams.get("partner_id") ?? "";
      const kind = kindOf(partnerId);
      const data = kind
        ? [
            {
              id: `${partnerId}-e`,
              partner_id: partnerId,
              partner_name: null,
              partner_document: null,
              kind,
              status: "active" as const,
              job_title: "Safrista",
              admitted_on: "2026-01-05",
              terminated_on: null,
              notes: null,
              user_id: null,
              user_is_member: null,
              user_is_owner: null,
              user_member_since: null,
              user_rehired: null,
              user_phone: null,
              pay_day: null,
              salary: null,
              salary_category_id: null,
              salary_category_name: null,
              salary_due_rule: null,
              salary_starts_month: null,
              version: 1,
              created_at: "2026-01-05T12:00:00Z",
              deleted_at: null,
            },
          ]
        : [];
      return response(200).json({ data, meta: { page: 1, per_page: 20, total: data.length } });
    }),
  );
}
