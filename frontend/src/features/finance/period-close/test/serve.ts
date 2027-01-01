import { File as NodeFile } from "node:buffer";

import { HttpResponse, http as rawHttp } from "msw";
import { createOpenApiHttp } from "openapi-msw";

import type { paths } from "@/lib/api/schema";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { Transaction } from "@/features/finance/api/transactions";

import type { MonthDetail, MonthSummary, Reconciliation } from "../api/types";
import type { RecomputePlan } from "../lib/funrural";

export const closeHttp = createOpenApiHttp<paths>({ baseUrl: API_URL });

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

export type RecomputeBody = { mode: string; purchase_ids?: string[]; plan_digest?: string; force?: boolean; note?: string };

export function serveRecompute(
  plan: (purchaseIds: string[] | undefined, body: RecomputeBody) => RecomputePlan,
): RecomputeBody[] {
  const bodies: RecomputeBody[] = [];
  server.use(
    closeHttp.post("/purchase-withholdings/recompute-competence", async ({ request, response }) => {
      const body = (await request.json()) as RecomputeBody;
      bodies.push(body);
      return response(200).json({ data: plan(body.purchase_ids, body) });
    }),
  );
  return bodies;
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

export function serveMovements(rows: Transaction[] = [], total: number = rows.length): Served {
  const record = served();
  server.use(
    http.get("/transactions", ({ request, response }) => {
      record.requests += 1;
      record.queries.push(new URL(request.url).searchParams);
      return response(200).json({ data: rows, meta: { page: 1, per_page: 50, total } });
    }),
  );
  return record;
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

async function readForm(request: Request): Promise<FormData> {
  const browserFile = globalThis.File;
  Object.assign(globalThis, { File: NodeFile });
  try {
    return await request.formData();
  } finally {
    globalThis.File = browserFile;
  }
}

export function serveUpload(answer: (form: FormData) => { status: number; body: unknown }): Served {
  const record = served();
  server.use(
    rawHttp.options(UPLOAD_PATH, ({ request }) => new HttpResponse(null, { status: 204, headers: corsHeaders(request) })),
    rawHttp.post(UPLOAD_PATH, async ({ request }) => {
      record.requests += 1;
      const form = await readForm(request);
      const { status, body } = answer(form);
      return HttpResponse.json(body as Record<string, unknown>, { status, headers: corsHeaders(request) });
    }),
  );
  return record;
}

export function failWith(method: "get" | "post", path: keyof paths, status: number, body: unknown): void {
  const url = `${API_URL}${path.replace(/\{(\w+)\}/g, ":$1")}`;
  server.use(rawHttp[method](url, () => HttpResponse.json(body as Record<string, unknown>, { status })));
}
