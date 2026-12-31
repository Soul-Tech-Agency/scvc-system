import type { Locator, Page, Request } from "@playwright/test";

import { aCompany, aSession, aUser, errorBody, pageOf } from "@/test/factories";

export const API_URL = process.env.NEXT_PUBLIC_API_URL ?? "http://localhost:8080";

export type Reply = { status: number; body?: unknown };
export type Handler = (request: Request, params: string[]) => Reply | Promise<Reply>;
export type Handlers = Record<string, Handler>;

function matches(pattern: string, path: string): string[] | null {
  const expected = pattern.split("/");
  const actual = path.split("/");
  if (expected.length !== actual.length) return null;
  const params: string[] = [];
  for (let index = 0; index < expected.length; index += 1) {
    if (expected[index] === "*") params.push(actual[index]);
    else if (expected[index] !== actual[index]) return null;
  }
  return params;
}

function payablesFrom(titles: Handler | undefined): Handlers {
  if (!titles) return {};
  return {
    "GET /payables": async (request, params) => {
      const url = new URL(request.url());
      url.searchParams.set("kind", "payable");
      const asked: Request = Object.create(request, { url: { value: () => url.toString() } });
      const reply = await titles(asked, params);
      const body = reply.body as { data?: unknown } | undefined;
      if (!Array.isArray(body?.data)) return reply;
      return { ...reply, body: { ...body, data: body.data.map((title) => ({ type: "title", title, bill: null })) } };
    },
  };
}

const notFound: Reply = { status: 404, body: errorBody("not_found", "Registro não encontrado.") };

const noticeLists: Handlers = {
  "GET /change-records?wrong_data": () => notFound,
  "GET /contracts/notices": () => notFound,
  "GET /movements/at-grain-merchants": () => notFound,
  "GET /movements/changes": () => notFound,
  "GET /payment-account-changes": () => notFound,
  "GET /sales?awaiting_contract": () => notFound,
  "GET /time-sheets/notices": () => notFound,
};

const noDefaultTerm: Handlers = {
  "GET /finance/default-due": () => ({ status: 200, body: { data: { sale: null, purchase: null } } }),
};

export async function mockApi(page: Page, handlers: Handlers): Promise<string[]> {
  const calls: string[] = [];
  await page.route(`${API_URL}/**`, async (route) => {
    const request = route.request();
    const origin = request.headers().origin ?? "";
    const cors = {
      "access-control-allow-origin": origin,
      "access-control-allow-credentials": "true",
      "access-control-allow-headers": "content-type, x-company-id, idempotency-key, part-sha256",
      "access-control-allow-methods": "GET, POST, PUT, PATCH, DELETE, OPTIONS",
    };
    if (request.method() === "OPTIONS") {
      await route.fulfill({ status: 204, headers: cors });
      return;
    }
    const { pathname, searchParams } = new URL(request.url());
    const path = searchParams.has("awaiting_contract")
      ? `${pathname}?awaiting_contract`
      : searchParams.get("action")?.endsWith(".remove_wrong_data")
        ? `${pathname}?wrong_data`
        : pathname;
    calls.push(`${request.method()} ${path}`);
    let reply = notFound;
    const answers = { ...noticeLists, ...noDefaultTerm, ...payablesFrom(handlers["GET /titles"]), ...handlers };
    for (const [key, handler] of Object.entries(answers)) {
      const [method, pattern] = key.split(" ");
      const params = method === request.method() ? matches(pattern, path) : null;
      if (params) {
        reply = await handler(request, params);
        break;
      }
    }
    await route.fulfill({
      status: reply.status,
      headers: { ...cors, "content-type": "application/json" },
      body: reply.body === undefined ? "" : JSON.stringify(reply.body),
    });
  });
  return calls;
}

const emptyList: Handler = () => ({
  status: 200,
  body: { data: [], meta: { page: 1, per_page: 1, total: 0, totals: { open_amount: 0, overdue_amount: 0 } } },
});

export const nothingOpen: Handlers = {
  "GET /stock-balances": emptyList,
  "GET /purchases": emptyList,
  "GET /sales": emptyList,
  "GET /withdrawals": emptyList,
  "GET /titles": emptyList,
  "GET /contracts": emptyList,
  "GET /service-contracts": emptyList,
  "GET /partner-contracts": emptyList,
};

export const owner = aCompany({ id: "c1" });
export const farm = aCompany({
  id: "c2",
  name: "Fazenda Santa Luzia",
  kind: "farm",
  document: "52998224725",
  membership: { member_id: "m2", role: "restricted", permissions: [], effective_permissions: [] },
});

export function signedIn({
  companies = [owner, farm],
  user = aUser(),
}: { companies?: ReturnType<typeof aCompany>[]; user?: ReturnType<typeof aUser> } = {}): Handlers {
  let ended = false;
  const end = () => {
    ended = true;
  };
  return {
    "GET /me": () =>
      ended
        ? { status: 401, body: errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar.") }
        : { status: 200, body: { data: user } },
    "GET /cards": () => ({ status: 200, body: pageOf([]) }),
    "GET /companies": (request) =>
      new URL(request.url()).searchParams.get("removed") === "true"
        ? { status: 200, body: pageOf([]) }
        : { status: 200, body: pageOf(companies) },
    "GET /open-tickets": () => ({ status: 200, body: { ...pageOf([]), last_reported_at: null } }),
    "GET /company-exports": () => ({ status: 200, body: pageOf([]) }),
    "GET /dashboard": () => ({ status: 200, body: { data: { version: 0, cards: [] } } }),
    "GET /dashboard/catalog": () => ({
      status: 200,
      body: { data: { metrics: [], accounts: [], products: [], harvests: [] } },
    }),
    "POST /dashboard/suggestions": () => ({
      status: 200,
      body: { data: { version: 0, cards: [] }, meta: { truncated: false } },
    }),
    "GET /company": (request) => {
      const company = companies.find((item) => item.id === request.headers()["x-company-id"]);
      return company
        ? { status: 200, body: { data: company } }
        : { status: 404, body: errorBody("not_found", "Registro não encontrado.") };
    },
    "DELETE /auth/sessions/current": () => {
      end();
      return { status: 200, body: { data: aSession() } };
    },
    "DELETE /auth/sessions": () => {
      end();
      return { status: 200, body: { data: [aSession()] } };
    },
  };
}

export const signedOut: Handlers = {
  "GET /me": () => ({
    status: 401,
    body: errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar."),
  }),
};

export async function storeActiveCompany(page: Page, companyId: string): Promise<void> {
  await page.addInitScript((id) => window.localStorage.setItem("active_company_id", id), companyId);
  if (page.url() !== "about:blank") {
    await page.evaluate((id) => window.sessionStorage.setItem("active_company_id", id), companyId);
  }
}

export async function dialogOverflow(dialog: Locator): Promise<number> {
  return dialog.evaluate((element) => {
    const { left, right } = element.getBoundingClientRect();
    return Math.max(element.scrollWidth - element.clientWidth, -left, right - document.documentElement.clientWidth);
  });
}

export async function horizontalOverflow(page: Page): Promise<number> {
  return page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
}
