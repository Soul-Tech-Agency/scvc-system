import { expect, test } from "@playwright/test";

import { aCompany, aSession, aUser, errorBody } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, signedIn, signedOut } from "./support/mock-api";

const restricted = aCompany({
  id: "c9",
  name: "Fazenda Santa Luzia",
  kind: "farm",
  membership: { member_id: "m9", role: "restricted", permissions: [], effective_permissions: [] },
});

test.describe("Entrar", () => {
  test("is accessible, explains the reason, and sends the code", { tag: "@visual" }, async ({ page }) => {
    await mockApi(page, {
      ...signedOut,
      "POST /auth/codes": () => ({ status: 202, body: { data: { status: "accepted" } } }),
    });
    await page.goto("/entrar?motivo=sessao");

    await expect(page).toHaveTitle("Entrar · SCVC Sistemas");
    await expect(page.getByRole("heading", { level: 1, name: "Entrar" })).toBeVisible();
    await expect(page.getByRole("status")).toContainText("Sua sessão terminou.");
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.getByRole("button", { name: "Receber código" }).click();
    await expect(page.getByText("Informe seu e-mail ou celular.", { exact: true })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByRole("textbox", { name: "E-mail ou celular" }).fill("14999991111");
    await expect(page.getByText("O código será enviado por WhatsApp.")).toBeVisible();
    await page.getByRole("button", { name: "Receber código" }).click();

    await expect(page).toHaveURL(/\/confirmar$/);
    await expect(page.getByText("Se (14) 99999-1111 tiver uma conta")).toBeVisible();
  });

  test("shows a 429 in an alert", { tag: "@visual" }, async ({ page }) => {
    await mockApi(page, {
      ...signedOut,
      "POST /auth/codes": () => ({
        status: 429,
        body: errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto."),
      }),
    });
    await page.goto("/entrar");

    await page.getByRole("textbox", { name: "E-mail ou celular" }).fill("ana@fazenda.com.br");
    await page.getByRole("button", { name: "Receber código" }).click();

    await expect(page.locator("[data-slot=alert][role=alert]")).toContainText("Muitas tentativas. Aguarde um minuto.");
    expect(await wcagViolations(page)).toEqual([]);
  });
});

test.describe("Confirmar o código", () => {
  test("enters with the code and opens the only company on its first menu item", { tag: "@visual" }, async ({ page }) => {
    let loggedIn = false;
    const afterLogin = signedIn({ companies: [restricted] });
    await mockApi(page, {
      ...afterLogin,
      "GET /me": (request, params) =>
        loggedIn ? afterLogin["GET /me"](request, params) : signedOut["GET /me"](request, params),
      "POST /auth/codes": () => ({ status: 202, body: { data: { status: "accepted" } } }),
      "POST /auth/sessions": () => {
        loggedIn = true;
        return { status: 201, body: { data: aSession() } };
      },
    });
    await page.goto("/entrar");
    await page.getByRole("textbox", { name: "E-mail ou celular" }).fill("ana@fazenda.com.br");
    await page.getByRole("button", { name: "Receber código" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Digite o código" })).toBeVisible();
    await expect(page.getByText(/Pedir novo código em \d:\d\d/).first()).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("012345");

    await expect(page).toHaveURL(/\/inicio$/);
    await expect(page.getByRole("heading", { level: 1, name: "Início" })).toBeVisible();
  });

  test("clears the slots and explains a wrong code", { tag: "@visual" }, async ({ page }) => {
    await mockApi(page, {
      ...signedOut,
      "POST /auth/sessions": () => ({
        status: 422,
        body: errorBody(
          "invalid_code",
          "Código incorreto ou vencido. Confira os números ou peça um novo código.",
        ),
      }),
    });
    await page.goto("/confirmar");

    await expect(page.getByRole("textbox", { name: "E-mail ou celular" })).toBeVisible();
    await page.getByRole("textbox", { name: "E-mail ou celular" }).fill("ana@fazenda.com.br");
    await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("000000");

    await expect(page.getByText("Código incorreto ou vencido.", { exact: false })).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Código de 6 dígitos" })).toHaveValue("");
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});

test.describe("Criar conta", () => {
  test("is accessible, places a taken e-mail under its field, and goes to the code", { tag: "@visual" }, async ({ page }) => {
    let attempts = 0;
    await mockApi(page, {
      ...signedOut,
      "POST /users": () => {
        attempts += 1;
        return attempts === 1
          ? { status: 409, body: errorBody("email_in_use", "Este e-mail já está em uso por outra conta.") }
          : { status: 201, body: { data: aUser({ confirmed_at: null }) } };
      },
    });
    await page.goto("/cadastro");

    await expect(page).toHaveTitle("Criar conta · SCVC Sistemas");
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.getByRole("button", { name: "Criar conta" }).click();
    await expect(page.getByText("Informe seu nome.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByRole("textbox", { name: "Nome completo" }).fill("Ana Souza");
    await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill("52998224725");
    await page.getByRole("textbox", { name: "E-mail" }).fill("ana@fazenda.com.br");
    await page.getByRole("textbox", { name: "Celular" }).fill("14999991111");
    await page.getByRole("button", { name: "Criar conta" }).click();

    await expect(page.getByText("Este e-mail já está em uso por outra conta.")).toBeVisible();
    await expect(page.getByRole("textbox", { name: "E-mail" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByRole("button", { name: "Criar conta" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Confirme seu cadastro" })).toBeVisible();
    await expect(page.getByRole("button", { name: /Receber por/ })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
  });
});

test.describe("The forms while the page loads", () => {
  const screens = [
    { path: "/entrar", button: "Receber código", typed: { "E-mail ou celular": "ana@fazenda.com.br" } },
    {
      path: "/cadastro",
      button: "Criar conta",
      typed: { "Nome completo": "Ana Souza", "CPF ou CNPJ": "529.982.247-25", Celular: "(14) 99999-1111", "E-mail": "ana@fazenda.com.br" },
    },
    {
      path: "/confirmar",
      button: "Entrar",
      typed: { "E-mail ou celular": "ana@fazenda.com.br", "Código de 6 dígitos": "12345" },
    },
  ];

  for (const { path, button, typed } of screens) {
    test(`${path} keeps what was typed and stays on the page`, async ({ page }) => {
      await mockApi(page, signedOut);
      let ready = () => {};
      const loaded = new Promise<void>((resolve) => {
        ready = resolve;
      });
      await page.route(/\/_next\/static\/.*\.js/, async (route) => {
        await loaded;
        await route.continue();
      });
      await page.goto(path, { waitUntil: "commit" });
      const fields = Object.entries(typed).map(([label, text]) => ({
        field: page.getByRole("textbox", { name: new RegExp(`^${label}`) }),
        text,
      }));
      for (const { field, text } of fields) await field.fill(text);
      await page.getByRole("button", { name: button, exact: true }).click();
      await page.waitForTimeout(300);
      expect(new URL(page.url()).search).toBe("");

      ready();
      await waitForHydration(page);
      await page.waitForTimeout(300);
      for (const { field, text } of fields) await expect(field).toHaveValue(text);
      expect(new URL(page.url()).search).toBe("");
    });
  }
});
