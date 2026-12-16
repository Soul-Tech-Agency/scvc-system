import { HttpResponse, http as rawHttp } from "msw";
import { createOpenApiHttp } from "openapi-msw";

import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { PeriodClosePaths } from "../api/paths";
import type { MonthDetail, MonthSummary, Reconciliation } from "../api/types";

export const closeHttp = createOpenApiHttp<PeriodClosePaths>({ baseUrl: API_URL });

export type Served = { requests: number; bodies: unknown[]; queries: URLSearchParams[] };

function served(): Served {
  return { requests: 0, bodies: [], queries: [] };
}

export function apiError(code: string, message: string, extra: Record<string, unknown> = {}) {
  return { error: { code, message, field: null, ...extra } };
}

export function serveMonths(read: (year: number) => MonthSummary[]): Served {
  const record = served();
  server.use(
    closeHttp.get("/period-closes/months", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.requests += 1;
      record.queries.push(query);
      return response(200).json({ data: read(Number(query.get("year"))) });
    }),
  );
  return record;
}

export function serveMonth(read: () => MonthDetail): Served {
  const record = served();
  server.use(
    closeHttp.get("/period-closes/months/{month}", ({ response }) => {
      record.requests += 1;
      return response(200).json({ data: read() });
    }),
  );
  return record;
}

export function serveReconciliation(read: () => Reconciliation): Served {
  const record = served();
  server.use(
    closeHttp.get("/accounts/{id}/reconciliations/{month}", ({ response }) => {
      record.requests += 1;
      return response(200).json({ data: read() });
    }),
  );
  return record;
}

export function serveMovements(): void {
  server.use(
    http.get("/transactions", ({ response }) =>
      response(200).json({ data: [], meta: { page: 1, per_page: 50, total: 0 } }),
    ),
  );
}

export function serveOwners(count: number): void {
  server.use(
    rawHttp.get(`${API_URL}/members`, () =>
      HttpResponse.json({
        data: Array.from({ length: count }, (_, index) => ({
          id: `01960000-0000-7000-8000-00000000010${index}`,
          user_id: `01960000-0000-7000-8000-00000000020${index}`,
          name: `Dono ${index + 1}`,
          email: null,
          phone: null,
          role: "owner",
          permissions: [],
          created_at: "2026-01-01T00:00:00Z",
        })),
        meta: { page: 1, per_page: 100, total: count },
      }),
    ),
  );
}

const UPLOAD_PATH = `${API_URL}/accounts/:id/statements/:month`;

function corsHeaders(request: Request): Record<string, string> {
  return {
    "Access-Control-Allow-Origin": request.headers.get("Origin") ?? "*",
    "Access-Control-Allow-Credentials": "true",
    "Access-Control-Allow-Methods": "POST",
    "Access-Control-Allow-Headers": "Accept, X-Company-Id",
  };
}

export function serveUpload(answer: (form: FormData) => { status: number; body: unknown }): Served {
  const record = served();
  server.use(
    rawHttp.options(UPLOAD_PATH, ({ request }) => new HttpResponse(null, { status: 204, headers: corsHeaders(request) })),
    rawHttp.post(UPLOAD_PATH, async ({ request }) => {
      record.requests += 1;
      const form = await request.formData();
      const { status, body } = answer(form);
      return HttpResponse.json(body as Record<string, unknown>, { status, headers: corsHeaders(request) });
    }),
  );
  return record;
}

export function failWith(method: "get" | "post", path: keyof PeriodClosePaths, status: number, body: unknown): void {
  const url = `${API_URL}${path.replace(/\{(\w+)\}/g, ":$1")}`;
  server.use(rawHttp[method](url, () => HttpResponse.json(body as Record<string, unknown>, { status })));
}
