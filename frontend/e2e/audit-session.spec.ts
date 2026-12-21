import { expect, test, type Page } from "@playwright/test";

import { aCompany, aUser, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { sessionEndsOnUnauthorized } from "./support/session-ends";
import { mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const user = aUser();

const change = {
  id: "cr1",
  request_id: "rq1",
  actor_kind: "user",
  actor_id: "u-ana",
  actor_name: "Ana Souza",
  action: "party.partner.update",
  entity: "partner",
  entity_id: "p1",
  before: { name: "João da Silva", phone: "+5514999991111" },
  after: { name: "João da Silva", phone: "+5514999992222" },
  occurred_at: "2026-10-14T17:30:07Z",
  anonymized_at: null,
};
const request = {
  id: "rr1",
  request_id: "rq1",
  actor_kind: "user",
  actor_id: "u-ana",
  actor_name: "Ana Souza",
  method: "POST",
  route: "/partners",
  status: 201,
  duration_ms: 42,
  occurred_at: "2026-10-14T17:31:02Z",
  anonymized_at: null,
};
const requestDetail = {
  ...request,
  params: {},
  ip: "177.12.0.1",
  user_agent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/130.0 Safari/537.36",
};

const lost = () => ({
  status: 401,
  body: errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar."),
});
const forbidden = () => ({
  status: 403,
  body: errorBody("forbidden", "Você não tem permissão para esta ação."),
});

const requestsReader = aCompany({
  id: "c3",
  name: "Fazenda Boa Vista",
  kind: "farm",
  document: "52998224725",
  membership: { member_id: "m3", role: "restricted", permissions: ["request_record:read"], effective_permissions: ["request_record:read"] },
});

function handlers(extra: Handlers = {}): Handlers {
  return {
    ...signedIn({ user, companies: [owner, requestsReader] }),
    "GET /change-records": () => ({ status: 200, body: pageOf([change], 20) }),
    "GET /change-records/*": () => ({ status: 200, body: { data: change } }),
    "GET /request-records": () => ({ status: 200, body: pageOf([request], 20) }),
    "GET /request-records/*": () => ({ status: 200, body: { data: requestDetail } }),
    "GET /members": () => ({ status: 200, body: pageOf([]) }),
    "GET /integration-keys": () => ({ status: 200, body: pageOf([]) }),
    ...extra,
  };
}

async function open(page: Page, path: string, extra: Handlers = {}, companyId = owner.id) {
  await storeActiveCompany(page, companyId);
  const calls = await mockApi(page, sessionEndsOnUnauthorized(handlers(extra)));
  await page.goto(path);
  await waitForHydration(page);
  return calls;
}

test.describe("Auditoria and the session", () => {
  test("sends a 401 on the changes to /entrar and keeps the path to come back", async ({ page }) => {
    await open(page, "/auditoria/alteracoes", { "GET /change-records": lost });

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Fauditoria%2Falteracoes&motivo=sessao$/);
  });

  test("sends a 401 on the requests to /entrar and keeps the filters in the way back", async ({ page }) => {
    await open(page, "/auditoria/requisicoes?resultado=403", { "GET /request-records": lost });

    await expect(page).toHaveURL(
      /\/entrar\?retorno=%2Fauditoria%2Frequisicoes%3Fresultado%3D403&motivo=sessao$/,
    );
  });

  test("sends a 401 on one change to /entrar with the address of that change", async ({ page }) => {
    await open(page, "/auditoria/alteracoes/cr1", { "GET /change-records/*": lost });

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Fauditoria%2Falteracoes%2Fcr1&motivo=sessao$/);
  });

  test("sends a 401 on one request to /entrar with the address of that request", async ({ page }) => {
    await open(page, "/auditoria/requisicoes/rr1", { "GET /request-records/*": lost });

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Fauditoria%2Frequisicoes%2Frr1&motivo=sessao$/);
  });

  for (const [name, path, extra] of [
    ["the changes", "/auditoria/alteracoes", { "GET /change-records": forbidden }],
    ["one change", "/auditoria/alteracoes/cr1", { "GET /change-records/*": forbidden }],
    ["the requests", "/auditoria/requisicoes", { "GET /request-records": forbidden }],
    ["one request", "/auditoria/requisicoes/rr1", { "GET /request-records/*": forbidden }],
  ] as const) {
    test(`shows the forbidden state on a 403 from ${name}`, { tag: "@visual" }, async ({ page }) => {
      await open(page, path, extra);

      await expect(page.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeVisible();
      expect(await wcagViolations(page)).toEqual([]);
    });
  }

  test("keeps a reader of requests out of the changes without asking the API", { tag: "@visual" }, async ({ page }) => {
    const calls = await open(page, "/auditoria/alteracoes", {}, requestsReader.id);

    await expect(page.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeVisible();
    expect(calls.filter((call) => call.includes("/change-records"))).toEqual([]);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("lets a reader of requests open a request but offers no link to its changes", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/auditoria/requisicoes", {}, requestsReader.id);

    await page.getByRole("link", { name: "Envio" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Envio de /partners" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Ver as alterações feitas por esta requisição" })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows a server failure on the changes with a retry that loads them", { tag: "@visual" }, async ({ page }) => {
    let calls = 0;
    await open(page, "/auditoria/alteracoes", {
      "GET /change-records": () => {
        calls += 1;
        return calls <= 3
          ? { status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") }
          : { status: 200, body: pageOf([change], 20) };
      },
    });

    // A 500 is retried twice (lib/query-client.ts shouldRetry, 1 s + 2 s backoff) before the error shows.
    await expect(page.getByText("Erro interno. Tente novamente.")).toBeVisible({ timeout: 15_000 });
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("button", { name: "Tentar de novo" }).click();
    await expect(page.getByRole("link", { name: "Alteração de parceiro" })).toBeVisible();
  });

  test("shows a server failure on one request with a retry that loads it", async ({ page }) => {
    let calls = 0;
    await open(page, "/auditoria/requisicoes/rr1", {
      "GET /request-records/*": () => {
        calls += 1;
        return calls <= 3
          ? { status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") }
          : { status: 200, body: { data: requestDetail } };
      },
    });

    // A 500 is retried twice (lib/query-client.ts shouldRetry, 1 s + 2 s backoff) before the error shows.
    await expect(page.getByText("Erro interno. Tente novamente.")).toBeVisible({ timeout: 15_000 });
    await page.getByRole("button", { name: "Tentar de novo" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Envio de /partners" })).toBeVisible();
  });

  test("shows the API's message when the period is refused, and keeps the filters", async ({ page }) => {
    await open(page, "/auditoria/alteracoes?periodo=30d&entidade=partner", {
      "GET /change-records": () => ({
        status: 422,
        body: errorBody("invalid", "A data final não pode ser antes da inicial.", "to"),
      }),
    });

    await expect(page.getByText("A data final não pode ser antes da inicial.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Período: Últimos 30 dias" })).toBeVisible();
    await expect(page.getByRole("combobox", { name: "Registro: Parceiro" }).or(page.getByRole("button", { name: /^Filtros/ }))).toBeVisible();
  });
});
