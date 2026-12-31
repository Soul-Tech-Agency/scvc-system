import { http as mswHttp, HttpResponse } from "msw";

import type { Sector } from "../api/wire";
import type { components } from "@/lib/api/schema";
import { aUser } from "@/test/factories";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { PickerPerson } from "../api/people";
import type { Routine } from "../api/routines";
import { ANA, JOAO, JOAO_ID, LUIZ_ID, ME_ID, PEDRO, PEDRO_ID } from "./factories";

type AreaData = components["schemas"]["AreaData"];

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

export function serveMe(id = ME_ID) {
  server.use(http.get("/me", ({ response }) => response(200).json({ data: aUser({ id, name: "Ana Souza" }) })));
}

export function serveAreas(rows: AreaData[]): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/areas", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      const visible = query.get("include_removed") === "true" ? rows : rows.filter((row) => row.deleted_at === null);
      return response(200).json({ data: visible, meta: pageMeta(query, visible.length) });
    }),
  );
  return served;
}

export function serveSectors(rows: Sector[]): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/sectors", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      const area = query.get("area_id");
      const visible = rows
        .filter((row) => query.get("include_removed") === "true" || row.deleted_at === null)
        .filter((row) => !area || row.area.id === area);
      return response(200).json({ data: wire(visible), meta: pageMeta(query, visible.length) });
    }),
    http.get("/sectors/{id}", ({ params, response }) => {
      const sector = rows.find((row) => row.id === params.id);
      return sector ? response(200).json({ data: wire(sector) }) : response(404).json(NOT_FOUND);
    }),
  );
  return served;
}

export function serveRoutines(rows: Routine[]): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/routines", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      return response(200).json({ data: wire(rows), meta: pageMeta(query, rows.length) });
    }),
    http.get("/routines/{id}", ({ params, response }) => {
      const routine = rows.find((row) => row.id === params.id);
      return routine ? response(200).json({ data: wire(routine) }) : response(404).json(NOT_FOUND);
    }),
  );
  return served;
}

export function serveMemberNames(people = [ANA, JOAO, PEDRO]) {
  server.use(
    mswHttp.get(`${API_URL}/member-names`, ({ request }) => {
      const query = new URL(request.url).searchParams;
      const search = (query.get("search") ?? "").toLowerCase();
      const data = people
        .filter((person) => (person.name ?? "").toLowerCase().includes(search))
        .map((person) => ({ user_id: person.user_id, name: person.name ?? "" }));
      return HttpResponse.json({ data, meta: pageMeta(query, data.length) });
    }),
  );
}

export const PICKER_PEOPLE: PickerPerson[] = [
  { kind: "member", id: ME_ID, name: "Ana Souza", access: true },
  { kind: "member", id: JOAO_ID, name: "João Silva", access: true },
  { kind: "employee", id: LUIZ_ID, name: "Luiz Rocha", access: false },
  { kind: "member", id: PEDRO_ID, name: "Pedro Lima", access: true },
];

export function servePeople(people: PickerPerson[] = PICKER_PEOPLE): Served {
  const served: Served = { queries: [] };
  server.use(
    mswHttp.get(`${API_URL}/tasks/people`, ({ request }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      const search = (query.get("search") ?? "").toLowerCase();
      return HttpResponse.json({ data: people.filter((person) => person.name.toLowerCase().includes(search)) });
    }),
  );
  return served;
}

export const wire = (value: unknown): never => value as never;
