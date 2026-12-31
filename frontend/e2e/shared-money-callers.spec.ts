import { expect, test, type Page } from "@playwright/test";

import { aCategory, anAccount } from "@/features/finance/test/factories";
import { aMovement, aProduct, aStockBalance, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const TOO_LARGE = "Informe um valor de até R$ 100.000.000.000,00.";
const HUGE = "99999999999999999999";

const diesel = aProduct({ id: "d1", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });

function handlers(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /products": () => ({ status: 200, body: pageOf([diesel], 20) }),
    "GET /products/*": () => ({ status: 200, body: { data: diesel } }),
    "GET /stock-balances": () => ({
      status: 200,
      body: pageOf([aStockBalance({ company_id: owner.id, product_id: "d1", product_name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter", harvest_id: null, harvest_name: null })], 100),
    }),
    "GET /harvests": () => ({ status: 200, body: pageOf([]) }),
    "GET /partners": () => ({ status: 200, body: pageOf([]) }),
    "GET /movements": () => ({ status: 200, body: pageOf([]) }),
    ...extra,
  };
}

async function open(page: Page, extra: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  const calls = await mockApi(page, handlers(extra));
  await page.goto("/estoque/movimentos/novo?tipo=entry");
  await waitForHydration(page);
  return calls;
}

test.describe("the shared money input in an older module's form", () => {
  test("says the value is too large in the inventory cost, blocks the send, and recovers when fixed", { tag: "@visual" }, async ({ page }) => {
    let sent: unknown = null;
    await open(page, {
      "POST /movements": (request) => {
        sent = request.postDataJSON();
        return { status: 201, body: { negative_balances: [], data: aMovement() } };
      },
    });

    await page.getByRole("combobox", { name: "Produto", exact: true }).click();
    await page.getByRole("option", { name: /^Diesel S10/ }).click();
    await page.getByRole("textbox", { name: "Quantidade" }).fill("100");
    const cost = page.getByRole("textbox", { name: "Custo total" });
    await cost.fill(HUGE);
    await page.getByRole("button", { name: "Registrar entrada" }).click();

    await expect(page.getByText(TOO_LARGE).first()).toBeVisible();
    await expect(cost).toHaveAttribute("aria-invalid", "true");
    expect(sent).toBeNull();
    expect(await wcagViolations(page)).toEqual([]);

    await cost.fill("1830,00");
    await page.getByRole("button", { name: "Registrar entrada" }).click();
    await expect(page.getByText("Entrada registrada.")).toBeVisible();
    expect(sent).toMatchObject({ kind: "entry", lines: [{ product_id: "d1", cost: 183_000 }] });
  });

  test("says the value is too large in a finance form, the module the input was built for", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, {
      ...signedIn(),
      "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
      "GET /categories": () => ({ status: 200, body: pageOf([aCategory({ name: "Energia" })]) }),
    });
    await page.goto("/financeiro/lancamentos/novo?tipo=saida");
    await waitForHydration(page);

    await page.getByRole("textbox", { name: "Valor" }).fill(HUGE);
    await page.getByRole("textbox", { name: "Descrição" }).fill("Tarifa");
    await page.getByRole("button", { name: "Registrar saída" }).click();

    await expect(page.getByText(TOO_LARGE).first()).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });
});
