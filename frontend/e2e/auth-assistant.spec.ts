import { expect, test, type Page } from "@playwright/test";

import { aCompany, aMember, aUser, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { tabTo } from "./support/keyboard";
import {
  API_URL,
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const REQUEST_ID = "01960000-0000-7000-8000-00000000aa01";
const CONSENT_URL = `/conectar-assistente?request=${REQUEST_ID}&redirect_uri=https%3A%2F%2Fevil.example%2Fsteal`;
const ALLOW_REDIRECT = "https://claude.ai/api/mcp/auth_callback?code=abc&state=xyz";
const DENY_REDIRECT = "https://claude.ai/api/mcp/auth_callback?error=access_denied&state=xyz";
const ME = aUser({ name: "Ana Souza" });

const companies = [
  { id: "c1", name: "Cerealista Boa Safra", owner: true, assistant_enabled: true },
  { id: "c2", name: "Fazenda Três Marias", owner: false, assistant_enabled: true },
  { id: "c3", name: "Armazém Norte", owner: false, assistant_enabled: false },
];

function authorization(list = companies, scopes = ["read"]) {
  return {
    id: REQUEST_ID,
    client: { id: "https://claude.ai/oauth/mcp-oauth-client-metadata", name: "Claude", redirect_host: "claude.ai" },
    companies: list,
    scopes,
    expires_at: "2099-10-26T12:10:00Z",
  };
}

function consentApi(overrides: Handlers = {}, list = companies): Handlers {
  return {
    ...signedIn({ user: ME }),
    "GET /auth/assistant/authorizations/*": () => ({ status: 200, body: { data: authorization(list) } }),
    "POST /auth/assistant/authorizations/*/consent": () => ({
      status: 200,
      body: { data: { redirect_to: ALLOW_REDIRECT } },
    }),
    "POST /auth/assistant/authorizations/*/deny": () => ({
      status: 200,
      body: { data: { redirect_to: DENY_REDIRECT } },
    }),
    ...overrides,
  };
}

async function catchExternal(page: Page): Promise<string[]> {
  const visited: string[] = [];
  for (const host of ["https://claude.ai/**", "https://evil.example/**"]) {
    await page.route(host, async (route) => {
      visited.push(route.request().url());
      await route.fulfill({ status: 200, contentType: "text/html", body: "<html><body>fora</body></html>" });
    });
  }
  return visited;
}

test.describe("Conectar o assistente", () => {
  test("is accessible, starts on the heading, and follows Tab order radios, Cancelar, Permitir", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, consentApi());
    await page.goto(CONSENT_URL);

    const heading = page.getByRole("heading", { level: 1, name: "Conectar o Claude ao SCVC Sistemas" });
    await expect(heading).toBeFocused();
    await expect(page).toHaveTitle("Conectar o assistente · SCVC Sistemas");
    await expect(page.getByRole("radio", { name: "Cerealista Boa Safra" })).toBeChecked();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    const order: string[] = [];
    for (let stop = 0; stop < 8; stop += 1) {
      await page.keyboard.press("Tab");
      order.push(
        await page.evaluate(() => {
          const element = document.activeElement as HTMLElement | null;
          return `${element?.getAttribute("role") ?? element?.tagName.toLowerCase()}:${element?.textContent?.trim() ?? ""}`;
        }),
      );
    }
    const radio = order.findIndex((stop) => stop.startsWith("radio:"));
    const cancel = order.indexOf("button:Cancelar");
    const allow = order.indexOf("button:Permitir");
    expect(radio).toBeGreaterThanOrEqual(0);
    expect(cancel).toBeGreaterThan(radio);
    expect(allow).toBeGreaterThan(cancel);
  });

  test("allows with the keyboard and leaves only for the API's redirect_to, never the URL's", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const visited = await catchExternal(page);
    await mockApi(page, consentApi());
    await page.goto(CONSENT_URL);

    const merchant = page.getByRole("radio", { name: "Cerealista Boa Safra" });
    await tabTo(page, merchant);
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("radio", { name: "Fazenda Três Marias" })).toBeChecked();
    await tabTo(page, page.getByRole("button", { name: "Permitir" }));
    await page.keyboard.press("Enter");

    await page.waitForURL(ALLOW_REDIRECT);
    expect(visited).toEqual([ALLOW_REDIRECT]);
  });

  test("chooses the partners and accounts scope with the keyboard and sends it", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await catchExternal(page);
    const sent: unknown[] = [];
    await mockApi(
      page,
      consentApi({
        "GET /auth/assistant/authorizations/*": () => ({
          status: 200,
          body: { data: authorization(companies, ["read", "partners_titles"]) },
        }),
        "POST /auth/assistant/authorizations/*/consent": (request) => {
          sent.push(request.postDataJSON());
          return { status: 200, body: { data: { redirect_to: ALLOW_REDIRECT } } };
        },
      }),
    );
    await page.goto(CONSENT_URL);

    const scopes = page.getByRole("radiogroup", { name: "O que o assistente pode fazer" });
    const read = scopes.getByRole("radio", { name: "Somente consultar" });
    await expect(read).toBeChecked();
    await expect(page.getByText("Nunca remove nem faz baixa")).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);

    await tabTo(page, read);
    await page.keyboard.press("ArrowDown");
    await expect(scopes.getByRole("radio", { name: "Consultar e cadastrar parceiros e contas" })).toBeChecked();
    await expect(page.getByRole("listitem").filter({ hasText: "Nunca remove nem faz baixa" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await tabTo(page, page.getByRole("button", { name: "Permitir" }));
    await page.keyboard.press("Enter");
    await page.waitForURL(ALLOW_REDIRECT);
    expect(sent).toEqual([{ company_id: "c1", scope: "partners_titles" }]);
  });

  test("Cancelar leaves for the API's refusal redirect", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const visited = await catchExternal(page);
    await mockApi(page, consentApi());
    await page.goto(CONSENT_URL);

    await page.getByRole("button", { name: "Cancelar" }).click();
    await page.waitForURL(DENY_REDIRECT);
    expect(visited).toEqual([DENY_REDIRECT]);
  });

  test("shows an expired request as no longer valid, with nothing that redirects", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const visited = await catchExternal(page);
    await mockApi(
      page,
      consentApi({
        "GET /auth/assistant/authorizations/*": () => ({
          status: 404,
          body: errorBody("not_found", "Registro não encontrado."),
        }),
      }),
    );
    await page.goto(CONSENT_URL);

    await expect(page.getByText("Este pedido não vale mais")).toBeVisible();
    await expect(page.getByText("Volte ao Claude e toque em Conectar de novo.")).toBeVisible();
    await expect(page.getByRole("main").getByRole("button")).toHaveCount(0);
    await expect(page.getByRole("main").getByRole("link")).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
    expect(visited).toEqual([]);
  });

  test("explains when no company has the assistant enabled", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, consentApi({}, companies.map((company) => ({ ...company, assistant_enabled: false }))));
    await page.goto(CONSENT_URL);

    await expect(page.getByText("Nenhuma companhia liberada")).toBeVisible();
    await expect(
      page.getByText("O dono da companhia precisa ativar o assistente antes de você conectar."),
    ).toBeVisible();
    await expect(page.getByRole("button", { name: "Permitir" })).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Cancelar" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("tells a person with no company to create one, without sending them to the company picker", async ({ page }) => {
    await mockApi(page, { ...consentApi({}, []), ...signedIn({ user: ME, companies: [] }), "GET /auth/assistant/authorizations/*": () => ({ status: 200, body: { data: authorization([]) } }) });
    await page.goto(CONSENT_URL);

    await expect(page.getByText("Você ainda não faz parte de uma companhia.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Criar uma companhia" })).toHaveAttribute("href", "/companhias/nova");
    await expect(page).toHaveURL(/\/conectar-assistente\?request=/);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("keeps the person on the page when the company was disabled meanwhile (409)", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    let disabled = false;
    await mockApi(
      page,
      consentApi({
        "GET /auth/assistant/authorizations/*": () => ({
          status: 200,
          body: {
            data: authorization(
              companies.map((company) => (disabled && company.id === "c1" ? { ...company, assistant_enabled: false } : company)),
            ),
          },
        }),
        "POST /auth/assistant/authorizations/*/consent": () => {
          disabled = true;
          return {
            status: 409,
            body: errorBody("assistant_disabled", "O assistente foi desativado nesta companhia. Escolha outra."),
          };
        },
      }),
    );
    await page.goto(CONSENT_URL);

    await page.getByRole("button", { name: "Permitir" }).click();
    await expect(
      page.getByRole("alert").filter({ hasText: "O assistente foi desativado nesta companhia. Escolha outra." }),
    ).toBeVisible();
    await expect(page.getByRole("radio", { name: /Cerealista Boa Safra/ })).toBeDisabled();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("stacks the buttons with Permitir on top at phone width", async ({ page }, testInfo) => {
    test.skip(testInfo.project.name !== "mobile", "phone layout only");
    await storeActiveCompany(page, owner.id);
    await mockApi(page, consentApi());
    await page.goto(CONSENT_URL);

    const allow = await page.getByRole("button", { name: "Permitir" }).boundingBox();
    const cancel = await page.getByRole("button", { name: "Cancelar" }).boundingBox();
    expect(allow && cancel && allow.y < cancel.y).toBe(true);
    expect(allow?.height).toBeGreaterThanOrEqual(44);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});

const MEMBER_ID = "01960000-0000-7000-8000-000000000002";

function aConnection(overrides: Record<string, unknown> = {}) {
  return {
    id: "01960000-0000-7000-8000-0000000000e1",
    client_name: "Claude",
    user_id: MEMBER_ID,
    scope: "read",
    created_at: "2026-10-10T13:00:00Z",
    last_used_at: "2026-10-20T11:12:00Z",
    revoked_at: null,
    ...overrides,
  };
}

function connectionsApi(enabledCompany = aCompany({ id: "c1", assistant_enabled: true })): Handlers {
  let connections = [
    aConnection(),
    aConnection({ id: "01960000-0000-7000-8000-0000000000e2", user_id: ME.id, last_used_at: null }),
  ];
  return {
    ...signedIn({ user: ME, companies: [enabledCompany] }),
    "GET /members": () => ({
      status: 200,
      body: pageOf([aMember({ user_id: MEMBER_ID, name: "Beto Lima" }), aMember({ id: "m0", user_id: ME.id, name: ME.name })]),
    }),
    "GET /assistant-connections": (request) => {
      const view = new URL(request.url()).searchParams.get("view");
      const list = view === "company" ? connections : connections.filter((item) => item.user_id === ME.id);
      return { status: 200, body: pageOf(list) };
    },
    "DELETE /assistant-connections/*": (_request, [id]) => {
      const removed = connections.find((item) => item.id === id);
      connections = connections.filter((item) => item.id !== id);
      return { status: 200, body: { data: { ...removed, revoked_at: "2026-10-27T10:00:00Z" } } };
    },
  };
}

test.describe("Assistentes conectados", () => {
  test("shows the owner's company tab, revokes with the keyboard, and stays accessible", async ({ page }) => {
    await storeActiveCompany(page, "c1");
    await mockApi(page, connectionsApi());
    await page.goto("/assistentes");

    await expect(page).toHaveTitle("Assistentes conectados · SCVC Sistemas");
    await expect(page.getByText("Nunca usado").first()).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await tabTo(page, page.getByRole("tab", { name: "Meus" }));
    await page.keyboard.press("ArrowRight");
    await expect(page.getByRole("tab", { name: "Da companhia" })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/ver=companhia/);
    await expect(page.getByText("Beto Lima").first()).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    const revoke = page.getByRole("button", { name: "Revogar o assistente de Beto Lima" });
    await tabTo(page, revoke);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("alertdialog", { name: "Revogar o assistente de Beto Lima?" });
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await tabTo(page, dialog.getByRole("button", { name: "Revogar" }));
    await page.keyboard.press("Enter");

    await expect(page.getByText("Assistente revogado.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Revogar o assistente de Beto Lima" })).toHaveCount(0);
    await expect(page.getByRole("button", { name: /^Revogar o assistente Claude, conectado em/ })).toBeFocused();
  });

  test("warns that the assistant is off for the company", async ({ page }) => {
    await storeActiveCompany(page, "c1");
    await mockApi(page, connectionsApi(aCompany({ id: "c1", assistant_enabled: false })));
    await page.goto("/assistentes");

    await expect(
      page.getByText("O assistente está desativado nesta companhia. Nenhuma conexão funciona."),
    ).toBeVisible();
    await expect(page.getByRole("link", { name: "Ativar em Dados da companhia" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });
});

test.describe("Assistente de IA em Dados da companhia", () => {
  test("enables after the notice with the keyboard and returns focus to Desativar", async ({ page }) => {
    let company = aCompany({ id: "c1", assistant_enabled: false });
    await storeActiveCompany(page, "c1");
    await mockApi(page, {
      ...signedIn({ user: ME, companies: [company] }),
      "GET /company": () => ({ status: 200, body: { data: company } }),
      "GET /assistant-connections": () => ({ status: 200, body: pageOf([]) }),
    });
    await page.route(`${API_URL}/company/assistant`, async (route) => {
      const request = route.request();
      const cors = {
        "access-control-allow-origin": request.headers().origin ?? "",
        "access-control-allow-credentials": "true",
        "access-control-allow-headers": "content-type, x-company-id",
        "access-control-allow-methods": "PUT, OPTIONS",
      };
      if (request.method() === "OPTIONS") return route.fulfill({ status: 204, headers: cors });
      company = { ...company, assistant_enabled: (request.postDataJSON() as { enabled: boolean }).enabled };
      return route.fulfill({
        status: 200,
        headers: { ...cors, "content-type": "application/json" },
        body: JSON.stringify({ data: company }),
      });
    });
    await page.goto("/companhia");

    const section = page.getByRole("region", { name: /Assistente de IA/ });
    await expect(section.getByText("Desativado")).toBeVisible();
    const enable = section.getByRole("button", { name: "Ativar o assistente" });
    await tabTo(page, enable);
    await page.keyboard.press("Enter");

    const dialog = page.getByRole("dialog", { name: "Ativar o assistente de IA?" });
    const acknowledge = dialog.getByRole("checkbox", {
      name: "Entendi que os dados vão para o provedor de IA de cada membro que conectar.",
    });
    await expect(acknowledge).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);

    await tabTo(page, dialog.getByRole("button", { name: "Ativar o assistente" }));
    await page.keyboard.press("Enter");
    await expect(dialog.getByRole("alert")).toHaveText("Marque para ativar.");
    await expect(acknowledge).toBeFocused();
    await page.keyboard.press("Space");
    await tabTo(page, dialog.getByRole("button", { name: "Ativar o assistente" }));
    await page.keyboard.press("Enter");

    await expect(page.getByText("Assistente ativado.")).toBeVisible();
    await expect(section.getByText("Ativado", { exact: true })).toBeVisible();
    await expect(section.getByRole("button", { name: "Desativar o assistente" })).toBeFocused({ timeout: 2_000 });
    expect(await wcagViolations(page)).toEqual([]);
  });
});
