import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type {
  ServiceContract,
  ServiceStatement,
  ServiceTicketLink,
  ShortfallCharge,
  StatementPreview,
  TicketSummary,
} from "../api/types";

export type Served = { queries: URLSearchParams[]; bodies: unknown[] };

export const NOT_FOUND = { error: { code: "not_found", message: "Registro não encontrado.", field: null } };

export function apiError(code: string, message: string, extra: Record<string, unknown> = {}) {
  return { error: { code, message, field: null, ...extra } };
}

function record(): Served {
  return { queries: [], bodies: [] };
}

export function serveServiceContracts(rows: ServiceContract[], total?: number): Served {
  const served = record();
  server.use(
    http.get("/service-contracts", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      return response(200).json({
        data: rows,
        meta: { page: Number(query.get("page") ?? 1), per_page: Number(query.get("per_page") ?? 20), total: total ?? rows.length },
      });
    }),
  );
  return served;
}

export function serveServiceContract(contract: ServiceContract): Served {
  const served = record();
  server.use(
    http.get("/service-contracts/{id}", ({ params, response }) => {
      served.queries.push(new URLSearchParams());
      return params.id === contract.id ? response(200).json({ data: contract }) : response(404).json(NOT_FOUND);
    }),
  );
  return served;
}

export function serveNextNumber(number: string | null): void {
  server.use(
    http.get("/service-contracts/next-number", ({ response }) =>
      number === null
        ? response(500).json(apiError("internal", "Erro interno. Tente novamente."))
        : response(200).json({ data: { number, label: "Contrato de prestação de serviço" } }),
    ),
  );
}

export function serveLinks(rows: ServiceTicketLink[], total?: number): Served {
  const served = record();
  server.use(
    http.get("/service-contracts/{id}/tickets", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      const filtered =
        query.get("billed") === "false" ? rows.filter((row) => row.statement_id === null) : rows;
      return response(200).json({
        data: filtered,
        meta: { page: Number(query.get("page") ?? 1), per_page: Number(query.get("per_page") ?? 20), total: total ?? filtered.length },
      });
    }),
  );
  return served;
}

export function serveStatements(rows: ServiceStatement[]): Served {
  const served = record();
  server.use(
    http.get("/service-statements", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      return response(200).json({ data: rows, meta: { page: 1, per_page: 100, total: rows.length } });
    }),
  );
  return served;
}

export function serveStatement(statement: ServiceStatement): void {
  server.use(
    http.get("/service-statements/{id}", ({ params, response }) =>
      params.id === statement.id ? response(200).json({ data: statement }) : response(404).json(NOT_FOUND),
    ),
  );
}

export function serveSuggestions(pages: { data: TicketSummary[]; next_cursor: string | null }[]): Served {
  const served = record();
  server.use(
    http.get("/service-contracts/{id}/ticket-suggestions", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      const after = query.get("after");
      const index = after === null ? 0 : Number(after.replace("c", ""));
      const page = pages[index] ?? { data: [], next_cursor: null };
      return response(200).json(page);
    }),
  );
  return served;
}

export function servePreview(preview: StatementPreview | (() => StatementPreview)): Served {
  const served = record();
  server.use(
    http.post("/service-statements/preview", async ({ request, response }) => {
      served.bodies.push(await request.json());
      return response(200).json({ data: typeof preview === "function" ? preview() : preview });
    }),
  );
  return served;
}

export function serveShortfallCharges(rows: ShortfallCharge[]): Served {
  const served = record();
  server.use(
    http.get("/waiver-shortfall-charges", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      const status = query.get("status");
      const data = status ? rows.filter((row) => row.status === status) : rows;
      const perPage = Number(query.get("per_page") ?? "20");
      return response(200).json({ data: data.slice(0, perPage), meta: { page: 1, per_page: perPage, total: data.length } });
    }),
  );
  return served;
}

export function serveShortfallCharge(charge: ShortfallCharge): void {
  server.use(
    http.get("/waiver-shortfall-charges/{id}", ({ response }) => response(200).json({ data: charge })),
  );
}
