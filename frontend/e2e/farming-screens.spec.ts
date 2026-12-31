import { expect, test, type Page } from "@playwright/test";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, storeActiveCompany, type Handlers } from "./support/mock-api";
import {
  APPLICATION_ID,
  FIELD_ID,
  HARVEST_RECORD_ID,
  PLANTING_ID,
  farmOwner,
  farming,
  merchantOwner,
  parauna,
} from "./farming-mock";

async function enter(page: Page, path: string, handlers: Handlers = farming(), companyId = farmOwner.id) {
  await storeActiveCompany(page, companyId);
  const calls = await mockApi(page, handlers);
  await page.goto(path);
  await waitForHydration(page);
  return calls;
}

async function openMenu(page: Page) {
  if ((page.viewportSize()?.width ?? 1280) < 768) {
    await page.getByRole("button", { name: "Abrir ou fechar o menu" }).click();
  }
  return page.getByRole("navigation", { name: "Menu principal" });
}

function widerThanViewport(page: Page): Promise<string[]> {
  return page.evaluate(() =>
    [...document.querySelectorAll("body *")]
      .filter((element) => element.getBoundingClientRect().right > document.documentElement.clientWidth + 1)
      .slice(-5)
      .map((element) => `${element.tagName.toLowerCase()} "${(element.textContent ?? "").trim().slice(0, 60)}"`),
  );
}

const screens: { path: string; heading: string; loaded?: string }[] = [
  { path: "/lavoura/aplicacoes", heading: "Aplicações" },
  { path: `/lavoura/aplicacoes/${APPLICATION_ID}`, heading: "Aplicação de 10/11/2025 no Talhão A" },
  { path: `/lavoura/aplicacoes/nova?plantio=${PLANTING_ID}`, heading: "Registrar aplicação" },
  { path: "/lavoura/aplicacoes/nova", heading: "Registrar aplicação" },
  { path: "/lavoura/talhoes", heading: "Talhões" },
  { path: "/lavoura/talhoes/novo", heading: "Novo talhão" },
  { path: `/lavoura/talhoes/${FIELD_ID}`, heading: "Talhão A" },
  { path: `/lavoura/plantios/${PLANTING_ID}`, heading: "Talhão A · Soja 2025/26" },
  { path: "/lavoura/propriedades", heading: "Propriedades" },
  { path: "/lavoura/maquinas", heading: "Máquinas", loaded: "ABC1D23" },
  { path: "/lavoura/colheitas", heading: "Colheitas", loaded: "ticket 48213" },
  { path: "/lavoura/colheitas/nova", heading: "Registrar colheita" },
  { path: `/lavoura/colheitas/${HARVEST_RECORD_ID}`, heading: "Colheita de 02/04/2026" },
  { path: "/lavoura/comparacao", heading: "Comparação da safra", loaded: "Total da safra" },
];

test.describe("Lavoura screens", () => {
  for (const screen of screens) {
    test(`renders ${screen.path} without axe violations or horizontal scroll`, { tag: "@visual" }, async ({ page }) => {
      await enter(page, screen.path);
      await expect(page.getByRole("heading", { level: 1, name: screen.heading })).toBeVisible();
      if (screen.loaded) await expect(page.getByText(screen.loaded).first()).toBeAttached();
      await expect(page.getByRole("heading", { name: "Não foi possível carregar" })).toHaveCount(0);
      await expect(page.getByRole("alert").filter({ hasText: "Registro não encontrado" })).toHaveCount(0);
      expect(await horizontalOverflow(page), (await widerThanViewport(page)).join("\n")).toBeLessThanOrEqual(0);
      expect(await wcagViolations(page)).toEqual([]);
    });
  }

  test("starts a farm owner at the Dashboard, with Lavoura right after Geral in the menu", async ({ page }) => {
    await enter(page, "/");
    await expect(page.getByRole("heading", { level: 1, name: "Dashboard" })).toBeVisible();
    const menu = await openMenu(page);
    const group = menu.locator("ul[aria-labelledby]").nth(1);
    await expect(menu.getByText("Lavoura", { exact: true })).toBeVisible();
    await expect(group.getByRole("link")).toHaveText(["Aplicações", "Colheitas", "Comparação da safra", "Talhões", "Máquinas"]);
  });

  test("hides Lavoura from a grain merchant and refuses its addresses", async ({ page }) => {
    await enter(page, "/lavoura/talhoes", farming({}, { companies: [merchantOwner] }), merchantOwner.id);
    await expect(
      page.getByRole("heading", { level: 1, name: "Esta área não existe para a sua companhia" }),
    ).toBeVisible();
    const menu = await openMenu(page);
    await expect(menu.getByText("Lavoura", { exact: true })).toHaveCount(0);
    await expect(menu.getByRole("link", { name: "Aplicações" })).toHaveCount(0);
  });

  test("registers a propriedade with the keyboard only and gives focus back", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    const calls = await enter(
      page,
      "/lavoura/propriedades",
      farming({
        "POST /properties": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: { ...parauna, id: "p2", name: "São José" } } };
        },
      }),
    );
    const create = page.getByRole("button", { name: "Nova propriedade" });
    await create.focus();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Nova propriedade" });
    await expect(dialog.getByLabel("Nome")).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await page.keyboard.type("São José");
    await page.keyboard.press("Enter");
    await expect(page.getByText("Propriedade cadastrada.")).toBeVisible();
    await expect(dialog).toBeHidden();
    expect(calls).toContain("POST /properties");
    expect(body).toEqual({ name: "São José" });
  });

  test("closes the new propriedade dialog with Escape and returns focus to its button", async ({ page }) => {
    await enter(page, "/lavoura/propriedades");
    const create = page.getByRole("button", { name: "Nova propriedade" });
    await create.click();
    await expect(page.getByRole("dialog", { name: "Nova propriedade" })).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toBeHidden();
    await expect(create).toBeFocused();
  });

  test("opens the plantio dialog from the talhão without axe violations", { tag: "@visual" }, async ({ page }) => {
    await enter(page, `/lavoura/talhoes/${FIELD_ID}`);
    await page.getByRole("button", { name: "Adicionar plantio" }).click();
    const dialog = page.getByRole("dialog");
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("combobox").first()).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(page.getByRole("button", { name: "Adicionar plantio" })).toBeFocused();
  });

  test("asks before canceling an application, and keeps it on Escape", { tag: "@visual" }, async ({ page }) => {
    const calls = await enter(page, `/lavoura/aplicacoes/${APPLICATION_ID}`);
    const cancel = page.getByRole("button", { name: "Cancelar aplicação" });
    await cancel.click();
    const dialog = page.getByRole("alertdialog");
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(cancel).toBeFocused();
    expect(calls.some((call) => call.startsWith("POST /field-applications"))).toBe(false);
  });
});
