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

const read = {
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
};
const refused = {
  ...read,
  id: "rr2",
  request_id: "rq2",
  actor_id: user.id,
  actor_name: user.name,
  method: "DELETE",
  route: "/partners/{id}",
  status: 403,
  duration_ms: 8,
};
const detail = {
  ...refused,
  params: { id: "p1" },
  ip: "177.12.0.1",
  user_agent:
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36",
};

function audit(extra: Handlers = {}): Handlers {
  return {
    ...signedIn({ user }),
    "GET /request-records": () => ({ status: 200, body: pageOf([read, refused], 20) }),
    "GET /request-records/*": (_request, [id]) =>
      id === "rr2"
        ? { status: 200, body: { data: detail } }
        : { status: 404, body: errorBody("not_found", "Registro não encontrado.") },
    "GET /members": () => ({ status: 200, body: pageOf([]) }),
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

test.describe("Registro de requisições", () => {
  test("lists the requests in words with their results, accessible at every width", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/auditoria/requisicoes");

    await expect(page).toHaveTitle("Registro de requisições · SCVC Sistemas");
    await expect(page.getByRole("heading", { level: 1, name: "Registro de requisições" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Consulta" })).toBeVisible();
    await expect(page.getByText("Recusada 403").first()).toBeVisible();
    if ((page.viewportSize()?.width ?? 1280) >= 768) {
      await expect(page.getByRole("button", { name: "Período: Hoje" })).toBeVisible();
    }
    await expectAccessible(page);
  });

  test("filters by result, with the code in the URL", { tag: "@visual" }, async ({ page }) => {
    const queries: string[] = [];
    await openAs(
      page,
      "/auditoria/requisicoes?resultado=403",
      audit({
        "GET /request-records": (request) => {
          queries.push(new URL(request.url()).search);
          return { status: 200, body: pageOf([refused], 20) };
        },
      }),
    );

    await expect(page.getByRole("link", { name: "Remoção" })).toBeVisible();
    expect(queries.at(-1)).toContain("status=403");
    await expectAccessible(page);
  });

  test("shows the empty state", { tag: "@visual" }, async ({ page }) => {
    await openAs(
      page,
      "/auditoria/requisicoes",
      audit({ "GET /request-records": () => ({ status: 200, body: pageOf([], 20) }) }),
    );

    await expect(page.getByRole("heading", { name: "Nenhuma requisição neste período" })).toBeVisible();
    await expectAccessible(page);
  });

  test("opens a request and leads to its changes", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/auditoria/requisicoes");

    await page.getByRole("link", { name: "Remoção" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Remoção de /partners/{id}" })).toBeVisible();
    await expect(page).toHaveTitle("Remoção de /partners/{id} · SCVC Sistemas");
    await expect(page.getByText("Chrome em Windows")).toBeVisible();
    await expect(page.getByText("Registro: p1")).toBeVisible();
    await expect(page.getByRole("link", { name: "Ver as alterações feitas por esta requisição" })).toHaveAttribute(
      "href",
      "/auditoria/alteracoes?requisicao=rq2&periodo=personalizado&de=2026-10-07&ate=2026-10-21",
    );
    await expectAccessible(page);
  });

  test("shows the not-found state for a request of another company", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/auditoria/requisicoes/x");

    await expect(page.getByRole("heading", { name: "Registro não encontrado" })).toBeVisible();
    await expectAccessible(page);
  });
});
