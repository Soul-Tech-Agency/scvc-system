import { expect, test, type Page } from "@playwright/test";

import { aMovement, aProduct, aStockBalance, errorBody, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations } from "./support/axe";
import { mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const MESSAGE = "O saldo do produtor ficaria negativo em 150,00 sc.";
const DIALOG = "O saldo do produtor vai ficar negativo";

type Sent = Record<string, unknown>;

// The movement form's dialog must be unchanged after the component moved to components/shared.
test.describe("H4: movement form dialog unchanged after the move", () => {
  const diesel = aProduct({ id: "d1", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
  const balance = aStockBalance({
    company_id: owner.id,
    product_id: "d1",
    product_name: "Diesel S10",
    category: "fuel",
    subcategory: "diesel_s10",
    unit: "liter",
    harvest_id: null,
    harvest_name: null,
    quantity: 3_000_000,
  });

  async function openMovement(page: Page, sent: Sent[]) {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, {
      ...signedIn(),
      "GET /products": () => ({ status: 200, body: pageOf([diesel], 20) }),
      "GET /products/*": () => ({ status: 200, body: { data: diesel } }),
      "GET /stock-balances": () => ({ status: 200, body: pageOf([balance], 100) }),
      "GET /harvests": () => ({ status: 200, body: pageOf([]) }),
      "GET /partners": () => ({ status: 200, body: pageOf([]) }),
      "GET /movements": () => ({ status: 200, body: pageOf([]) }),
      "POST /movements": (request) => {
        const body = request.postDataJSON() as Sent;
        sent.push(body);
        if (body.confirm_negative_balance !== true) {
          return { status: 422, body: errorBody("negative_balance_unconfirmed", MESSAGE) };
        }
        return { status: 201, body: { negative_balances: [], data: aMovement() } };
      },
    });
    await page.goto("/estoque/movimentos/novo?tipo=exit");
    await page.getByRole("combobox", { name: "Produto", exact: true }).click();
    await page.getByRole("option", { name: /^Diesel S10/ }).click();
    await page.getByRole("textbox", { name: "Quantidade" }).fill("5000");
  }

  test("Voltar returns to Quantidade and 'Lançar assim' resends with the flag", { tag: "@visual" }, async ({ page }) => {
    const sent: Sent[] = [];
    await openMovement(page, sent);
    await page.getByRole("button", { name: "Registrar saída" }).click();
    const dialog = page.getByRole("alertdialog", { name: DIALOG });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByText(MESSAGE)).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Voltar" })).toBeFocused();
    await waitForAnimations(page);
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Voltar" }).click();
    await expect(page.getByRole("textbox", { name: "Quantidade" })).toBeFocused();
    expect(sent).toHaveLength(1);

    await page.getByRole("button", { name: "Registrar saída" }).click();
    await dialog.getByRole("button", { name: "Lançar assim" }).click();
    await expect(page).toHaveURL(/\/estoque\/movimentos$/);
    expect(sent).toHaveLength(3);
    expect(sent[2]).toMatchObject({ confirm_negative_balance: true });
  });
});
