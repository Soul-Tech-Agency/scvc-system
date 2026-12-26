import { expect, test } from "@playwright/test";

import { aSession } from "@/test/factories";

import { wcagViolations, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const iphone = aSession({
  id: "s2",
  current: false,
  user_agent:
    "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1",
});

test.describe("Meu perfil", () => {
  test("is accessible in the App layout, with the removal dialog", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, signedIn());
    await page.goto("/perfil");

    await expect(page).toHaveTitle("Meu perfil · SCVC Sistemas");
    await expect(page.getByRole("textbox", { name: "Nome" })).toHaveValue("Lauro Nunes Tavares");
    await expect(page.getByRole("navigation", { name: "Minha conta" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.getByRole("button", { name: "Remover minha conta" }).click();
    await expect(page.getByRole("alertdialog", { name: "Remover sua conta?" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("uses the Bare layout when there is no active company", { tag: "@visual" }, async ({ page }) => {
    await mockApi(page, signedIn());
    await page.goto("/perfil");

    await expect(page.getByRole("heading", { level: 1, name: "Meu perfil" })).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Menu principal" })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
  });
});

test.describe("Minhas sessões", () => {
  test("lists the sessions and confirms signing out everywhere", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, {
      ...signedIn(),
      "GET /auth/sessions": () => ({
        status: 200,
        body: { data: [aSession(), iphone], meta: { page: 1, per_page: 100, total: 2 } },
      }),
    });
    await page.goto("/perfil/sessoes");

    await expect(page).toHaveTitle("Minhas sessões · SCVC Sistemas");
    await expect(page.getByText("Chrome em Windows")).toBeVisible();
    await expect(page.getByText("Este dispositivo")).toBeVisible();
    await expect(
      page.getByRole("button", { name: "Encerrar a sessão de Safari em iPhone" }),
    ).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.getByRole("button", { name: "Sair de todos os dispositivos" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Sair de todos os dispositivos?" });
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Sair de todos" }).click();

    await expect(page).toHaveURL(/\/entrar$/);
    expect(calls).toContain("DELETE /auth/sessions");
  });

  test("signs out from the user menu", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, signedIn());
    await page.goto("/perfil");

    await page.locator("header").getByRole("button", { name: "Lauro" }).click();
    await expect(page.getByRole("menuitem", { name: "Minhas sessões" })).toBeVisible();
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
    await page.getByRole("menuitem", { name: "Sair" }).click();

    await expect(page).toHaveURL(/\/entrar$/);
  });
});
