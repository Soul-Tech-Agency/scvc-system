import { http as mswHttp, HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import type { ReactElement } from "react";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";
import { aUser } from "@/test/factories";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import { CARLOS, MARIA, ME_ID } from "./factories";

type DryerData = components["schemas"]["DryerData"];
type SiloData = components["schemas"]["SiloData"];
type ShiftSummaryData = components["schemas"]["ShiftSummaryData"];
type ShiftData = components["schemas"]["ShiftData"];

export type Served = { queries: URLSearchParams[] };

export function errorJson(code: string, message: string, field: string | null = null) {
  return { error: { code, message, field } };
}

export const NOT_FOUND = errorJson("not_found", "Registro não encontrado.");

export function pageMeta(query: URLSearchParams, total: number) {
  return { page: Number(query.get("page") ?? 1), per_page: Number(query.get("per_page") ?? 20), total };
}

export function lastQuery(served: Served): URLSearchParams {
  const query = served.queries.at(-1);
  if (!query) throw new Error("No request was made");
  return query;
}

export function renderPage(
  ui: ReactElement,
  { membership, searchParams }: { membership?: ActiveCompany["membership"]; searchParams?: string } = {},
) {
  return renderInCompany(
    <NuqsTestingAdapter hasMemory searchParams={searchParams}>
      {ui}
    </NuqsTestingAdapter>,
    membership ? { membership } : {},
  );
}

export function serveDryers(rows: DryerData[]): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/dryers", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      const search = (query.get("search") ?? "").toLowerCase();
      const visible = rows.filter((row) => row.name.toLowerCase().includes(search));
      return response(200).json({ data: visible, meta: pageMeta(query, visible.length) });
    }),
  );
  return served;
}

export function serveSilos(rows: SiloData[]): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/silos", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      const search = (query.get("search") ?? "").toLowerCase();
      const visible = rows.filter((row) => row.name.toLowerCase().includes(search));
      return response(200).json({ data: visible, meta: pageMeta(query, visible.length) });
    }),
  );
  return served;
}

export function serveShifts(rows: ShiftSummaryData[], total?: number): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/drying-shifts", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      return response(200).json({ data: rows, meta: pageMeta(query, total ?? rows.length) });
    }),
  );
  return served;
}

export function serveShift(shift: ShiftData | (() => ShiftData)) {
  server.use(
    http.get("/drying-shifts/{id}", ({ response }) =>
      response(200).json({ data: typeof shift === "function" ? shift() : shift }),
    ),
  );
}

export function serveMemberNames(people = [CARLOS, MARIA]) {
  server.use(
    mswHttp.get(`${API_URL}/member-names`, ({ request }) => {
      const query = new URL(request.url).searchParams;
      const search = (query.get("search") ?? "").toLowerCase();
      const data = people.filter((person) => person.name.toLowerCase().includes(search));
      return HttpResponse.json({ data, meta: pageMeta(query, data.length) });
    }),
  );
}

export function serveMe() {
  server.use(http.get("/me", ({ response }) => response(200).json({ data: aUser({ id: ME_ID, name: "Carlos Souza" }) })));
}
