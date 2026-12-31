import { waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import type { ReactElement } from "react";
import { expect } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";
import { aCompany, aUser, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import { ME_ID } from "./factories";
import type { ScaleProgram } from "../api/scale-program";
import type { TicketLinks } from "../api/tickets";

type ScaleData = components["schemas"]["ScaleData"];
type TicketData = components["schemas"]["TicketData"];
type ParticipantAliasData = components["schemas"]["ParticipantAliasData"];
type ProductAliasData = components["schemas"]["ProductAliasData"];
type DiscountAliasData = components["schemas"]["DiscountAliasData"];
type MemberDetailsData = components["schemas"]["MemberDetailsData"];
type MovementData = components["schemas"]["MovementData"];

export type Served = { queries: URLSearchParams[] };

export const NOT_FOUND = errorBody("not_found", "Registro não encontrado.");

function meta(query: URLSearchParams, total: number) {
  return { page: Number(query.get("page") ?? 1), per_page: Number(query.get("per_page") ?? 20), total };
}

export function lastQuery(served: Served): URLSearchParams {
  const query = served.queries.at(-1);
  if (!query) throw new Error("No request was made");
  return query;
}

export function serveMe(id = ME_ID) {
  server.use(http.get("/me", ({ response }) => response(200).json({ data: aUser({ id, name: "Lauro Tavares" }) })));
}

export function serveScaleProgram(program: ScaleProgram = { status: "not_configured" }): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/scale-program", ({ request, response }) => {
      served.queries.push(new URL(request.url).searchParams);
      return response(200).json({ data: program });
    }),
  );
  return served;
}

export function serveScales(rows: ScaleData[], total?: number): Served {
  const served: Served = { queries: [] };
  serveScaleProgram();
  server.use(
    http.get("/scales", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      return response(200).json({ data: rows, meta: meta(query, total ?? rows.length) });
    }),
    http.get("/scales/{id}", ({ params, response }) => {
      const scale = rows.find((row) => row.id === params.id);
      return scale ? response(200).json({ data: scale }) : response(404).json(NOT_FOUND);
    }),
  );
  return served;
}

export function serveTickets(
  pick: (query: URLSearchParams) => TicketData[],
  { total, duplicates = 0 }: { total?: number; duplicates?: number } = {},
): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/tickets", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      if (query.get("per_page") === "1" && query.get("possible_duplicate") === "true") {
        return response(200).json({ data: [], meta: { page: 1, per_page: 1, total: duplicates } });
      }
      served.queries.push(query);
      const rows = pick(query);
      return response(200).json({ data: rows, meta: meta(query, total ?? rows.length) });
    }),
  );
  return served;
}

export function serveTicket(initial: TicketData | (() => TicketData)) {
  server.use(
    http.get("/tickets/{id}", ({ params, response }) => {
      const ticket = typeof initial === "function" ? initial() : initial;
      return ticket.id === params.id ? response(200).json({ data: ticket }) : response(404).json(NOT_FOUND);
    }),
    http.get("/invoices", ({ request, response }) =>
      response(200).json({ data: [], meta: meta(new URL(request.url).searchParams, 0) }),
    ),
    http.get("/sales", ({ request, response }) =>
      response(200).json({ data: [], meta: meta(new URL(request.url).searchParams, 0) }),
    ),
  );
}

export function serveLinks(data: TicketLinks["data"], undoRefused: string | null = null) {
  const served = { reads: 0 };
  const answer: TicketLinks = { data, undo_refused: undoRefused };
  server.use(
    http.get("/tickets/{id}/links", ({ response }) => {
      served.reads += 1;
      return response(200).json(answer);
    }),
  );
  return served;
}

export function serveMovements(rows: MovementData[]): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/movements", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      return response(200).json({ data: rows, meta: meta(query, rows.length) });
    }),
  );
  return served;
}

export function serveParticipantAliases(rows: ParticipantAliasData[], total?: number): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/participant-aliases", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      return response(200).json({ data: rows, meta: meta(query, total ?? rows.length) });
    }),
    http.get("/participant-aliases/{id}", ({ params, response }) => {
      const alias = rows.find((row) => row.id === params.id);
      return alias ? response(200).json({ data: alias }) : response(404).json(NOT_FOUND);
    }),
  );
  return served;
}

export function serveProductAliases(rows: ProductAliasData[], total?: number): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/product-aliases", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      return response(200).json({ data: rows, meta: meta(query, total ?? rows.length) });
    }),
    http.get("/product-aliases/{id}", ({ params, response }) => {
      const alias = rows.find((row) => row.id === params.id);
      return alias ? response(200).json({ data: alias }) : response(404).json(NOT_FOUND);
    }),
  );
  return served;
}

export function serveDiscountAliases(rows: DiscountAliasData[], total?: number): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/discount-aliases", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      return response(200).json({ data: rows, meta: meta(query, total ?? rows.length) });
    }),
  );
  return served;
}

export function serveMembers(rows: MemberDetailsData[]) {
  server.use(
    http.get("/members", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      return response(200).json({ data: rows, meta: meta(query, rows.length) });
    }),
  );
}

export const activeCompany = aCompany();

export function renderPage(
  ui: ReactElement,
  {
    membership,
    company = activeCompany,
    searchParams = "",
    onUrlUpdate,
  }: {
    membership?: ActiveCompany["membership"];
    company?: ActiveCompany["company"];
    searchParams?: string;
    onUrlUpdate?: OnUrlUpdateFunction;
  } = {},
) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      {ui}
    </NuqsTestingAdapter>,
    { company, ...(membership ? { membership } : {}) },
  );
}

export async function confirmUndo(dialog: HTMLElement, label = "Desfazer lançamento") {
  await userEvent.type(await within(dialog).findByRole("textbox", { name: "Motivo" }), "Peso errado");
  await waitFor(() => expect(within(dialog).getByRole("button", { name: label })).toBeEnabled());
  await userEvent.click(within(dialog).getByRole("button", { name: label }));
}
