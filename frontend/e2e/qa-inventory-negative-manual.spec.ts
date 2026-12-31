import { expect, test, type Page } from "@playwright/test";

import { aMovement, aPartner, aProduct, aStockBalance, errorBody, pageOf } from "@/test/factories";

import { continueTo } from "./inventory-steps";
import { waitForAnimations, wcagViolations } from "./support/axe";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

// QA (#82 S1): positive -> negative, member without stock_balance:read (no numbers), cancel writes nothing.
const UNCONFIRMED =
  "O produtor não tem essa quantidade deste produto no estoque. Se lançar assim, o saldo dele fica negativo.";
const diesel = aProduct({ id: "d1", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
const joao = aPartner({ id: "pj", name: "João da Silva" });
type Sent = Record<string, unknown>;

function balance(quantity: number) {
  return aStockBalance({
    company_id: owner.id, product_id: "d1", product_name: "Diesel S10", category: "fuel", subcategory: "diesel_s10",
    unit: "liter", owner_id: "pj", owner_name: joao.name, harvest_id: null, harvest_name: null, quantity, negative: quantity < 0,
  });
}

async function setup(page: Page, available: number, withNumbers: boolean, sent: Sent[]) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /products": () => ({ status: 200, body: pageOf([diesel], 20) }),
    "GET /products/*": () => ({ status: 200, body: { data: diesel } }),
    "GET /stock-balances": () => ({ status: 200, body: pageOf([balance(available)], 100) }),
    "GET /harvests": () => ({ status: 200, body: pageOf([]) }),
    "GET /partners": () => ({ status: 200, body: pageOf([joao]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: joao } }),
    "GET /movements": () => ({ status: 200, body: pageOf([]) }),
    "POST /movements": (request) => {
      const body = request.postDataJSON() as Sent;
      sent.push(body);
      if (body.confirm_negative_balance === true) return { status: 201, body: { negative_balances: [], data: aMovement() } };
      const qty = (body.lines as { quantity: number }[])[0].quantity;
      const error = errorBody("negative_balance_unconfirmed", UNCONFIRMED, "lines.0.quantity").error;
      return {
        status: 422,
        body: { error: { ...error, balance: {
          index: 0, line: 0, product_id: "d1", owner_id: "pj", harvest_id: null, unit: "liter",
          current: withNumbers ? available : null, resulting: withNumbers ? available - qty : null,
        } } },
      };
    },
  });
  await page.goto("/estoque/movimentos/novo?tipo=transfer&produto=d1&dono=pj");
  await page.getByRole("radio", { name: "Correção de dono ou safra" }).check();
  await continueTo(page, "Produto e quantidade");
}

test.describe("QA #82 S1 — manual movement confirmation", () => {
  test("positive balance going negative: warns, dialog says 'vai ficar negativo' with both balances, confirm saves", { tag: "@visual" }, async ({ page }) => {
    const sent: Sent[] = [];
    await setup(page, 1_000_000, true, sent);
    await expect(page.getByText("Disponível: 1.000 L")).toBeVisible();
    await page.getByRole("textbox", { name: "Quantidade" }).fill("1500");
    await expect(page.getByText("O saldo de João da Silva vai ficar negativo.")).toBeVisible();
    await continueTo(page, "Para onde");
    await page.getByRole("textbox", { name: "Motivo", exact: true }).fill("Lançado no dono errado");
    await page.getByRole("button", { name: "Registrar transferência" }).click();
    const dialog = page.getByRole("alertdialog", { name: "O saldo de João da Silva vai ficar negativo" });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByText(/hoje 1\.000\sL; depois deste lançamento, −500\sL\./)).toBeVisible();
    await waitForAnimations(page);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await dialog.getByRole("button", { name: "Lançar assim" }).click();
    await expect(page).toHaveURL(/\/estoque\/movimentos$/);
    expect(sent).toHaveLength(2);
    expect(sent[1]).toEqual({ ...sent[0], confirm_negative_balance: true });
  });

  test("without stock_balance:read: dialog has no numbers, keeps the API message, Voltar writes nothing", { tag: "@visual" }, async ({ page }) => {
    const sent: Sent[] = [];
    await setup(page, 1_000_000, false, sent);
    await page.getByRole("textbox", { name: "Quantidade" }).fill("1500");
    await continueTo(page, "Para onde");
    await page.getByRole("textbox", { name: "Motivo", exact: true }).fill("Lançado no dono errado");
    await page.getByRole("button", { name: "Registrar transferência" }).click();
    const dialog = page.getByRole("alertdialog");
    await expect(dialog).toBeVisible();
    await expect(dialog).toContainText(UNCONFIRMED);
    await expect(dialog).not.toContainText(/hoje|depois deste lançamento|\d\sL/);
    await waitForAnimations(page);
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Voltar" }).click();
    await expect(dialog).toHaveCount(0);
    await expect(page).toHaveURL(/\/estoque\/movimentos\/novo/);
    expect(sent).toHaveLength(1);
    expect(sent[0]).not.toHaveProperty("confirm_negative_balance");
  });
});
