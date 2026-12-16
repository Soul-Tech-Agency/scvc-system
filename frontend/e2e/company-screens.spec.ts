import { expect, test } from "@playwright/test";

import { aCompany, errorBody } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import {
  farm,
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
} from "./support/mock-api";

test.describe("Escolher a companhia", () => {
  test("lists the companies in the Bare layout and opens the chosen one", { tag: "@visual" }, async ({ page }) => {
    await mockApi(page, signedIn());
    await page.goto("/companhias");

    await expect(page).toHaveTitle("Escolha a companhia · SCVC Sistemas");
    const first = page.getByRole("button", { name: "Abrir Cerealista Boa Safra, Cerealista, Dono" });
    await expect(first).toBeFocused();
    await expect(page.getByRole("navigation", { name: "Menu principal" })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.getByRole("button", { name: "Abrir Fazenda Santa Luzia, Fazenda, Restringido" }).click();

    await expect(page).toHaveURL(/\/tarefas\/minhas$/);
    await expect(page.getByRole("heading", { level: 1, name: "Minhas tarefas" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("invites to create the first company and creates it", { tag: "@visual" }, async ({ page }) => {
    const created = aCompany({
      id: "new",
      name: "Fazenda Nova",
      kind: "farm",
      membership: { member_id: "m3", role: "restricted", permissions: [], effective_permissions: [] },
    });
    let companies: ReturnType<typeof aCompany>[] = [];
    const handlers = signedIn({ companies });
    await mockApi(page, {
      ...handlers,
      "GET /companies": () => ({ status: 200, body: { data: companies, meta: { page: 1, per_page: 100, total: companies.length } } }),
      "GET /company": () => ({ status: 200, body: { data: created } }),
      "POST /companies": () => {
        companies = [created];
        return { status: 201, body: { data: created } };
      },
    });
    await page.goto("/companhias");

    await expect(page.getByRole("heading", { name: "Você ainda não tem uma companhia" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("link", { name: "Criar companhia" }).click();

    await expect(page.getByRole("heading", { level: 1, name: "Criar companhia" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Escolher companhia" })).toHaveCount(0);
    await page.getByRole("button", { name: "Criar companhia" }).click();
    await expect(page.getByText("Escolha o tipo de companhia.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.getByRole("textbox", { name: "Nome da companhia" }).fill("Fazenda Nova");
    await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill("52998224725");
    await page.getByRole("radio", { name: "Fazenda" }).click();
    await page.getByRole("button", { name: "Criar companhia" }).click();

    await expect(page.getByText("Companhia criada.")).toBeVisible();
    await expect(page).toHaveURL(/\/tarefas\/minhas$/);
  });

  test("puts a duplicate document under its field", { tag: "@visual" }, async ({ page }) => {
    await mockApi(page, {
      ...signedIn(),
      "POST /companies": () => ({
        status: 409,
        body: errorBody("company_document_in_use", "Já existe uma companhia com este CPF ou CNPJ."),
      }),
    });
    await page.goto("/companhias/nova");

    await page.getByRole("textbox", { name: "Nome da companhia" }).fill("Fazenda Nova");
    await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill("52998224725");
    await page.getByRole("radio", { name: "Cerealista" }).click();
    await page.getByRole("button", { name: "Criar companhia" }).click();

    await expect(page.getByRole("textbox", { name: "CPF ou CNPJ" })).toBeFocused();
    await expect(page.getByText("Já existe uma companhia com este CPF ou CNPJ.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });
});

test.describe("Dados da companhia", () => {
  test("shows an owner's sections, the switcher, and the removal dialog, all accessible", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    await storeActiveCompany(page, owner.id);
    await mockApi(page, {
      ...signedIn(),
      "PATCH /company": () => ({ status: 200, body: { data: aCompany({ name: "Boa Safra Grãos" }) } }),
    });
    await page.goto("/companhia");
    await waitForHydration(page);

    await expect(page).toHaveTitle("Dados da companhia · SCVC Sistemas");
    await expect(page.getByRole("heading", { level: 2, name: "Remover a companhia" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.getByRole("textbox", { name: "Nome da companhia" }).fill("Boa Safra Grãos");
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Alterações salvas.")).toBeVisible();

    await page.locator("header").getByRole("button", { name: /Cerealista Boa Safra/ }).click();
    await expect(page.getByRole("button", { name: /^Fazenda Santa Luzia Fazenda/ })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await page.keyboard.press("Escape");

    await page.getByRole("button", { name: "Remover companhia" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Remover a companhia Cerealista Boa Safra?" });
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("leaving as the last owner keeps the dialog open with the reason", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, {
      ...signedIn(),
      "DELETE /members/*": () => ({
        status: 422,
        body: errorBody("last_owner", "A companhia precisa ter pelo menos um dono."),
      }),
    });
    await page.goto("/companhia");

    await page.getByRole("button", { name: "Deixar a companhia" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Deixar a companhia" }).click();

    const dialog = page.getByRole("alertdialog");
    await expect(dialog.getByText("A companhia precisa ter pelo menos um dono.")).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Fechar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("sends a company page without an active company to the picker", async ({ page }) => {
    await mockApi(page, signedIn({ companies: [owner, farm] }));
    await page.goto("/companhia");

    await expect(page).toHaveURL(/\/companhias\?retorno=%2Fcompanhia$/);
    await page.getByRole("button", { name: /Abrir Cerealista Boa Safra/ }).click();
    await expect(page).toHaveURL(/\/companhia$/);
  });
});
