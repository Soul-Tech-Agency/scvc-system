import { aCompany, aUser, pageOf } from "@/test/factories";

import { owner, signedIn, type Handlers } from "./support/mock-api";

export const PURGE_AT = "2099-01-10T12:00:00Z";
export const PURGE_AT_TEXT = "10/01/2099 às 09:00";

export const SCHEDULED = {
  status: "scheduled" as const,
  purge_at: PURGE_AT,
  requested_by: "u1",
  requested_by_name: "Lauro Tavares",
};

export function aRequest(id: string, status: "awaiting_code" | "canceled" = "awaiting_code") {
  return {
    id,
    company_id: "c1",
    requested_by: "u1",
    channel: "whatsapp" as const,
    status,
    purge_at: status === "canceled" ? PURGE_AT : null,
    canceled_by: status === "canceled" ? "u1" : null,
    created_at: "2099-01-09T12:00:00Z",
  };
}

export function activePurgeApi(
  overrides: Handlers = {},
  { scheduled = false, schedulesOnConfirm = true } = {},
) {
  const state = {
    company: aCompany({ id: "c1", purge: scheduled ? SCHEDULED : null }),
    confirmations: 0,
  };
  const handlers: Handlers = {
    ...signedIn({ companies: [state.company] }),
    "GET /me": () => ({ status: 200, body: { data: aUser() } }),
    "GET /company": () => ({ status: 200, body: { data: state.company } }),
    "POST /company/purge": () => ({ status: 202, body: { data: aRequest("p1") } }),
    "POST /auth/company-purge-confirmations": () => {
      state.confirmations += 1;
      if (schedulesOnConfirm) state.company = { ...state.company, purge: SCHEDULED };
      return { status: 200, body: { data: { purge_request_id: "p1" } } };
    },
    "POST /company/purge/cancel": () => {
      state.company = { ...state.company, purge: null };
      return { status: 200, body: { data: aRequest("p1", "canceled") } };
    },
    ...overrides,
  };
  return { handlers, state };
}

export function removedCompany(overrides: Parameters<typeof aCompany>[0] = {}) {
  return aCompany({
    id: "r1",
    name: "Fazenda Santa Luzia",
    kind: "farm",
    document: "52998224725",
    deleted_at: "2026-10-10T12:00:00Z",
    ...overrides,
  });
}

export function removedPurgeApi(rows = [removedCompany()], overrides: Handlers = {}) {
  const state = { rows };
  const handlers: Handlers = {
    ...signedIn(),
    "GET /me": () => ({ status: 200, body: { data: aUser() } }),
    "GET /companies": (request) =>
      new URL(request.url()).searchParams.get("removed") === "true"
        ? { status: 200, body: pageOf(state.rows) }
        : { status: 200, body: pageOf([owner]) },
    "POST /companies/*/purge": (_request, [id]) => ({
      status: 202,
      body: { data: { ...aRequest("p9"), company_id: id } },
    }),
    "POST /auth/company-purge-confirmations": () => {
      state.rows = state.rows.map((row) => (row.id === "r1" ? { ...row, purge: SCHEDULED } : row));
      return { status: 200, body: { data: { purge_request_id: "p9" } } };
    },
    "POST /companies/*/purge/cancel": (_request, [id]) => {
      state.rows = state.rows.map((row) => (row.id === id ? { ...row, purge: null } : row));
      return { status: 200, body: { data: { ...aRequest("p2", "canceled"), company_id: id } } };
    },
    ...overrides,
  };
  return { handlers, state };
}
