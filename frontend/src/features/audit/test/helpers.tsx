import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import type { ReactElement } from "react";

import type { AssistantConnection } from "@/lib/assistant-connections";
import type { ActiveCompany } from "@/lib/account/active-company-context";
import { aCompany, aMember, aUser, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import type {
  ChangeRecord,
  IntegrationKey,
  Member,
  RequestRecord,
  RequestRecordSummary,
} from "../api/types";

export type Served = { queries: URLSearchParams[] };

export const me = aUser();
export const ana = aMember({ user_id: "u-ana", name: "Ana Souza" });

export function savedState(state: Record<string, unknown> | null): ChangeRecord["before"] {
  return state as ChangeRecord["before"];
}

export function aChangeRecord(
  overrides: Partial<Omit<ChangeRecord, "before" | "after">> & {
    before?: Record<string, unknown> | null;
    after?: Record<string, unknown> | null;
  } = {},
): ChangeRecord {
  const { before = { name: "João da Silva", phone: "+5514999991111" }, after, ...rest } = overrides;
  return {
    id: "cr1",
    request_id: "rq1",
    actor_kind: "user",
    actor_id: "u-ana",
    actor_name: "Ana Souza",
    action: "party.partner.update",
    entity: "partner",
    entity_id: "p1",
    occurred_at: "2026-10-14T17:30:07Z",
    anonymized_at: null,
    assistant_connection_id: null,
    ...rest,
    before: savedState(before),
    after: savedState(after === undefined ? { name: "João da Silva", phone: "+5514999992222" } : after),
  };
}

export function aRequestRecordSummary(overrides: Partial<RequestRecordSummary> = {}): RequestRecordSummary {
  return {
    id: "rr1",
    request_id: "rq1",
    actor_kind: "user",
    actor_id: "u-ana",
    actor_name: "Ana Souza",
    method: "GET",
    route: "/partners",
    status: 200,
    duration_ms: 42,
    occurred_at: "2026-10-14T17:31:02Z",
    anonymized_at: null,
    assistant_connection_id: null,
    ...overrides,
  };
}

export function aRequestRecord(
  overrides: Partial<Omit<RequestRecord, "params">> & { params?: Record<string, unknown> } = {},
): RequestRecord {
  const { params = { page: 2, per_page: 20, search: "[anonymized]" }, ...rest } = overrides;
  return {
    ...aRequestRecordSummary(),
    ip: "177.12.0.1",
    user_agent:
      "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36",
    ...rest,
    params: params as RequestRecord["params"],
  };
}

function meta(query: URLSearchParams, total: number) {
  return {
    page: Number(query.get("page") ?? 1),
    per_page: Number(query.get("per_page") ?? 20),
    total,
  };
}

export function serveMe(user = me) {
  server.use(http.get("/me", ({ response }) => response(200).json({ data: user })));
}

export function serveActors({
  members = [ana],
  keys = [],
}: { members?: Member[]; keys?: IntegrationKey[] } = {}): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/members", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      return response(200).json({ data: members, meta: meta(query, members.length) });
    }),
    http.get("/integration-keys", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      return response(200).json({ data: keys, meta: meta(query, keys.length) });
    }),
  );
  return served;
}

export function serveAssistantConnections(connections: AssistantConnection[]): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/assistant-connections", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      return response(200).json({ data: connections, meta: meta(query, connections.length) });
    }),
  );
  return served;
}

export function serveChangeRecords(
  pick: (query: URLSearchParams) => ChangeRecord[],
  total?: number,
): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/change-records", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      const rows = pick(query);
      return response(200).json({ data: rows, meta: meta(query, total ?? rows.length) });
    }),
  );
  return served;
}

export function serveChangeRecord(record: ChangeRecord | null) {
  server.use(
    http.get("/change-records/{id}", ({ response }) =>
      record
        ? response(200).json({ data: record })
        : response(404).json(errorBody("not_found", "Registro não encontrado.")),
    ),
  );
}

export function serveRequestRecords(
  pick: (query: URLSearchParams) => RequestRecordSummary[],
  total?: number,
): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/request-records", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      const rows = pick(query);
      return response(200).json({ data: rows, meta: meta(query, total ?? rows.length) });
    }),
  );
  return served;
}

export function serveRequestRecord(record: RequestRecord | null) {
  server.use(
    http.get("/request-records/{id}", ({ response }) =>
      record
        ? response(200).json({ data: record })
        : response(404).json(errorBody("not_found", "Registro não encontrado.")),
    ),
  );
}

export function lastQuery(served: Served): URLSearchParams {
  const query = served.queries.at(-1);
  if (!query) throw new Error("No request was made");
  return query;
}

export const activeCompany = aCompany();

export function renderPage(
  ui: ReactElement,
  {
    membership,
    searchParams = "",
    onUrlUpdate,
  }: {
    membership?: ActiveCompany["membership"];
    searchParams?: string;
    onUrlUpdate?: OnUrlUpdateFunction;
  } = {},
) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      {ui}
    </NuqsTestingAdapter>,
    { company: activeCompany, ...(membership ? { membership } : {}) },
  );
}
