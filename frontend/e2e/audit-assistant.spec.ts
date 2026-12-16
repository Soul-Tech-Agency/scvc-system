import { expect, test, type Page } from "@playwright/test";

import { aUser, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import {
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const user = aUser();
const CONNECTION_ID = "01960000-0000-7000-8000-0000000000e1";

const connection = {
  id: CONNECTION_ID,
  client_name: "Claude",
  user_id: "u-ana",
  scope: "full",
  created_at: "2026-10-10T12:00:00Z",
  last_used_at: null,
  revoked_at: null,
};
const member = {
  user_id: "u-ana",
  name: "Ana Souza",
  email: "ana@example.com",
  role: "member",
  permissions: [],
};

const change = {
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
  assistant_connection_id: CONNECTION_ID,
  before: { name: "João da Silva" },
  after: { name: "João Silva" },
};
const request = {
  id: "rr1",
  request_id: "rq1",
  actor_kind: "user",
  actor_id: "u-ana",
  actor_name: "Ana Souza",
  method: "DELETE",
  route: "/partners/{id}",
  status: 200,
  duration_ms: 42,
  occurred_at: "2026-10-14T17:31:02Z",
  anonymized_at: null,
  assistant_connection_id: CONNECTION_ID,
  params: { id: "p1" },
  ip: "177.12.0.1",
  user_agent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/130.0 Safari/537.36",
};

function audit(extra: Handlers = {}): Handlers {
  return {
    ...signedIn({ user }),
    "GET /change-records": () => ({ status: 200, body: pageOf([change], 20) }),
    "GET /change-records/*": () => ({ status: 200, body: { data: change } }),
    "GET /request-records": () => ({ status: 200, body: pageOf([request], 20) }),
    "GET /request-records/*": () => ({ status: 200, body: { data: request } }),
    "GET /assistant-connections": () => ({ status: 200, body: pageOf([connection], 20) }),
    "GET /members": () => ({ status: 200, body: pageOf([member], 20) }),
    "GET /integration-keys": () => ({ status: 200, body: pageOf([]) }),
    ...extra,
  };
}

async function openAs(page: Page, path: string, handlers: Handlers = audit()) {
  await storeActiveCompany(page, owner.id);
  const calls = await mockApi(page, handlers);
  await page.goto(path);
  await waitForHydration(page);
  return calls;
}

async function expectAccessible(page: Page) {
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test.describe("Auditoria e assistente", () => {
  for (const [name, path, table] of [
    ["alterações", "/auditoria/alteracoes", "Registro de alterações"],
    ["requisições", "/auditoria/requisicoes", "Registro de requisições"],
  ] as const) {
    test(`marks the ${name} made through an assistant`, { tag: "@visual" }, async ({ page }) => {
      await openAs(page, path);
      await expect(page.getByRole("heading", { level: 1, name: table })).toBeVisible();
      await expect(page.getByText("via assistente").first()).toBeVisible();
      await expectAccessible(page);
    });

    test(`filters the ${name} by assistant connection`, { tag: "@visual" }, async ({ page }) => {
      const queries: string[] = [];
      const isChange = path.endsWith("alteracoes");
      const endpoint = isChange ? "GET /change-records" : "GET /request-records";
      await openAs(
        page,
        `${path}?assistente=${CONNECTION_ID}`,
        audit({
          [endpoint]: (req) => {
            queries.push(new URL(req.url()).search);
            return { status: 200, body: pageOf([isChange ? change : request], 20) };
          },
        }),
      );
      await expect(page.getByRole("button", { name: "Assistente: Ana Souza · Claude (remover filtro)" })).toBeVisible();
      expect(queries.at(-1)).toContain(`assistant_connection_id=${CONNECTION_ID}`);
      await expectAccessible(page);
    });

    test(`reads Conexão encerrada for an unknown connection in the ${name}`, { tag: "@visual" }, async ({ page }) => {
      await openAs(
        page,
        `${path}?assistente=${CONNECTION_ID}`,
        audit({ "GET /assistant-connections": () => ({ status: 200, body: pageOf([], 20) }) }),
      );
      await expect(page.getByRole("button", { name: "Assistente: Conexão encerrada (remover filtro)" })).toBeVisible();
      await expectAccessible(page);
    });
  }

  test("shows the Assistente row of a change and leads to everything of the connection", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/auditoria/alteracoes/cr1");
    await expect(page.getByText("via assistente · Claude de Ana Souza")).toBeVisible();
    await expect(page.getByRole("link", { name: "Ver tudo desta conexão" })).toHaveAttribute(
      "href",
      `/auditoria/alteracoes?assistente=${CONNECTION_ID}`,
    );
    await expectAccessible(page);
  });

  test("shows the Assistente row of a request and leads to everything of the connection", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/auditoria/requisicoes/rr1");
    await expect(page.getByText("via assistente · Claude de Ana Souza")).toBeVisible();
    await expect(page.getByRole("link", { name: "Ver tudo desta conexão" })).toHaveAttribute(
      "href",
      `/auditoria/requisicoes?assistente=${CONNECTION_ID}`,
    );
    await expectAccessible(page);
  });

  test("says the connection ended on the detail when it is not among the viewer's", { tag: "@visual" }, async ({ page }) => {
    await openAs(
      page,
      "/auditoria/requisicoes/rr1",
      audit({
        "GET /assistant-connections": () => ({ status: 200, body: pageOf([], 20) }),
        "GET /request-records/*": () => ({ status: 200, body: { data: request } }),
      }),
    );
    await expect(page.getByText("via assistente · conexão encerrada ou de outro membro")).toBeVisible();
    await expectAccessible(page);
  });

  test("does not claim the connection ended when the connections fail to load", async ({ page }) => {
    await openAs(
      page,
      "/auditoria/alteracoes/cr1",
      audit({
        "GET /assistant-connections": () => ({
          status: 500,
          body: errorBody("internal", "Erro inesperado."),
        }),
      }),
    );
    await expect(page.getByText("Assistente", { exact: true })).toBeVisible();
    await expect(page.getByText("conexão encerrada ou de outro membro")).toHaveCount(0);
  });
});
