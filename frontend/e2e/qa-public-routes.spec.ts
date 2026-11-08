import { expect, test } from "@playwright/test";

import { errorBody } from "@/test/factories";

import { waitForHydration } from "./support/hydration";
import { mockApi, signedIn } from "./support/mock-api";

const lost = () => ({ status: 401, body: errorBody("unauthenticated", "Sua sessão terminou.") });

async function setup(page: import("@playwright/test").Page) {
  const h = signedIn();
  await mockApi(page, {
    ...h,
    "GET /me": () => lost(),
    "GET /companies": () => lost(),
    "GET /company": () => lost(),
    "POST /auth/codes": () => ({ status: 202, body: { data: { status: "accepted" } } }),
  });
}

const contact = (p: import("@playwright/test").Page) => p.getByRole("textbox", { name: "E-mail ou celular" });
const code = (p: import("@playwright/test").Page) => p.getByRole("textbox", { name: "Código de 6 dígitos" });

test("confirm -> Usar outro contato -> Entrar starts empty; new contact gets empty code", async ({ page }) => {
  await setup(page);
  await page.goto("/entrar");
  await waitForHydration(page);
  await contact(page).fill("ana@fazenda.com.br");
  await page.getByRole("button", { name: "Receber código" }).click();
  await expect(page).toHaveURL(/\/confirmar/);
  await expect(page.getByText(/ana@fazenda\.com\.br/)).toBeVisible();
  await code(page).fill("123");
  await page.getByRole("link", { name: "Usar outro contato" }).click();
  await expect(page).toHaveURL(/\/entrar/);
  await expect(contact(page)).toHaveValue("");
  await contact(page).fill("bruno@fazenda.com.br");
  await page.getByRole("button", { name: "Receber código" }).click();
  await expect(page).toHaveURL(/\/confirmar/);
  await expect(page.getByText(/bruno@fazenda\.com\.br/)).toBeVisible();
  await expect(code(page)).toHaveValue("");
});

test("Entrar -> Criar conta (new nav) is empty; back restores Entrar; forward restores cadastro", async ({ page }) => {
  await setup(page);
  await page.goto("/entrar");
  await waitForHydration(page);
  await contact(page).fill("ana@fazenda.com.br");
  await page.getByRole("link", { name: "Criar conta" }).click();
  await expect(page).toHaveURL(/\/cadastro/);
  const name = page.getByRole("textbox", { name: "Nome completo" });
  await expect(name).toHaveValue("");
  await name.fill("Maria Souza");
  await page.goBack();
  await expect(page).toHaveURL(/\/entrar/);
  await expect(contact(page)).toHaveValue("ana@fazenda.com.br");
  await page.goForward();
  await expect(page).toHaveURL(/\/cadastro/);
  await expect(page.getByRole("textbox", { name: "Nome completo" })).toHaveValue("Maria Souza");
});

test("cadastro -> Entrar link (new nav) is empty, then Criar conta again is empty", async ({ page }) => {
  await setup(page);
  await page.goto("/cadastro");
  await waitForHydration(page);
  await page.getByRole("textbox", { name: "Nome completo" }).fill("Maria Souza");
  await page.getByRole("link", { name: "Entrar" }).first().click();
  await expect(page).toHaveURL(/\/entrar/);
  await expect(contact(page)).toHaveValue("");
  await contact(page).fill("x@y.com");
  await page.getByRole("link", { name: "Criar conta" }).click();
  await expect(page).toHaveURL(/\/cadastro/);
  await expect(page.getByRole("textbox", { name: "Nome completo" })).toHaveValue("");
});
