import { http as mswHttp, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import type { ReactElement } from "react";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";
import { aUser } from "@/test/factories";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import { ME_ID } from "./factories";

type PurchaseRequestData = components["schemas"]["PurchaseRequestData"];
type ListItemData = components["schemas"]["PurchaseRequestListItemData"];

export type Recorded = { bodies: unknown[]; queries: URLSearchParams[] };

export function errorJson(code: string, message: string, field: string | null = null) {
  return { error: { code, message, field } };
}

export function member(permissions: string[]): ActiveCompany["membership"] {
  return { member_id: "01960000-0000-7000-8000-0000000000a9", role: "restricted", permissions };
}

export const BUYER = member([
  "purchase_request:read",
  "purchase_request:create",
  "purchase_request:update",
  "purchase_request:delete",
  "quote:read",
  "quote:create",
  "quote:update",
  "quote:delete",
]);

export function renderPage(
  ui: ReactElement,
  {
    membership,
    company,
    searchParams,
  }: { membership?: ActiveCompany["membership"]; company?: ActiveCompany["company"]; searchParams?: string } = {},
) {
  return renderInCompany(
    <NuqsTestingAdapter hasMemory searchParams={searchParams}>
      {ui}
    </NuqsTestingAdapter>,
    { membership, company },
  );
}

export function serveMe(name = "Marcelino") {
  server.use(http.get("/me", ({ response }) => response(200).json({ data: aUser({ id: ME_ID, name }) })));
}

export function serveSettings(approvalRequired: boolean | "error" = false, approvalFrom: number | null = null): Recorded {
  const recorded: Recorded = { bodies: [], queries: [] };
  server.use(
    mswHttp.get(`${API_URL}/procurement/settings`, () =>
      approvalRequired === "error"
        ? HttpResponse.json(errorJson("internal", "Erro interno. Tente novamente."), { status: 500 })
        : HttpResponse.json({ data: { approval_required: approvalRequired, approval_from: approvalFrom } }),
    ),
    mswHttp.patch(`${API_URL}/procurement/settings`, async ({ request }) => {
      const body = (await request.json()) as { approval_required: boolean; approval_from: number | null };
      recorded.bodies.push(body);
      return HttpResponse.json({ data: body });
    }),
  );
  return recorded;
}

export function serveNames(names: string[] = ["Casa do Construtor", "Marcelino"]) {
  server.use(
    http.get("/purchase-requests/store-names", ({ response }) => response(200).json({ data: names })),
    http.get("/purchase-requests/person-names", ({ response }) => response(200).json({ data: names })),
  );
}

export function serveRequest(request: PurchaseRequestData) {
  server.use(mswHttp.get(`${API_URL}/purchase-requests/${request.id}`, () => HttpResponse.json({ data: request })));
}

export function serveList(rows: ListItemData[], counts: Partial<Record<string, number>> = {}): Recorded {
  const recorded: Recorded = { bodies: [], queries: [] };
  server.use(
    http.get("/purchase-requests", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      const perPage = Number(query.get("per_page") ?? 20);
      const status = query.get("status") ?? "";
      if (perPage === 1) {
        const total = counts[status || "all"] ?? 0;
        return response(200).json({ data: [], meta: { page: 1, per_page: 1, total } });
      }
      recorded.queries.push(query);
      return response(200).json({ data: rows, meta: { page: 1, per_page: perPage, total: rows.length } });
    }),
  );
  return recorded;
}

type Action = "quotes" | "mark" | "unmark" | "choose" | "buy" | "approve" | "reject" | "cancel" | "undo-choice" | "undo-buy";

export function servePost(action: Action, answer: PurchaseRequestData | { status: number; body: unknown }): Recorded {
  const recorded: Recorded = { bodies: [], queries: [] };
  server.use(
    mswHttp.post(`${API_URL}/purchase-requests/:id/${action}`, async ({ request }) => {
      recorded.bodies.push(await request.json());
      if ("body" in answer) return HttpResponse.json(answer.body as object, { status: answer.status });
      return HttpResponse.json({ data: answer }, { status: action === "quotes" ? 201 : 200 });
    }),
  );
  return recorded;
}

export function serveQuotePatch(answer: PurchaseRequestData): Recorded {
  const recorded: Recorded = { bodies: [], queries: [] };
  server.use(
    mswHttp.patch(`${API_URL}/purchase-requests/:id/quotes/:quote`, async ({ request }) => {
      recorded.bodies.push(await request.json());
      return HttpResponse.json({ data: answer });
    }),
  );
  return recorded;
}
