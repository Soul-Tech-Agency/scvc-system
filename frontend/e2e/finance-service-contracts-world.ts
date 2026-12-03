import type { Page } from "@playwright/test";

import { aCategory } from "@/features/finance/test/factories";
import type {
  ServiceContract,
  ServiceStatement,
  ServiceTicketLink,
  StatementPreview,
  TicketSummary,
} from "@/features/finance/service-contracts/api/types";
import {
  CATEGORY_ID,
  CONTRACT_ID,
  SACK,
  STATEMENT_ID,
  aLink,
  aPreview,
  aServiceContract,
  aStatement,
  aTicket,
  anItem,
} from "@/features/finance/service-contracts/test/factories";

import { SHORT, errorBody, open, pageOf, type World } from "./finance-commerce-world";
import type { Handlers, Reply } from "./support/mock-api";


export { CONTRACT_ID, STATEMENT_ID };

export const BASE = "/comercial/contratos/servico";

export const T1 = aTicket({ id: "01960000-0000-7000-8000-000000000101", scale_code: "48213" });
export const T2 = aTicket({
  id: "01960000-0000-7000-8000-000000000102",
  scale_code: "48240",
  second_weighing_at: "2026-11-14T18:02:00Z",
  net_weight_kg: 28_400,
  final_weight_grams: 27_950_000,
  moisture_values: ["16"],
});
export const T3 = aTicket({
  id: "01960000-0000-7000-8000-000000000103",
  scale_code: "48271",
  second_weighing_at: "2026-11-15T11:10:00Z",
  net_weight_kg: 31_000,
  final_weight_grams: 30_410_000,
  moisture_values: [],
});

export type ServiceState = {
  contract: ServiceContract;
  contracts: ServiceContract[];
  links: ServiceTicketLink[];
  suggestions: TicketSummary[];
  statements: ServiceStatement[];
  preview: StatementPreview;
  bodies: Record<string, unknown[]>;
};

export function serviceState(overrides: Partial<ServiceState> = {}): ServiceState {
  const contract = overrides.contract ?? aServiceContract({ figures: { billed_amount: 0, billed_grams: 0, open: 0, received: 0, progress: "0" } });
  return {
    contract,
    contracts: [contract],
    links: [],
    suggestions: [T1, T2, T3],
    statements: [],
    preview: aPreview({
      billable_ticket_ids: [T1.id, T2.id],
      items: [
        anItem(),
        anItem({
          service_type: "drying",
          pricing: "per_sack_per_moisture_point",
          price: 100,
          base_moisture: "14",
          measured_moisture: "18.5",
          moisture_points: "4.5",
          value: 225_900,
        }),
        anItem({ ticket_id: T2.id, scale_code: "48240", second_weighing_at: T2.second_weighing_at, basis_weight_grams: 28_400_000, value: 71_000 }),
        anItem({
          ticket_id: T2.id,
          scale_code: "48240",
          second_weighing_at: T2.second_weighing_at,
          service_type: "drying",
          pricing: "per_sack_per_moisture_point",
          price: 100,
          base_moisture: "14",
          basis_weight_grams: 28_400_000,
          measured_moisture: "16",
          moisture_points: "2",
          value: 94_667,
        }),
      ],
      flagged: [{ ticket_id: T3.id, code: "ticket_without_moisture", scale_code: "48271", second_weighing_at: T3.second_weighing_at }],
      total: 466_867,
    }),
    bodies: {},
    ...overrides,
  };
}

function record(state: ServiceState, key: string, body: unknown) {
  (state.bodies[key] ??= []).push(body);
}

function json(request: { postDataJSON: () => unknown }): Record<string, unknown> {
  return (request.postDataJSON() ?? {}) as Record<string, unknown>;
}

function contractOf(state: ServiceState, id: string): Reply {
  if (id !== state.contract.id) return { status: 404, body: errorBody("not_found", "Registro não encontrado.") };
  return { status: 200, body: { data: state.contract } };
}

