import { expect, test } from "@playwright/test";

import { aCompany, aSession, aUser, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { farm, mockApi, owner, signedIn, signedOut, storeActiveCompany } from "./support/mock-api";
import { tabTo } from "./support/keyboard";

const restrictedA = aCompany({
  id: "c3",
  name: "Fazenda Alvorada",
  kind: "farm",
  document: "52998224725",
  membership: { member_id: "m3", role: "restricted", permissions: [], effective_permissions: [] },
});
const restrictedB = aCompany({
  id: "c4",
  name: "Fazenda Boa Vista",
  kind: "farm",
  document: "11222333000181",
  membership: { member_id: "m4", role: "restricted", permissions: [], effective_permissions: [] },
});

const activeCompanyId = (page: import("@playwright/test").Page) =>
  page.evaluate(() => window.sessionStorage.getItem("active_company_id") || null);

test.describe("The session and the active company", () => {
  test("sends a lost session to /entrar and brings the person back to the same page after the code", async ({
    page,
  }) => {
    let loggedIn = false;
    const handlers = signedIn({ companies: [restrictedA] });
    const lost = () => ({
      status: 401,
      body: errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar."),
    });
    await storeActiveCompany(page, restrictedA.id);
    await mockApi(page, {
      ...handlers,
      "GET /me": (request, params) => (loggedIn ? handlers["GET /me"](request, params) : lost()),
      "GET /companies": (request, params) => (loggedIn ? handlers["GET /companies"](request, params) : lost()),
      "GET /company": (request, params) => (loggedIn ? handlers["GET /company"](request, params) : lost()),
      "GET /auth/sessions": () =>
        loggedIn ? { status: 200, body: pageOf([aSession()]) } : lost(),
      "POST /auth/codes": () => ({ status: 202, body: { data: { status: "accepted" } } }),
      "POST /auth/sessions": () => {
        loggedIn = true;
        return { status: 201, body: { data: aSession() } };
      },
    });

    await page.goto("/perfil/sessoes");

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Fperfil%2Fsessoes&motivo=sessao$/);
    await expect(page.getByRole("status")).toContainText("Sua sessão terminou. Entre de novo para continuar.");
    await waitForHydration(page);
    await page.getByRole("textbox", { name: "E-mail ou celular" }).fill("ana@fazenda.com.br");
    await page.getByRole("button", { name: "Receber código" }).click();
    await expect(page).toHaveURL(/\/confirmar\?retorno=%2Fperfil%2Fsessoes$/);
    await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("012345");

    await expect(page).toHaveURL(/\/perfil\/sessoes$/);
    await expect(page.getByRole("heading", { level: 1, name: "Minhas sessões" })).toBeVisible();
    await expect(page.locator("header").getByRole("button", { name: /Fazenda Alvorada/ })).toBeVisible();
  });

  test("opens the company picker on company_required, chooses with the keyboard, and loads the page again", { tag: "@visual" }, async ({
    page,
  }) => {
    await storeActiveCompany(page, owner.id);
    const handlers = signedIn({ companies: [owner, farm] });
    await mockApi(page, {
      ...handlers,
      "GET /company": (request, params) =>
        request.headers()["x-company-id"] === farm.id
          ? handlers["GET /company"](request, params)
          : { status: 400, body: errorBody("company_required", "Escolha a companhia para continuar.") },
    });

    await page.goto("/companhia");

    const dialog = page.getByRole("dialog", { name: "Escolha a companhia" });
    await expect(dialog).toBeVisible();
    await expect(dialog).toHaveAccessibleDescription("Selecione a companhia para continuar.");
    await expect(dialog.getByRole("button", { name: "Abrir Cerealista Boa Safra, Cerealista, Dono" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);

    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Abrir Fazenda Santa Luzia, Fazenda, Restringido" })).toBeFocused();
    await page.keyboard.press("Enter");

    await expect(dialog).toBeHidden();
    await expect(page.getByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeVisible();
    await expect.poll(() => activeCompanyId(page)).toBe(farm.id);
  });

  test("drops a stored company that is no longer listed and asks again, keeping the page that was open", async ({
    page,
  }) => {
    await storeActiveCompany(page, "gone");
    await mockApi(page, signedIn({ companies: [owner, farm] }));

    await page.goto("/companhia");

    await expect(page).toHaveURL(/\/companhias\?retorno=%2Fcompanhia$/);
    await expect.poll(() => activeCompanyId(page)).toBeNull();
    await page.getByRole("button", { name: /Abrir Fazenda Santa Luzia/ }).click();
    await expect(page).toHaveURL(/\/companhia$/);
    await expect.poll(() => activeCompanyId(page)).toBe(farm.id);
  });

  test("switches the company from the keyboard, announces it, and goes to the home of the new one", { tag: "@visual" }, async ({
    page,
  }) => {
    await storeActiveCompany(page, restrictedA.id);
    await mockApi(page, signedIn({ companies: [restrictedA, restrictedB] }));
    await page.goto("/companhia");
    await waitForHydration(page);
    const switcher = page.locator("header").getByRole("button", { name: /Fazenda Alvorada/ });

    await tabTo(page, switcher);
    await page.keyboard.press("Enter");
    const current = page.getByRole("button", { name: /^Fazenda Alvorada Fazenda ·/ });
    await expect(current).toBeFocused();
    await expect(current).toHaveAttribute("aria-current", "true");
    expect(await wcagViolations(page)).toEqual([]);
    await page.keyboard.press("Tab");
    await expect(page.getByRole("button", { name: /^Fazenda Boa Vista Fazenda ·/ })).toBeFocused();
    await page.keyboard.press("Enter");

    await expect(page.locator("header").getByRole("button", { name: /Fazenda Boa Vista/ })).toBeVisible();
    await expect(page.locator("header [aria-live=polite]")).toHaveText("Companhia ativa: Fazenda Boa Vista");
    await expect(page).toHaveURL(/\/tarefas\/minhas$/);
    await expect.poll(() => activeCompanyId(page)).toBe(restrictedB.id);
  });

  test("shows the new name in the user menu after the profile is saved", async ({ page }) => {
    let user = aUser();
    const handlers = signedIn({ companies: [restrictedA] });
    await storeActiveCompany(page, restrictedA.id);
    await mockApi(page, {
      ...handlers,
      "GET /me": () => ({ status: 200, body: { data: user } }),
      "PATCH /me": (request) => {
        user = aUser({ name: (request.postDataJSON() as { name: string }).name });
        return { status: 200, body: { data: user } };
      },
    });
    await page.goto("/perfil");
    await waitForHydration(page);
    await expect(page.locator("header").getByRole("button", { name: "Luan" })).toBeVisible();

    await page.getByRole("textbox", { name: "Nome" }).fill("Mariana Souza");
    await page.getByRole("button", { name: "Salvar" }).click();

    await expect(page.getByText("Alterações salvas.")).toBeVisible();
    await expect(page.locator("header").getByRole("button", { name: "Mariana" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Salvar" })).toBeDisabled();
  });

  test("shows the person without companies the profile in the Bare layout and signs out with the keyboard", async ({
    page,
  }) => {
    await mockApi(page, signedIn({ companies: [] }));
    await page.goto("/perfil");
    await waitForHydration(page);
    await expect(page.getByRole("heading", { level: 1, name: "Meu perfil" })).toBeVisible();

    await tabTo(page, page.locator("header").getByRole("button", { name: "Luan" }));
    await page.keyboard.press("Enter");
    await expect(page.getByRole("menuitem", { name: "Meu perfil" })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("menuitem", { name: "Minhas sessões" })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("menuitem", { name: "Licenças de terceiros" })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("menuitem", { name: "Sair" })).toBeFocused();
    await page.keyboard.press("Enter");

    await expect(page).toHaveURL(/\/entrar$/);
  });
});

test.describe("Sign-in redirects", () => {
  test("sends a person who is already signed in from /entrar to the picker", async ({ page }) => {
    await mockApi(page, signedIn());
    await page.goto("/entrar");

    await expect(page).toHaveURL(/\/companhias$/);
  });

  test("keeps retorno through the sign-up and sign-in links", async ({ page }) => {
    await mockApi(page, signedOut);
    await page.goto("/entrar?retorno=%2Fperfil");
    await expect(page.getByRole("link", { name: "Criar conta" })).toHaveAttribute(
      "href",
      "/cadastro?retorno=%2Fperfil",
    );

    await page.goto("/cadastro?retorno=%2Fperfil");
    await expect(page.getByRole("link", { name: "Entrar" })).toHaveAttribute("href", "/entrar?retorno=%2Fperfil");
  });

  test("ignores a retorno that is not a path of this app", async ({ page }) => {
    await mockApi(page, signedOut);
    await page.goto("/entrar?retorno=%2F%2Fevil.example%2Fx");

    await expect(page.getByRole("link", { name: "Criar conta" })).toHaveAttribute("href", "/cadastro");
  });
});

test.describe("A first click on a link or button right after the page opens", () => {
  test("goes from /entrar to /cadastro at the first click on Criar conta", async ({ page }) => {
    await mockApi(page, signedOut);
    await page.goto("/entrar");
    await waitForHydration(page);

    await page.getByRole("link", { name: "Criar conta" }).click({ delay: 120 });

    await expect(page).toHaveURL(/\/cadastro$/);
  });

  test("goes from /cadastro to /entrar at the first click on Entrar", async ({ page }) => {
    await mockApi(page, signedOut);
    await page.goto("/cadastro");
    await waitForHydration(page);

    await page.getByRole("link", { name: "Entrar" }).click({ delay: 120 });

    await expect(page).toHaveURL(/\/entrar$/);
  });

  test("leaves /companhias/nova at the first click on Cancelar of an empty form", async ({ page }) => {
    await mockApi(page, signedIn({ companies: [] }));
    await page.goto("/companhias/nova");
    await waitForHydration(page);

    await page.getByRole("button", { name: "Cancelar" }).click({ delay: 120 });

    await expect(page).toHaveURL(/\/companhias$/);
  });
});
