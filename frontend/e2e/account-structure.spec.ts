import { expect, test } from "@playwright/test";

import { aSession, pageOf } from "@/test/factories";

import { mockApi, owner, signedIn, signedOut, storeActiveCompany } from "./support/mock-api";

const PUBLIC_PAGES = [
  ["/entrar", "Entrar"],
  ["/cadastro", "Criar conta"],
  ["/confirmar", "Digite o código"],
] as const;

const APP_PAGES = [
  ["/companhias", "Escolha a companhia"],
  ["/companhias/nova", "Criar companhia"],
  ["/companhia", "Dados da companhia"],
  ["/perfil", "Meu perfil"],
  ["/perfil/sessoes", "Minhas sessões"],
] as const;

async function expectStructure(page: import("@playwright/test").Page, title: string) {
  await expect(page.locator("html")).toHaveAttribute("lang", "pt-BR");
  await expect(page).toHaveTitle(`${title} · SCVC Sistemas`);
  await expect(page.getByRole("heading", { level: 1 })).toHaveCount(1);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText(title);
  await expect(page.getByRole("main")).toHaveCount(1);
  await expect(page.getByRole("link", { name: "Ir para o conteúdo" })).toHaveAttribute("href", "#conteudo");
}

test.describe("Page structure", () => {
  for (const [path, title] of PUBLIC_PAGES) {
    test(`${path} has its language, title, one h1, one main, and a skip link`, async ({ page }) => {
      await mockApi(page, signedOut);
      await page.goto(path);

      await expectStructure(page, title);
    });
  }

  for (const [path, title] of APP_PAGES) {
    test(`${path} has its language, title, one h1, one main, and a skip link`, async ({ page }) => {
      await storeActiveCompany(page, owner.id);
      await mockApi(page, {
        ...signedIn(),
        "GET /auth/sessions": () => ({ status: 200, body: pageOf([aSession()]) }),
      });
      await page.goto(path);

      await expectStructure(page, title);
    });
  }

  test("moves the focus to the content with the skip link", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, signedIn());
    await page.goto("/perfil");
    await expect(page.getByRole("heading", { level: 1, name: "Meu perfil" })).toBeVisible();

    await page.keyboard.press("Tab");
    await expect(page.getByRole("link", { name: "Ir para o conteúdo" })).toBeFocused();
    await page.keyboard.press("Enter");

    await expect(page).toHaveURL(/#conteudo$/);
    await expect(page.getByRole("main")).toBeVisible();
  });

  test("keeps the title of the code step in step with the flow", async ({ page }) => {
    await mockApi(page, {
      ...signedOut,
      "POST /users": () => ({ status: 201, body: { data: { id: "u1" } } }),
    });
    await page.goto("/cadastro");
    await page.getByRole("textbox", { name: "Nome completo" }).fill("Ana Souza");
    await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill("52998224725");
    await page.getByRole("textbox", { name: "E-mail" }).fill("ana@fazenda.com.br");
    await page.getByRole("textbox", { name: "Celular" }).fill("14999991111");
    await page.getByRole("button", { name: "Criar conta" }).click();

    await expectStructure(page, "Confirme seu cadastro");
  });
});
