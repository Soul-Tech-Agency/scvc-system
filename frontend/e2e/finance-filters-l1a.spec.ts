import { expect, test, type Page } from "@playwright/test";

import {
  HARVEST_ID,
  PRODUCER_ID,
  aCategory,
  aCommission,
  aPurchase,
  aSale,
  aTransaction,
  anAccount,
} from "@/features/finance/test/factories";
import { aHarvest, aPartner, aProduct, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

// QA lote 1a (6.26): the finance lists migrated to the shared filter bar.
const product = aProduct({ name: "Soja" });
const harvest = aHarvest({ id: HARVEST_ID, name: "Soja 2025/26" });
let queries: URLSearchParams[] = [];

function handlers(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /partners": () => ({ status: 200, body: pageOf([aPartner({ id: PRODUCER_ID, name: "João da Silva" })]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: aPartner({ id: PRODUCER_ID, name: "João da Silva" }) } }),
    "GET /products": () => ({ status: 200, body: pageOf([product]) }),
    "GET /products/*": () => ({ status: 200, body: { data: product } }),
    "GET /harvests": () => ({ status: 200, body: pageOf([harvest]) }),
    "GET /harvests/*": () => ({ status: 200, body: { data: harvest } }),
    "GET /accounts": () => ({ status: 200, body: pageOf([anAccount(), anAccount({ id: "acc2", name: "Caixa" })]) }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory()]) }),
    "GET /purchases": (request) => {
      const query = new URL(request.url()).searchParams;
      if (query.get("per_page") !== "1") queries.push(query);
      return { status: 200, body: pageOf(query.get("per_page") === "1" ? [] : [aPurchase()], 20) };
    },
    "GET /sales": () => ({ status: 200, body: pageOf([aSale()], 20) }),
    "GET /transactions": () => ({ status: 200, body: pageOf([aTransaction()], 20) }),
    "GET /commissions": () => ({ status: 200, body: pageOf([aCommission()], 20) }),
    ...extra,
  };
}

async function open(page: Page, path: string) {
  queries = [];
  await storeActiveCompany(page, owner.id);
  await mockApi(page, handlers());
  await page.goto(path);
  await waitForHydration(page);
}

const isPhone = (page: Page) => (page.viewportSize()?.width ?? 1280) < 768;

test.describe("Finance filters, lote 1a", () => {
  test("compras: three main filters, none stretched, the rest in Mais filtros", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/comercial/compras");
    const bar = page.getByRole("group", { name: "Filtros da lista" });
    await expect(bar).toBeVisible();
    if (isPhone(page)) {
      await expect(bar.getByRole("button", { name: /^Filtros/ })).toBeVisible();
      await expect(bar.getByRole("combobox")).toHaveCount(0);
    } else {
      await expect(bar.getByRole("button", { name: /Período|Últimos 30 dias/ })).toBeVisible();
      await expect(bar.getByRole("combobox", { name: /^Produtor/ })).toBeVisible();
      await expect(bar.getByRole("combobox", { name: /^Situação/ })).toBeVisible();
      await expect(bar.getByRole("combobox", { name: /^Produto:/ })).toHaveCount(0);
      await expect(bar.getByRole("combobox", { name: /^Safra:/ })).toHaveCount(0);
      const row = (await bar.boundingBox())!.width;
      for (const name of [/^Produtor/, /^Situação/]) {
        const box = (await bar.getByRole("combobox", { name }).boundingBox())!;
        expect(box.width).toBeLessThan(row * 0.6);
      }
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("compras: a hidden filter applies at once, shows chip and count, and is removed", { tag: "@visual" }, async ({ page }) => {
    test.skip(isPhone(page), "desktop panel");
    await open(page, "/comercial/compras");
    const trigger = page.getByRole("button", { name: /^Mais filtros/ });
    await trigger.click();
    const panel = page.getByRole("dialog", { name: "Mais filtros" });
    await waitForAnimations(page);
    expect(await wcagViolations(page)).toEqual([]);
    await panel.getByRole("combobox", { name: /^Produto:/ }).click();
    await page.getByRole("option", { name: "Soja" }).click();
    await expect(page).toHaveURL(/produto=/);
    await expect.poll(() => queries.at(-1)?.get("product_id")).toBe(product.id);
    await panel.getByRole("button", { name: "Fechar" }).click();
    await expect(trigger).toHaveAccessibleName("Mais filtros 1 filtro ativo");
    const chip = page.getByRole("button", { name: "Produto: Soja (remover filtro)" });
    await expect(chip).toBeVisible();
    await chip.click();
    await expect(page).not.toHaveURL(/produto=/);
    await expect(trigger).toHaveAccessibleName("Mais filtros");
  });

  test("compras on a phone: the sheet holds every filter, applies, and returns focus", { tag: "@visual" }, async ({ page }) => {
    test.skip(!isPhone(page), "phone sheet");
    await open(page, "/comercial/compras");
    const button = page.getByRole("button", { name: /^Filtros/ });
    await button.click();
    const sheet = page.getByRole("dialog", { name: "Filtros" });
    await waitForAnimations(page);
    for (const name of [/^Produtor/, /^Situação/, /^Produto:/, /^Safra:/]) {
      await expect(sheet.getByRole("combobox", { name })).toBeVisible();
    }
    expect(await wcagViolations(page)).toEqual([]);
    await sheet.getByRole("combobox", { name: /^Situação/ }).click();
    await page.getByRole("option", { name: "Sem preço" }).click();
    await sheet.getByRole("button", { name: "Aplicar" }).click();
    await expect(page).toHaveURL(/situacao=pending/);
    await sheet.waitFor({ state: "detached" });
    await expect(page.getByRole("button", { name: "Filtros (1)" })).toBeFocused();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("lançamentos: four main filters in the bar, no overflow", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/lancamentos");
    if (isPhone(page)) {
      await expect(page.getByRole("button", { name: /^Filtros/ })).toBeVisible();
    } else {
      const bar = page.getByRole("group", { name: "Filtros da lista" });
      await expect(bar.getByRole("button", { name: /Período|Este mês/ })).toBeVisible();
      await expect(bar.getByRole("combobox", { name: /^Sentido/ })).toBeVisible();
      await expect(bar.getByRole("combobox", { name: /^Conta/ })).toBeVisible();
      await expect(bar.getByRole("combobox", { name: /^Categoria/ })).toBeVisible();
      await expect(bar.getByRole("button", { name: /^Mais filtros/ })).toHaveCount(0);
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("comissões: a single bar of three natural-width filters", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/comissoes");
    if (!isPhone(page)) {
      const bar = page.getByRole("group", { name: "Filtros da lista" });
      const row = (await bar.boundingBox())!.width;
      const box = (await bar.getByRole("combobox", { name: /^Corretor/ }).boundingBox())!;
      expect(box.width).toBeLessThan(row * 0.6);
    } else {
      await expect(page.getByRole("button", { name: /^Filtros/ })).toBeVisible();
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });
});
