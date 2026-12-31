import { expect, test, type Page } from "@playwright/test";

import { aHarvest, aStockBalance, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { skipToContent, tabTo } from "./support/keyboard";
import {
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";
import { applyFilters, isPhone, openFilters } from "./support/phone-filters";

const NOTICE =
  "Saiu mais do que havia no estoque. Para cobrir o saldo de um parceiro, registre a entrada, a venda da empresa para ele ou uma transferência de outro parceiro. Para cobrir o da companhia, registre a entrada que faltou ou uma transferência de outro saldo.";

const ureia = aStockBalance({
  company_id: owner.id,
  product_id: "u1",
  product_name: "Ureia 46%",
  category: "fertilizer",
  subcategory: "urea",
  harvest_id: null,
  harvest_name: null,
  owner_id: "pj",
  owner_name: "João da Silva",
  quantity: -250_000,
  negative: true,
  value: 0,
  average_cost: null,
});
const soja = aStockBalance({
  company_id: owner.id,
  owner_id: "pm",
  owner_name: "Maria Souza",
  quantity: -1_200_000,
  negative: true,
});
const diesel = aStockBalance({
  company_id: owner.id,
  product_id: "d1",
  product_name: "Diesel S10",
  category: "fuel",
  subcategory: "diesel_s10",
  unit: "liter",
  harvest_id: null,
  harvest_name: null,
  quantity: 3_000_000,
  value: 1_830_000,
  average_cost: 610,
});

type Seen = { list: URLSearchParams[]; count: URLSearchParams[] };

function stock(getRows: () => (typeof diesel)[], seen: Seen): Handlers {
  return {
    ...signedIn(),
    "GET /stock-balances": (request) => {
      const query = new URL(request.url()).searchParams;
      const negativeOnly = query.get("negative") === "true";
      const isCount = negativeOnly && query.get("per_page") === "1";
      (isCount ? seen.count : seen.list).push(query);
      const wanted = query.get("harvest_id");
      const rows = getRows().filter(
        (row) => (!negativeOnly || row.negative) && (wanted === null || row.harvest_id === wanted),
      );
      const data = isCount ? rows.slice(0, 1) : rows;
      return { status: 200, body: { data, meta: { page: 1, per_page: isCount ? 1 : 20, total: rows.length } } };
    },
    "GET /products": () => ({ status: 200, body: pageOf([], 0) }),
    "GET /harvests": () => ({ status: 200, body: pageOf([aHarvest({ id: "h1" })], 1) }),
    "GET /partners": () => ({ status: 200, body: pageOf([], 0) }),
  };
}

async function open(page: Page, getRows: () => (typeof diesel)[], path = "/estoque/saldos") {
  const seen: Seen = { list: [], count: [] };
  await storeActiveCompany(page, owner.id);
  await mockApi(page, stock(getRows, seen));
  await page.goto(path);
  return seen;
}

async function expectAccessible(page: Page) {
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

const visible = (page: Page, text: string | RegExp) => page.getByText(text).locator("visible=true").first();

test.describe("Saldos negativos (AC-18 to AC-21)", () => {
  test("shows the badge, the minus sign and the notice, accessible in light, dark, tablet and 360 px", { tag: "@visual" }, async ({ page }) => {
    await open(page, () => [ureia, soja, diesel]);

    await expect(page.getByRole("heading", { level: 1, name: "Saldos" })).toBeVisible();
    const notice = page.getByRole("status").filter({ hasText: NOTICE });
    await expect(notice).toBeVisible();
    await expect(notice).toContainText("2 saldos negativos.");
    await expect(visible(page, "−250 kg")).toBeVisible();
    await expect(visible(page, "−20,00 sc")).toBeVisible();
    await expect(page.getByText("Saldo negativo").locator("visible=true")).toHaveCount(2);
    await expectAccessible(page);
  });

  test("the notice button applies the filter, with the chip, helper, URL and API query", { tag: "@visual" }, async ({ page }) => {
    const seen = await open(page, () => [ureia, soja, diesel]);

    await page.getByRole("button", { name: "Ver saldos negativos" }).click();

    await expect(page).toHaveURL(/negativo=sim/);
    await expect(page.getByText("Mostrando só os saldos abaixo de zero.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Saldo negativo: só negativos (remover filtro)" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Ver saldos negativos" })).toHaveCount(0);
    await expect(page.getByText("Diesel S10").locator("visible=true")).toHaveCount(0);
    await expect.poll(() => seen.list.at(-1)?.get("negative")).toBe("true");
    expect(seen.list.at(-1)?.has("include_zero")).toBe(false);
    expect(seen.list.at(-1)?.get("exclude_closed_harvests")).toBe("true");
    expect(seen.count.every((query) => query.get("exclude_closed_harvests") === "true")).toBe(true);
    // The count stays company-wide.
    expect(seen.count.every((query) => !query.has("category") && !query.has("owner"))).toBe(true);
    await expectAccessible(page);

    await page.getByRole("button", { name: "Saldo negativo: só negativos (remover filtro)" }).click();
    await expect(page).not.toHaveURL(/negativo=/);
    await expect(page.getByText("Diesel S10").locator("visible=true").first()).toBeVisible();
  });

  test("keyboard: Tab reaches the notice button, Enter applies the filter, focus is never lost", async ({ page }) => {
    await open(page, () => [ureia, diesel]);

    await skipToContent(page);
    const action = page.getByRole("button", { name: "Ver saldos negativos" });
    await tabTo(page, action);
    await expect(action).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/negativo=sim/);
    await expect(page.getByText("Mostrando só os saldos abaixo de zero.")).toBeVisible();
    await expect(page.locator("body")).not.toBeFocused();
    // F1 target: the control that now holds the state (phone: the Filtros trigger).
    if (isPhone(page)) await expect(page.getByRole("button", { name: /^Filtros/ })).toBeFocused();
    else await expect(page.getByRole("switch", { name: "Só saldos negativos" })).toBeFocused();
  });

  test("the switch turns the filter on and off, and zerados is disabled while it is on", async ({ page }) => {
    await open(page, () => [ureia, diesel]);

    let where = await openFilters(page);
    await where.getByRole("switch", { name: "Só saldos negativos" }).click();
    await applyFilters(page);
    await expect(page).toHaveURL(/negativo=sim/);

    where = await openFilters(page);
    if (!isPhone(page)) await where.getByRole("button", { name: /^Mais filtros/ }).click();
    const zero = (isPhone(page) ? where : page).getByRole("switch", { name: "Mostrar saldos zerados" });
    await expect(zero).toBeDisabled();
    await expect(zero).toHaveAccessibleDescription("Não vale com saldos negativos.");
    await page.keyboard.press("Escape");
    if (isPhone(page)) await expect(page.getByRole("dialog", { name: "Filtros" })).toBeHidden();
  });

  test("the notice and badge clear by themselves after the balance is covered (AC-21)", { tag: "@visual" }, async ({ page }) => {
    let rows = [ureia, diesel];
    await open(page, () => rows);
    await expect(page.getByRole("status").filter({ hasText: NOTICE })).toBeVisible();

    rows = [diesel];
    await page.reload();

    await expect(page.getByText("Diesel S10").locator("visible=true").first()).toBeVisible();
    await expect(page.getByRole("status").filter({ hasText: NOTICE })).toHaveCount(0);
    await expect(page.getByText("Saldo negativo")).toHaveCount(0);
    await expectAccessible(page);
  });

  test("the negative filter with nothing negative shows the empty state, accessible, and clears", { tag: "@visual" }, async ({ page }) => {
    await open(page, () => [diesel], "/estoque/saldos?negativo=sim");

    await expect(page.getByRole("heading", { name: "Nenhum saldo negativo" })).toBeVisible();
    await expect(page.getByText("Nenhum saldo está negativo agora.")).toBeVisible();
    await expectAccessible(page);
    await page.getByRole("button", { name: "Limpar filtros" }).last().click();
    await expect(page).not.toHaveURL(/negativo=/);
  });

  test("a failing count request leaves the list usable and the notice absent", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const handlers = stock(() => [ureia, diesel], { list: [], count: [] });
    await mockApi(page, {
      ...handlers,
      "GET /stock-balances": (request, params) => {
        const query = new URL(request.url()).searchParams;
        if (query.get("negative") === "true" && query.get("per_page") === "1") {
          return { status: 500, body: { error: { code: "internal", message: "Algo deu errado.", field: null } } };
        }
        return handlers["GET /stock-balances"](request, params);
      },
    });
    await page.goto("/estoque/saldos");

    await expect(page.getByText("Diesel S10").locator("visible=true").first()).toBeVisible();
    await expect(page.getByText(NOTICE)).toHaveCount(0);
  });

  test("AC-20a: the notice action and the switch clear the harvest, so a harvest-less negative row shows", { tag: "@visual" }, async ({ page }) => {
    const seen = await open(page, () => [ureia, diesel], "/estoque/saldos?safra=h1");
    await expect(page.getByText("Nada encontrado")).toBeVisible();
    await expect(page.getByRole("status").filter({ hasText: NOTICE })).toBeVisible();

    await page.getByRole("button", { name: "Ver saldos negativos" }).click();

    await expect(page.getByText("Ureia 46%").locator("visible=true").first()).toBeVisible();
    await expect(page.getByText("Nada encontrado")).toHaveCount(0);
    await expect.poll(() => seen.list.at(-1)?.get("negative")).toBe("true");
    expect(seen.list.at(-1)?.has("harvest_id")).toBe(false);
    await expectAccessible(page);

    // Same through the switch, from a harvest-narrowed page again.
    await page.goto("/estoque/saldos?safra=h1");
    const where = await openFilters(page);
    await where.getByRole("switch", { name: "Só saldos negativos" }).click();
    await applyFilters(page);
    await expect(page.getByText("Ureia 46%").locator("visible=true").first()).toBeVisible();
    expect(seen.list.at(-1)?.has("harvest_id")).toBe(false);
  });
});
