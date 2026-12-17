import { expect, test, type Page } from "@playwright/test";

import { HARVEST_ID, PRODUCER_ID, aContract } from "@/features/finance/test/factories";
import { aHarvest, aPartner, aProduct, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

// Lote 1b (6.26): the contracts list.
const product = aProduct({ name: "Soja" });
const harvest = aHarvest({ id: HARVEST_ID, name: "Soja 2025/26" });
let queries: URLSearchParams[] = [];

async function open(page: Page, path = "/comercial/contratos") {
  queries = [];
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /partners": () => ({ status: 200, body: pageOf([aPartner({ id: PRODUCER_ID, name: "João da Silva" })]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: aPartner({ id: PRODUCER_ID, name: "João da Silva" }) } }),
    "GET /products": () => ({ status: 200, body: pageOf([product]) }),
    "GET /products/*": () => ({ status: 200, body: { data: product } }),
    "GET /harvests": () => ({ status: 200, body: pageOf([harvest]) }),
    "GET /harvests/*": () => ({ status: 200, body: { data: harvest } }),
    "GET /contracts": (request) => {
      const query = new URL(request.url()).searchParams;
      if (query.get("per_page") !== "1") queries.push(query);
      return { status: 200, body: pageOf(query.get("per_page") === "1" ? [] : [aContract({ number: "004/2026" })], 20) };
    },
  });
  await page.goto(path);
  await waitForHydration(page);
  await expect(page.getByRole("heading", { level: 1, name: /Contratos/ })).toBeVisible();
}

const isPhone = (page: Page) => (page.viewportSize()?.width ?? 1280) < 768;

test.describe("Contracts filters, lote 1b", () => {
  test("three main filters, none stretched, no overflow, accessible", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    const bar = page.getByRole("group", { name: "Filtros da lista" });
    await expect(bar.getByRole("combobox", { name: /^Situação/ })).toBeVisible();
    await expect(bar.getByRole("combobox", { name: /^Via assinada/ })).toBeVisible();
    if (isPhone(page)) {
      await expect(bar.getByRole("combobox", { name: /^Safra/ })).toHaveCount(0);
      await expect(bar.getByRole("button", { name: /^Mais filtros/ })).toBeVisible();
    } else {
      await expect(bar.getByRole("combobox", { name: /^Safra/ })).toBeVisible();
      await expect(bar.getByRole("combobox", { name: /^Produto:/ })).toHaveCount(0);
      const row = (await bar.boundingBox())!.width;
      for (const name of [/^Situação/, /^Via assinada/, /^Safra/]) {
        const box = (await bar.getByRole("combobox", { name }).boundingBox())!;
        expect(box.width).toBeLessThan(row * 0.6);
      }
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("has no horizontal overflow at 1024 px", async ({ page }) => {
    test.skip(isPhone(page), "desktop width");
    await page.setViewportSize({ width: 1024, height: 800 });
    await open(page);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("the home card link lands on the list filtered by Sem via assinada", async ({ page }) => {
    await open(page, "/comercial/contratos?assinado=nao");
    await expect.poll(() => queries.some((query) => query.get("signed") === "false")).toBe(true);
    await expect(page.getByRole("combobox", { name: "Via assinada: Sem via assinada" })).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("a hidden filter applies at once on desktop, shows chip and count, and is removed", { tag: "@visual" }, async ({ page }) => {
    test.skip(isPhone(page), "desktop panel");
    await open(page);
    const trigger = page.getByRole("button", { name: /^Mais filtros/ });
    await trigger.click();
    const panel = page.getByRole("dialog", { name: "Mais filtros" });
    await waitForAnimations(page);
    expect(await wcagViolations(page)).toEqual([]);
    await panel.getByRole("combobox", { name: /^Pagamento/ }).click();
    await page.getByRole("option").nth(1).click();
    await expect(page).toHaveURL(/pagamento=/);
    await expect.poll(() => queries.at(-1)?.has("payment_modality")).toBe(true);
    await panel.getByRole("button", { name: "Fechar" }).click();
    await expect(trigger).toHaveAccessibleName("Mais filtros 1 filtro ativo");
    await page.getByRole("button", { name: /^Pagamento: .* \(remover filtro\)$/ }).click();
    await expect(page).not.toHaveURL(/pagamento=/);
  });

  test("on a phone Situação and Via assinada stay inline and the sheet holds the rest", { tag: "@visual" }, async ({ page }) => {
    test.skip(!isPhone(page), "phone sheet");
    await open(page);
    await page.getByRole("button", { name: /^Mais filtros/ }).click();
    const sheet = page.getByRole("dialog", { name: "Filtros" });
    await waitForAnimations(page);
    for (const name of [/^Safra/, /^Tipo/, /^Produto:/, /^Parceiro/, /^Corretor/, /^Pagamento/]) {
      await expect(sheet.getByRole("combobox", { name })).toBeVisible();
    }
    expect(await wcagViolations(page)).toEqual([]);
    await sheet.getByRole("combobox", { name: /^Pagamento/ }).click();
    await page.getByRole("option").nth(1).click();
    await expect(page).not.toHaveURL(/pagamento=/);
    await sheet.getByRole("button", { name: "Aplicar" }).click();
    await expect(page).toHaveURL(/pagamento=/);
    await sheet.waitFor({ state: "detached" });
    await expect(page.getByRole("button", { name: /^Mais filtros \(1\)/ })).toBeFocused();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("the number search is the first item of the bar, reachable submit, focus after Limpar filtros", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    const bar = page.getByRole("group", { name: "Filtros da lista" });
    const search = bar.getByRole("textbox", { name: "Buscar contratos pelo número" });
    await expect(search).toBeVisible();
    const searchBox = (await search.boundingBox())!;
    for (const combobox of await bar.getByRole("combobox").all()) {
      const box = (await combobox.boundingBox())!;
      expect(searchBox.y).toBeLessThanOrEqual(box.y + 1);
    }
    if (!isPhone(page)) expect(searchBox.width).toBeLessThanOrEqual(321);
    await search.fill("004/2026");
    await page.keyboard.press("Tab");
    await expect(bar.getByRole("button", { name: "Limpar busca" })).toBeFocused();
    await page.keyboard.press("Tab");
    const submit = bar.getByRole("button", { name: "Buscar contrato" });
    await expect(submit).toBeFocused();
    if (isPhone(page)) expect((await submit.boundingBox())!.height).toBeGreaterThanOrEqual(43.99);
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/numero=004%2F2026|numero=004\/2026/);
    await bar.getByRole("button", { name: "Limpar filtros" }).click();
    await expect(search).toBeFocused();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });
});
