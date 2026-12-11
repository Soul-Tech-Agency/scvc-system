import { expect, test, type Page, type Route } from "@playwright/test";

import { HARVEST_ID, SALE_ID, TICKET_ID } from "@/features/finance/test/factories";
import {
  CONTRACT_A,
  CONTRACT_B,
  aCandidate,
  aPurchaseSplitView,
  aSplitSale,
  sc,
} from "@/features/finance/split/test/factories";

import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, signedIn, storeActiveCompany, owner } from "./support/mock-api";
import { waitForAnimations, wcagViolations } from "./support/axe";

const API = process.env.NEXT_PUBLIC_API_URL ?? "http://localhost:8080";

const A = aCandidate({ contract_id: CONTRACT_A, number: "001/2026", delivered: sc(900), remaining: sc(100), price_per_sack: 12_000 });
const B = aCandidate({ contract_id: CONTRACT_B, number: "002/2026", delivery_from: "2026-03-01", remaining: sc(1000), price_per_sack: 12_200 });
const LINES = [
  { contract_id: CONTRACT_A, quantity: sc(100) },
  { contract_id: CONTRACT_B, quantity: sc(300) },
];

async function openSale(page: Page): Promise<{ puts: unknown[] }> {
  const puts: unknown[] = [];
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /sales/*": () => ({ status: 200, body: { data: aSplitSale() } }),
    "GET /sales/*/allocation-suggestion": () => ({ status: 200, body: { data: { candidates: [A, B], lines: LINES } } }),
  });
  await page.route(`${API}/sales/*/allocations`, async (route: Route) => {
    const request = route.request();
    const cors = {
      "access-control-allow-origin": request.headers().origin ?? "",
      "access-control-allow-credentials": "true",
      "access-control-allow-headers": "content-type, x-company-id",
      "access-control-allow-methods": "GET, POST, PUT, PATCH, DELETE, OPTIONS",
    };
    if (request.method() === "OPTIONS") return route.fulfill({ status: 204, headers: cors });
    puts.push(request.postDataJSON());
    return route.fulfill({
      status: 200,
      headers: { ...cors, "content-type": "application/json" },
      body: JSON.stringify({ data: aSplitSale({ status: "priced" }) }),
    });
  });
  await page.goto(`/comercial/vendas/${SALE_ID}/dividir`);
  await waitForHydration(page);
  await expect(page.getByText(/Sugestão pronta/)).toBeVisible({ timeout: 20_000 });
  return { puts };
}

async function openPurchase(page: Page): Promise<void> {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /purchase-splits/*": () => ({
      status: 200,
      body: {
        data: aPurchaseSplitView({
          candidates: [
            { ...A, number: "003/2026", partner_name: "Ana" },
            { ...B, number: "004/2026", partner_name: "Ana", pricing: "to_be_fixed", price_per_sack: null, premium: 100 },
          ],
          suggestion: { lines: LINES },
        }),
      },
    }),
  });
  await page.goto(`/comercial/compras/dividir?ticket=${TICKET_ID}`);
  await waitForHydration(page);
  await expect(page.getByText(/Sugestão pronta/)).toBeVisible({ timeout: 20_000 });
}

test.describe("Dividir a venda entre contratos", () => {
  test("has no horizontal overflow and no WCAG violation with the suggestion", async ({ page }) => {
    test.slow();
    await openSale(page);
    await page.mouse.move(0, 0);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
    await expect(page.getByRole("button", { name: "Salvar divisão" })).toBeVisible();
  });

  test("keeps the summary in view and the actions reachable when the sum passes the ticket", async ({ page }) => {
    test.slow();
    await openSale(page);
    const second = page.getByRole("textbox", { name: "Quantidade da linha 2, em kg" });
    await second.fill("19000");
    await expect(page.getByText(/A soma passa do peso do ticket em 1\.000\skg\./).first()).toBeVisible();
    await expect(page.getByRole("button", { name: "Salvar divisão" })).toBeDisabled();
    await page.mouse.move(0, 0);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("saves with Ctrl+Enter from the keyboard, sending the whole list in grams", async ({ page }) => {
    test.slow();
    const { puts } = await openSale(page);
    const first = page.getByRole("textbox", { name: "Quantidade da linha 1, em kg" });
    await first.focus();
    await page.keyboard.press("Control+Enter");
    await expect.poll(() => puts.length).toBe(1);
    expect(puts[0]).toEqual({
      version: 3,
      allocations: [
        { contract_id: CONTRACT_A, quantity: sc(100) },
        { contract_id: CONTRACT_B, quantity: sc(300) },
      ],
    });
  });

  test("moves the focus into the over-contract dialog, traps it and gives it back on Esc", async ({ page }) => {
    test.slow();
    await openSale(page);
    await page.getByRole("textbox", { name: "Quantidade da linha 1, em kg" }).fill("7000");
    await page.getByRole("textbox", { name: "Quantidade da linha 2, em kg" }).fill("17000");
    const save = page.getByRole("button", { name: "Salvar divisão" });
    await save.click();
    const dialog = page.getByRole("alertdialog", { name: "Lançar acima do contrato?" });
    await expect(dialog).toBeVisible();
    await waitForAnimations(page);
    expect(await wcagViolations(page)).toEqual([]);
    for (let stop = 0; stop < 6; stop += 1) {
      await page.keyboard.press("Tab");
      const inside = await page.evaluate(() => document.activeElement?.closest("[role='alertdialog']") !== null);
      expect(inside).toBe(true);
    }
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(page.getByRole("textbox", { name: "Quantidade da linha 1, em kg" })).toBeFocused();
  });
});

test.describe("Dividir a entrega entre contratos", () => {
  test("has no horizontal overflow and no WCAG violation with the suggestion", async ({ page }) => {
    test.slow();
    await openPurchase(page);
    await page.mouse.move(0, 0);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
    await expect(page.getByRole("button", { name: "Confirmar compras" })).toBeVisible();
  });

  test("shows the unit, the sacas beside the kg and the part a fixar without a price", async ({ page }) => {
    test.slow();
    await openPurchase(page);
    await expect(page.getByText("Esta parte entra a fixar: o preço vem na fixação.")).toBeVisible();
    await expect(page.getByText("A fixar").first()).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Quantidade da linha 2, em kg" })).toHaveValue("18000");
    expect(HARVEST_ID).toBeTruthy();
  });
});