export function serviceHandlers(state: ServiceState): Handlers {
  return {
    "GET /service-contracts": () => ({ status: 200, body: pageOf(state.contracts) }),
    "GET /service-contracts/next-number": () => ({
      status: 200,
      body: { data: { number: "002/2026", label: "Contrato de prestação de serviço" } },
    }),
    "POST /service-contracts": (request) => {
      record(state, "register", json(request));
      return { status: 201, body: { data: state.contract } };
    },
    "GET /service-contracts/*": (_request, [id]) => contractOf(state, id),
    "PATCH /service-contracts/*": (request) => {
      record(state, "update", json(request));
      state.contract = { ...state.contract, ...json(request), version: state.contract.version + 1 } as ServiceContract;
      return { status: 200, body: { data: state.contract } };
    },
    "POST /service-contracts/*/close": () => {
      state.contract = { ...state.contract, status: "closed", closed_at: "2026-11-30T12:00:00Z", version: state.contract.version + 1 };
      state.contracts = [state.contract];
      return { status: 200, body: { data: state.contract } };
    },
    "POST /service-contracts/*/reopen": (request) => {
      record(state, "reopen", json(request));
      state.contract = { ...state.contract, status: "open", closed_at: null, version: state.contract.version + 1 };
      state.contracts = [state.contract];
      return { status: 200, body: { data: state.contract } };
    },
    "GET /service-contracts/*/tickets": (request) => {
      const billed = new URL(request.url()).searchParams.get("billed");
      const rows = billed === "false" ? state.links.filter((link) => link.statement_id === null) : state.links;
      return { status: 200, body: pageOf(rows) };
    },
    "POST /service-contracts/*/tickets": (request) => {
      const ids = (json(request).ticket_ids ?? []) as string[];
      record(state, "link", ids);
      const added = state.suggestions.filter((ticket) => ids.includes(ticket.id)).map((ticket) => aLink({ ticket }));
      state.links = [...state.links, ...added];
      state.suggestions = state.suggestions.filter((ticket) => !ids.includes(ticket.id));
      state.contract = { ...state.contract, version: state.contract.version + 1 };
      return { status: 201, body: { data: added, canceled_shortfall_charge_ids: [], reduced_shortfall_charges: [] } };
    },
    "DELETE /service-contracts/*/tickets/*": (_request, [, ticketId]) => {
      state.links = state.links.filter((link) => link.ticket_id !== ticketId);
      return { status: 200, body: { data: { shortfall_charge: null } } };
    },
    "GET /service-contracts/*/ticket-suggestions": () => ({
      status: 200,
      body: { data: state.suggestions, next_cursor: null },
    }),
    "GET /service-statements": () => ({ status: 200, body: pageOf(state.statements) }),
    "GET /service-statements/*": (_request, [id]) => {
      const statement = state.statements.find((each) => each.id === id);
      return statement
        ? { status: 200, body: { data: statement } }
        : { status: 404, body: errorBody("not_found", "Registro não encontrado.") };
    },
    "POST /service-statements/preview": (request) => {
      record(state, "preview", json(request));
      return { status: 200, body: { data: state.preview } };
    },
    "POST /service-statements": (request) => {
      const body = json(request);
      record(state, "confirm", body);
      const statement = aStatement({
        issued_on: String(body.issued_on),
        items: state.preview.items,
        total: state.preview.total,
        title_amount: state.preview.total,
      });
      state.statements = [statement];
      const billedIds = (body.ticket_ids ?? []) as string[];
      state.links = state.links.map((link) => (billedIds.includes(link.ticket_id) ? { ...link, statement_id: statement.id } : link));
      state.contract = { ...state.contract, version: state.contract.version + 1 };
      return { status: 201, body: { data: statement } };
    },
    "POST /service-statements/*/reverse": (_request, [id]) => {
      state.statements = state.statements.map((each) =>
        each.id === id
          ? {
              ...each,
              status: "reversed",
              reversed_at: "2026-11-25T17:05:00Z",
              title_id: null,
              title_amount: null,
              title_description: null,
              title_status: null,
              title_next_due_on: null,
              title_installments_count: null,
              title_has_settlements: null,
              title_overdue: null,
            }
          : each,
      );
      state.links = state.links.map((link) => (link.statement_id === id ? { ...link, statement_id: null } : link));
      const statement = state.statements.find((each) => each.id === id);
      return { status: 200, body: { data: statement } };
    },
    "GET /categories": () => ({
      status: 200,
      body: pageOf([
        aCategory({ id: CATEGORY_ID, name: "Receita de limpeza", kind: "income" }),
        aCategory({ id: "01960000-0000-7000-8000-0000000000e8", name: "Receita de secagem", kind: "income" }),
      ]),
    }),
    "GET /categories/*": () => ({
      status: 200,
      body: { data: aCategory({ id: CATEGORY_ID, name: "Receita de limpeza", kind: "income" }) },
    }),
  };
}

export async function openService(
  page: Page,
  path: string,
  state: ServiceState,
  options: Parameters<typeof open>[4] = {},
): Promise<{ world: World; calls: string[] }> {
  return open(page, path, SHORT, serviceHandlers(state), options);
}

export function billedLinks(): ServiceTicketLink[] {
  return [aLink({ ticket: T1, statement_id: STATEMENT_ID }), aLink({ ticket: T2, statement_id: STATEMENT_ID })];
}

export const SACKS = (n: number) => n * SACK;
