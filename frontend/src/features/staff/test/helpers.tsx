import type { QueryClient } from "@tanstack/react-query";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import type { ReactElement } from "react";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";
import { aCompany, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

type S = components["schemas"];

export const NOT_FOUND = errorBody("not_found", "Registro não encontrado.");
export const SERVER_TIME = "2026-10-16T17:30:00Z";

export type Served = { queries: URLSearchParams[]; bodies: unknown[] };

function served(): Served {
  return { queries: [], bodies: [] };
}

function meta(query: URLSearchParams, total: number) {
  return { page: Number(query.get("page") ?? 1), per_page: Number(query.get("per_page") ?? 20), total };
}

export function serveEmployees(pick: S["EmployeeData"][] | ((query: URLSearchParams) => S["EmployeeData"][])): Served {
  const record = served();
  server.use(
    http.get("/employees", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const rows = typeof pick === "function" ? pick(query) : pick;
      return response(200).json({ data: rows, meta: meta(query, rows.length) });
    }),
  );
  return record;
}

export function serveEmployee(employee: S["EmployeeData"] | (() => S["EmployeeData"])) {
  server.use(
    http.get("/employees/{id}", ({ params, response }) => {
      const current = typeof employee === "function" ? employee() : employee;
      return current.id === params.id ? response(200).json({ data: current }) : response(404).json(NOT_FOUND);
    }),
  );
}

export function serveOwnEmployee(employee: S["EmployeeData"] | null) {
  server.use(
    http.get("/employees/me", ({ response }) =>
      employee
        ? response(200).json({ data: employee })
        : response(404).json(NOT_FOUND),
    ),
  );
}

function lastPunchId(sheet: S["TimeSheetData"]): string | null {
  const pair = sheet.days.flatMap((day) => day.pairs).at(-1);
  return pair?.saida?.punch_id ?? pair?.entrada.punch_id ?? null;
}

export function serveSheet(sheet: S["TimeSheetData"] | ((month: string) => S["TimeSheetData"]), serverTime = SERVER_TIME): Served {
  const record = served();
  const body = (month: string) => ({
    data: typeof sheet === "function" ? sheet(month) : sheet,
    meta: { server_time: serverTime },
  });
  server.use(
    http.get("/employees/me/time-sheets/{month}", ({ params, response }) => {
      record.bodies.push(params.month);
      const { data, meta: read } = body(String(params.month));
      return response(200).json({ data, meta: { ...read, last_punch_id: lastPunchId(data) } });
    }),
    http.get("/employees/{id}/time-sheets/{month}", ({ params, response }) => {
      record.bodies.push(params.month);
      return response(200).json(body(String(params.month)));
    }),
  );
  return record;
}

export function servePunches(punches: S["TimePunchData"][]): Served {
  const record = served();
  const reply = (request: Request) => {
    const query = new URL(request.url).searchParams;
    record.queries.push(query);
    return { data: punches, meta: { ...meta(query, punches.length), server_time: SERVER_TIME } };
  };
  server.use(
    http.get("/time-punches", ({ request, response }) => response(200).json(reply(request))),
    http.get("/employees/me/time-punches", ({ request, response }) => response(200).json(reply(request))),
  );
  return record;
}

export function serveMembers(rows: S["MemberDetailsData"][]) {
  server.use(
    http.get("/members", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      return response(200).json({ data: rows, meta: meta(query, rows.length) });
    }),
  );
}

export async function jsonOf(request: Request): Promise<Record<string, unknown>> {
  return (await request.json()) as Record<string, unknown>;
}

export const activeCompany = aCompany();

export function renderPage(
  ui: ReactElement,
  {
    membership,
    company = activeCompany,
    searchParams = "",
    onUrlUpdate,
    queryClient,
  }: {
    membership?: ActiveCompany["membership"];
    company?: ActiveCompany["company"];
    searchParams?: string;
    onUrlUpdate?: OnUrlUpdateFunction;
    queryClient?: QueryClient;
  } = {},
) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      {ui}
    </NuqsTestingAdapter>,
    { company, ...(membership ? { membership } : {}), ...(queryClient ? { queryClient } : {}) },
  );
}
