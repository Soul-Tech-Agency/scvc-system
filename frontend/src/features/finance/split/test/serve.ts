import { createOpenApiHttp } from "openapi-msw";

import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { SplitPaths } from "../api/paths";
import type {
  AllocationSuggestion,
  PurchaseSplitView,
  PurchaseTicketOption,
  SplitPurchase,
  SplitSale,
} from "../api/types";

export const splitHttp = createOpenApiHttp<SplitPaths>({ baseUrl: API_URL });

export type Recorded = { bodies: unknown[]; queries: URLSearchParams[]; calls: number };

export type ApiFailure = { status: 403 | 404 | 409 | 422 | 500; code: string; message: string; field?: string | null; details?: Record<string, unknown> };

function isFailure(value: object): value is ApiFailure {
  return typeof (value as { status?: unknown }).status === "number";
}

function recorded(): Recorded {
  return { bodies: [], queries: [], calls: 0 };
}

function failureBody(failure: ApiFailure) {
  return { error: { code: failure.code, message: failure.message, field: failure.field ?? null, ...(failure.details ?? {}) } };
}

export function serveSuggestion(read: () => AllocationSuggestion | ApiFailure): Recorded {
  const record = recorded();
  server.use(
    splitHttp.get("/sales/{id}/allocation-suggestion", ({ response }) => {
      record.calls += 1;
      const answer = read();
      if (isFailure(answer)) return response(answer.status).json(failureBody(answer));
      return response(200).json({ data: answer });
    }),
  );
  return record;
}

export function serveSetAllocations(answer: (body: unknown, call: number) => SplitSale | ApiFailure): Recorded {
  const record = recorded();
  server.use(
    splitHttp.put("/sales/{id}/allocations", async ({ request, response }) => {
      const body: unknown = await request.json();
      record.bodies.push(body);
      record.calls += 1;
      const result = answer(body, record.calls);
      if (isFailure(result)) return response(result.status).json(failureBody(result));
      return response(200).json({ data: result });
    }),
  );
  return record;
}

export function servePurchaseSplit(read: () => PurchaseSplitView | ApiFailure): Recorded {
  const record = recorded();
  server.use(
    splitHttp.get("/purchase-splits/{ticket_id}", ({ response }) => {
      record.calls += 1;
      const answer = read();
      if (isFailure(answer)) return response(answer.status).json(failureBody(answer));
      return response(200).json({ data: answer });
    }),
  );
  return record;
}

export function serveRegisterSplit(answer: (body: unknown, call: number) => PurchaseSplitView | ApiFailure): Recorded {
  const record = recorded();
  server.use(
    splitHttp.post("/purchase-splits", async ({ request, response }) => {
      const body: unknown = await request.json();
      record.bodies.push(body);
      record.calls += 1;
      const result = answer(body, record.calls);
      if (isFailure(result)) return response(result.status).json(failureBody(result));
      return response(201).json({ data: result });
    }),
  );
  return record;
}

export function servePurchaseTickets(rows: PurchaseTicketOption[]): Recorded {
  const record = recorded();
  server.use(
    splitHttp.get("/purchase-splits", ({ request, response }) => {
      record.queries.push(new URL(request.url).searchParams);
      record.calls += 1;
      return response(200).json({ data: rows });
    }),
  );
  return record;
}

export function serveFixPurchase(answer: (body: unknown) => SplitPurchase | ApiFailure): Recorded {
  const record = recorded();
  server.use(
    splitHttp.post("/purchases/{id}/fixation", async ({ request, response }) => {
      const body: unknown = await request.json();
      record.bodies.push(body);
      record.calls += 1;
      const result = answer(body);
      if (isFailure(result)) return response(result.status).json(failureBody(result));
      return response(200).json({ data: result });
    }),
  );
  return record;
}

export function serveLinkPurchase(answer: (body: unknown) => SplitPurchase | ApiFailure): Recorded {
  const record = recorded();
  server.use(
    splitHttp.patch("/purchases/{id}", async ({ request, response }) => {
      const body: unknown = await request.json();
      record.bodies.push(body);
      record.calls += 1;
      const result = answer(body);
      if (isFailure(result)) return response(result.status).json(failureBody(result));
      return response(200).json({ data: result });
    }),
  );
  return record;
}
