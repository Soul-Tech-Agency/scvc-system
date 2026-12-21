import { expect, test, type Page } from "@playwright/test";

import { aCompany, aMember, aUser, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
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
    multi_company: true,
    replaces_connection: null,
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
  test("is accessible, starts on the heading, and follows Tab order checkboxes, Cancelar, Permitir", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, consentApi());
    await page.goto(CONSENT_URL);

    const heading = page.getByRole("heading", { level: 1, name: "Conectar o Claude ao SCVC Sistemas" });
    await expect(heading).toBeFocused();
    await expect(page).toHaveTitle("Conectar o assistente · SCVC Sistemas");
    await expect(page.getByRole("checkbox", { name: /Cerealista Boa Safra/ })).not.toBeChecked();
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
    const radio = order.findIndex((stop) => stop.startsWith("checkbox:"));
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

    const farm = page.getByRole("checkbox", { name: /Fazenda Três Marias/ });
    await tabTo(page, farm);
    await page.keyboard.press("Space");
    await expect(farm).toBeChecked();
    await tabTo(page, page.getByRole("button", { name: "Permitir" }));
    await page.keyboard.press("Enter");

    await page.waitForURL(ALLOW_REDIRECT);
    expect(visited).toEqual([ALLOW_REDIRECT]);
  });

  test("chooses a scope per company with the keyboard and sends them", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    await storeActiveCompany(page, owner.id);
    await catchExternal(page);
    const sent: unknown[] = [];
    await mockApi(
      page,
      consentApi({
        "GET /auth/assistant/authorizations/*": () => ({
          status: 200,
          body: { data: authorization(companies, ["read", "full"]) },
        }),
        "POST /auth/assistant/authorizations/*/consent": (request) => {
          sent.push(request.postDataJSON());
          return { status: 200, body: { data: { redirect_to: ALLOW_REDIRECT } } };
        },
      }),
    );
    await page.goto(CONSENT_URL);

    const merchant = page.getByRole("checkbox", { name: /Cerealista Boa Safra/ });
    const farm = page.getByRole("checkbox", { name: /Fazenda Três Marias/ });
    await tabTo(page, merchant);
    await page.keyboard.press("Space");
    await tabTo(page, farm);
    await page.keyboard.press("Space");
    const farmScopes = page.getByRole("radiogroup", { name: "O que o assistente pode fazer em Fazenda Três Marias" });
    const farmRead = farmScopes.getByRole("radio", { name: "Somente consultar" });
    await expect(farmRead).toBeChecked();
    await expect(page.getByRole("group", { name: "Dar acesso completo ao assistente" })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);

    await tabTo(page, farmRead);
    await page.keyboard.press("ArrowDown");
    await expect(farmScopes.getByRole("radio", { name: "Acesso completo" })).toBeChecked();
    const consent = page.getByRole("group", { name: "Dar acesso completo ao assistente" });
    await expect(consent).toContainText("Acesso completo em: Fazenda Três Marias.");
    await expect(consent).toContainText("Em Cerealista Boa Safra, o assistente só consulta.");
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await tabTo(page, page.getByRole("button", { name: "Dar acesso completo" }));
    await page.keyboard.press("Enter");
    await page.waitForURL(ALLOW_REDIRECT);
    expect(sent).toEqual([
      {
        companies: [
          { company_id: "c1", scope: "read" },
          { company_id: "c2", scope: "full" },
        ],
      },
    ]);
  });

  test("ticks the companies of the replaced connection with Somente consultar and says it replaces it", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(
      page,
      consentApi({
        "GET /auth/assistant/authorizations/*": () => ({
          status: 200,
          body: {
            data: {
              ...authorization(companies, ["read", "full"]),
              replaces_connection: {
                companies: [{ company_id: "c2", company_name: "Fazenda Três Marias", scope: "full" }],
              },
            },
          },
        }),
      }),
    );
    await page.goto(CONSENT_URL);

    await expect(page.getByText("Substitui a conexão atual deste assistente.")).toBeVisible();
    await expect(page.getByRole("checkbox", { name: /Fazenda Três Marias/ })).toBeChecked();
    await expect(page.getByRole("checkbox", { name: /Cerealista Boa Safra/ })).not.toBeChecked();
    await expect(
      page.getByRole("radiogroup", { name: "O que o assistente pode fazer em Fazenda Três Marias" }).getByRole("radio", { name: "Somente consultar" }),
    ).toBeChecked();
    await expect(page.getByRole("button", { name: "Dar acesso completo" })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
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

  test("shows an expired request as no longer valid, with nothing that redirects", { tag: "@visual" }, async ({ page }) => {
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

  test("explains when no company has the assistant enabled", { tag: "@visual" }, async ({ page }) => {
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

  test("tells a person with no company to create one, without sending them to the company picker", { tag: "@visual" }, async ({ page }) => {
    await mockApi(page, { ...consentApi({}, []), ...signedIn({ user: ME, companies: [] }), "GET /auth/assistant/authorizations/*": () => ({ status: 200, body: { data: authorization([]) } }) });
    await page.goto(CONSENT_URL);

    await expect(page.getByText("Você ainda não faz parte de uma companhia.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Criar uma companhia" })).toHaveAttribute("href", "/companhias/nova");
    await expect(page).toHaveURL(/\/conectar-assistente\?request=/);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("keeps the person on the page when the company was disabled meanwhile (409)", { tag: "@visual" }, async ({ page }) => {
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

    await page.getByRole("checkbox", { name: /Cerealista Boa Safra/ }).check();
    await page.getByRole("button", { name: "Permitir" }).click();
    await expect(
      page
        .getByRole("alert")
        .filter({ hasText: "O assistente foi desativado em Cerealista Boa Safra. Confira a escolha e permita de novo." }),
    ).toBeVisible();
    await expect(
      page.getByText("O assistente não está ativado em Cerealista Boa Safra. Ative em Dados da companhia."),
    ).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("stacks the buttons with Permitir on top at phone width", async ({ page }, testInfo) => {
    test.skip(testInfo.project.name !== "mobile", "phone layout only");
    await storeActiveCompany(page, owner.id);
    await mockApi(page, consentApi());
    await page.goto(CONSENT_URL);

    const allow = page.getByRole("button", { name: "Permitir" });
    const cancel = page.getByRole("button", { name: "Cancelar" });
    await expect(allow).toBeVisible();
    await expect(cancel).toBeVisible();
    await expect
      .poll(async () => {
        const [top, bottom] = [await allow.boundingBox(), await cancel.boundingBox()];
        return Boolean(top && bottom && top.y < bottom.y);
      })
      .toBe(true);
    await expect.poll(async () => (await allow.boundingBox())?.height ?? 0).toBeGreaterThanOrEqual(43.99);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});

const MEMBER_ID = "01960000-0000-7000-8000-000000000002";
const ROW_A = "01960000-0000-7000-8000-0000000000d1";
const ROW_B = "01960000-0000-7000-8000-0000000000d2";
const ROW_C = "01960000-0000-7000-8000-0000000000d3";
const ROW_BETO = "01960000-0000-7000-8000-0000000000d9";

function aRow(overrides: Record<string, unknown> = {}) {
  return {
    row_id: ROW_A,
    company_id: "c1",
    company_name: "Cerealista Boa Safra",
    scope: "full",
    added_at: "2026-10-10T13:00:00Z",
    last_used_at: "2026-10-20T11:12:00Z",
    removed_at: null,
    removed_reason: null,
    ...overrides,
  };
}

type ConnectionFixture = {
  id: string;
  client_name: string;
  user_id: string;
  created_at: string;
  last_used_at: string | null;
  revoked_at: string | null;
  row_id?: string;
  companies?: Record<string, unknown>[];
  [key: string]: unknown;
};

function aConnection(overrides: Record<string, unknown> = {}): ConnectionFixture {
  return {
    id: "01960000-0000-7000-8000-0000000000e1",
    client_name: "Claude",
    user_id: ME.id,
    created_at: "2026-10-10T13:00:00Z",
    last_used_at: "2026-10-20T11:12:00Z",
    revoked_at: null,
    ...overrides,
  };
}

function connectionsApi(enabledCompany = aCompany({ id: "c1", assistant_enabled: true })): Handlers {
  let own = [
    aConnection({
      companies: [
        aRow(),
        aRow({ row_id: ROW_B, company_id: "c2", company_name: "Fazenda Três Marias", scope: "read" }),
        aRow({
          row_id: ROW_C,
          company_id: "c9",
          company_name: null,
          last_used_at: null,
          removed_at: "2026-10-22T10:00:00Z",
          removed_reason: "membership_lost",
        }),
      ],
    }),
  ];
  let company = [
    aConnection({ id: "01960000-0000-7000-8000-0000000000e2", companies: undefined, scope: "full", row_id: ROW_A, other_companies: 1 }),
    aConnection({
      id: "01960000-0000-7000-8000-0000000000e3",
      user_id: MEMBER_ID,
      companies: undefined,
      scope: "read",
      row_id: ROW_BETO,
      last_used_at: null,
      other_companies: 2,
    }),
  ];
  return {
    ...signedIn({ user: ME, companies: [enabledCompany] }),
    "GET /members": () => ({
      status: 200,
      body: pageOf([aMember({ user_id: MEMBER_ID, name: "Beto Lima" }), aMember({ id: "m0", user_id: ME.id, name: ME.name })]),
    }),
    "GET /assistant-connections": (request) => {
      const view = new URL(request.url()).searchParams.get("view");
      return { status: 200, body: pageOf(view === "company" ? company : own) };
    },
    "DELETE /assistant-connections/*/companies/*": (_request, [id, rowId]) => {
      company = company.filter((item) => item.row_id !== rowId);
      own = own.map((item) => ({
        ...item,
        companies: item.companies?.map((row) =>
          row["row_id"] === rowId ? { ...row, removed_at: "2026-10-27T10:00:00Z", removed_reason: "member" } : row,
        ),
      }));
      return { status: 200, body: { data: aConnection({ id }) } };
    },
    "DELETE /assistant-connections/*": (_request, [id]) => {
      own = own.filter((item) => item.id !== id);
      return { status: 200, body: { data: aConnection({ id, revoked_at: "2026-10-27T10:00:00Z" }) } };
    },
  };
}

test.describe("Assistentes conectados", () => {
  test("shows each company of the connection with its scope and the cause of a lost access", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, "c1");
    await mockApi(page, connectionsApi());
    await page.goto("/assistentes");
    await waitForHydration(page);

    await expect(page).toHaveTitle("Assistentes conectados · SCVC Sistemas");
    const block = page.getByRole("region", { name: "Claude, conectado em 10/10/2026" });
    await expect(block.getByText("Cerealista Boa Safra")).toBeVisible();
    await expect(block.getByText("Acesso completo")).toBeVisible();
    await expect(block.getByText("Somente consultar")).toBeVisible();
    await expect(block.getByText("Empresa que você não acessa mais")).toBeVisible();
    await expect(block.getByText("Você saiu da empresa")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("removes one company with the keyboard, then it reads Sem acesso", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    await storeActiveCompany(page, "c1");
    await mockApi(page, connectionsApi());
    await page.goto("/assistentes");
    await waitForHydration(page);

    const remove = page.getByRole("button", {
      name: "Remover Fazenda Três Marias do assistente Claude, conectado em 10/10/2026",
    });
    await tabTo(page, remove);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("alertdialog", { name: "Remover Fazenda Três Marias deste assistente?" });
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await tabTo(page, dialog.getByRole("button", { name: "Remover" }));
    await page.keyboard.press("Enter");

    await expect(page.getByText("Empresa removida do assistente.")).toBeVisible();
    await expect(page.getByText("Removida por você")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("revokes the whole connection", async ({ page }) => {
    await storeActiveCompany(page, "c1");
    await mockApi(page, connectionsApi());
    await page.goto("/assistentes");
    await waitForHydration(page);

    await page.getByRole("button", { name: /^Revogar tudo/ }).click();
    const dialog = page.getByRole("alertdialog", { name: "Revogar o assistente?" });
    await expect(dialog).toContainText("perde o acesso a 2 empresas na hora");
    await dialog.getByRole("button", { name: "Revogar" }).click();

    await expect(page.getByText("Assistente revogado.")).toBeVisible();
    await expect(page.getByText("Nenhum assistente conectado")).toBeVisible();
  });

  test("lets the owner remove only his company from a connection, with a count of the others", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    await storeActiveCompany(page, "c1");
    await mockApi(page, connectionsApi());
    await page.goto("/assistentes?ver=companhia");
    await waitForHydration(page);

    await expect(page.getByText("Beto Lima").first()).toBeVisible();
    await expect(page.getByText("e outras 2 empresas").first()).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    const remove = page.getByRole("button", { name: "Remover o assistente de Beto Lima desta empresa" });
    await tabTo(page, remove);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("alertdialog", { name: "Remover o assistente de Beto Lima desta empresa?" });
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await tabTo(page, dialog.getByRole("button", { name: "Remover" }));
    await page.keyboard.press("Enter");

    await expect(page.getByText("Assistente removido desta empresa.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Remover o assistente de Beto Lima desta empresa" })).toHaveCount(0);
    await expect(page.getByRole("button", { name: /^Remover o assistente de .* desta empresa$/ }).first()).toBeFocused();
  });

  test("warns that the assistant is off for the company", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, "c1");
    await mockApi(page, connectionsApi(aCompany({ id: "c1", assistant_enabled: false })));
    await page.goto("/assistentes");
    await waitForHydration(page);

    await expect(
      page.getByText("O assistente está desativado nesta companhia. Nenhuma conexão funciona."),
    ).toBeVisible();
    await expect(page.getByRole("link", { name: "Ativar em Dados da companhia" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });
});

test.describe("Assistente de IA em Dados da companhia", () => {
  test("enables after the notice with the keyboard and returns focus to Desativar", { tag: "@visual" }, async ({ page }) => {
    test.slow();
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
    await waitForHydration(page);

    const section = page.getByRole("region", { name: /Assistente de IA/ });
    await expect(section.getByText("Desativado")).toBeVisible();
    const enable = section.getByRole("button", { name: "Ativar o assistente" });
    await tabTo(page, enable);
    await page.keyboard.press("Enter");

    const dialog = page.getByRole("dialog", { name: "Ativar o assistente de IA?" });
    const acknowledge = dialog.getByRole("checkbox", {
      name: "Entendi que os dados vão para o provedor de IA de cada membro que conectar, inclusive junto com os de outras companhias dele.",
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
    await expect(section.getByRole("button", { name: "Desativar o assistente" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
  });
});
