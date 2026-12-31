import { expect, test, type Page } from "@playwright/test";

import { aMovement, aProduct, aStockBalance, errorBody, pageOf } from "@/test/factories";

import { DATASETS, expectAccessible, expectReachable, id, open } from "./finance-commerce-world";
import { waitForAnimations, wcagViolations } from "./support/axe";
import { chooseFirstOption } from "./support/combobox";
import { mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";
import { answerNote } from "./support/producer-note";

const MESSAGE = "O saldo do produtor ficaria negativo em 150,00 sc.";
const DIALOG = "O saldo do produtor vai ficar negativo";

type Sent = Record<string, unknown>;

async function fillPurchase(page: Page) {
  await chooseFirstOption(page, page.getByRole("combobox", { name: "Produtor" }));
  await chooseFirstOption(page, page.getByRole("combobox", { name: "Produto", exact: true }));
  await expect(page.getByRole("combobox", { name: "Safra" })).not.toContainText("Selecione");
  await page.getByRole("textbox", { name: "Quantidade" }).fill("900");
  await expect(page.getByText(/^Lousa usada: R\$/)).toBeVisible();
  await answerNote(page);
}

// First request is refused with negative_balance_unconfirmed; the next ones are accepted.
function refuseOnce(sent: Sent[], world: { pendingPurchase: unknown }): Handlers {
  return {
    "POST /purchases": (request) => {
      const body = request.postDataJSON() as Sent;
      sent.push(body);
      if (body.confirm_negative_balance !== true) {
        return { status: 422, body: errorBody("negative_balance_unconfirmed", MESSAGE) };
      }
      return { status: 201, body: { data: world.pendingPurchase } };
    },
  };
}

for (const dataset of DATASETS) {
  test.describe(`H4 purchase form, negative balance confirm, with ${dataset.name}`, () => {
    test("AC-3: shows the API message, 'Lançar assim' resends the same body with the flag and saves", { tag: "@visual" }, async ({ page }) => {
      const sent: Sent[] = [];
      await open(page, "/comercial/compras/nova", dataset, (world) => refuseOnce(sent, world));
      await fillPurchase(page);
      await page.getByRole("button", { name: "Registrar compra", exact: true }).click();

      const dialog = page.getByRole("alertdialog", { name: DIALOG });
      await expect(dialog).toBeVisible();
      await expect(dialog.getByText(MESSAGE)).toBeVisible();
      await expect(dialog.getByText("Lançar assim? Depois, faça uma transferência para ele.")).toBeVisible();
      await expectReachable(page, dialog);
      expect(await wcagViolations(page)).toEqual([]);
      await expect(dialog.getByRole("button", { name: "Voltar" })).toBeFocused();
      expect(sent).toHaveLength(1);
      expect(sent[0]).not.toHaveProperty("confirm_negative_balance");
      // no field error, alert or toast behind the dialog
      await expect(page.getByRole("alert").filter({ hasText: /\S/ })).toHaveCount(0);

      await dialog.getByRole("button", { name: "Lançar assim" }).click();
      await expect(page.getByText("Compra registrada.", { exact: false }).first()).toBeVisible();
      await expect(page).toHaveURL(/\/comercial\/compras\/[0-9a-f-]+$/);
      expect(sent).toHaveLength(2);
      const { confirm_negative_balance: flag, ...resent } = sent[1] as Sent;
      expect(flag).toBe(true);
      expect(resent).toEqual(sent[0]);
    });

    test("AC-3a: 'Voltar' saves nothing and returns the focus to Quantidade, value kept, no error", { tag: "@visual" }, async ({ page }) => {
      const sent: Sent[] = [];
      await open(page, "/comercial/compras/nova", dataset, (world) => refuseOnce(sent, world));
      await fillPurchase(page);
      await page.getByRole("button", { name: "Registrar compra", exact: true }).click();
      const dialog = page.getByRole("alertdialog", { name: DIALOG });
      await dialog.getByRole("button", { name: "Voltar" }).click();

      await expect(dialog).toHaveCount(0);
      await expect(page.getByRole("textbox", { name: "Quantidade" })).toBeFocused();
      await expect(page.getByRole("textbox", { name: "Quantidade" })).toHaveValue(/900/);
      await expect(page.getByRole("alert").filter({ hasText: /\S/ })).toHaveCount(0);
      await expect(page).toHaveURL(/\/comercial\/compras\/nova$/);
      expect(sent).toHaveLength(1);
      await expectAccessible(page);
    });

    test("AC-3a: Esc behaves like 'Voltar'; Tab stays inside the dialog", async ({ page }) => {
      const sent: Sent[] = [];
      await open(page, "/comercial/compras/nova", dataset, (world) => refuseOnce(sent, world));
      await fillPurchase(page);
      await page.getByRole("button", { name: "Registrar compra", exact: true }).click();
      const dialog = page.getByRole("alertdialog", { name: DIALOG });
      await expect(dialog.getByRole("button", { name: "Voltar" })).toBeFocused();
      await page.keyboard.press("Tab");
      await expect(dialog.getByRole("button", { name: "Lançar assim" })).toBeFocused();
      await page.keyboard.press("Tab");
      await expect(dialog.getByRole("button", { name: "Voltar" })).toBeFocused();
      await page.keyboard.press("Escape");

      await expect(dialog).toHaveCount(0);
      await expect(page.getByRole("textbox", { name: "Quantidade" })).toBeFocused();
      expect(sent).toHaveLength(1);
    });

    test("confirms with the keyboard only and, after Voltar, a new submit asks again without the flag", async ({ page }) => {
      const sent: Sent[] = [];
      await open(page, "/comercial/compras/nova", dataset, (world) => refuseOnce(sent, world));
      await fillPurchase(page);
      await page.getByRole("textbox", { name: "Quantidade" }).press("Enter");
      const dialog = page.getByRole("alertdialog", { name: DIALOG });
      await expect(dialog).toBeVisible();
      await page.keyboard.press("Escape");
      await expect(page.getByRole("textbox", { name: "Quantidade" })).toBeFocused();

      await page.keyboard.press("Enter");
      await expect(dialog).toBeVisible();
      expect(sent).toHaveLength(2);
      expect(sent[1]).not.toHaveProperty("confirm_negative_balance");
      await page.keyboard.press("Tab");
      await page.keyboard.press("Enter");
      await expect(page).toHaveURL(/\/comercial\/compras\/[0-9a-f-]+$/);
      expect(sent).toHaveLength(3);
      expect(sent[2]).toMatchObject({ confirm_negative_balance: true });
    });

    test("Peneira Low 2: 'Registrar e adicionar outra' confirmed in the dialog clears the form, stays on the page and the next purchase starts without the flag", { tag: "@visual" }, async ({ page }) => {
      test.slow();
      const sent: Sent[] = [];
      await open(page, "/comercial/compras/nova", dataset, (world) => refuseOnce(sent, world));
      await fillPurchase(page);
      await page.getByRole("button", { name: "Registrar e adicionar outra" }).first().click();

      const dialog = page.getByRole("alertdialog", { name: DIALOG });
      await expect(dialog).toBeVisible();
      expect(sent).toHaveLength(1);
      await dialog.getByRole("button", { name: "Lançar assim" }).click();

      await expect(dialog).toHaveCount(0);
      expect(sent).toHaveLength(2);
      expect(sent[1]).toMatchObject({ confirm_negative_balance: true });
      // same as a normal save-and-add: no navigation, quantity and producer cleared, focus back on the producer
      await expect(page).toHaveURL(/\/comercial\/compras\/nova$/);
      await expect(page.getByRole("textbox", { name: "Quantidade" })).toHaveValue("");
      await expect(page.getByRole("combobox", { name: "Produtor" })).toBeFocused();
      await expect(page.getByRole("combobox", { name: "Produtor" })).not.toContainText(dataset.partner);
      await expectAccessible(page);

      // the second purchase must not inherit the confirmation
      await page.getByRole("combobox", { name: "Produtor" }).click();
      await page.getByRole("option").first().click();
      await page.getByRole("textbox", { name: "Quantidade" }).fill("700");
      await answerNote(page);
      await expect(page.getByText(/^Lousa usada: R\$/)).toBeVisible();
      await page.getByRole("button", { name: "Registrar compra", exact: true }).click();
      await expect(dialog).toBeVisible();
      expect(sent).toHaveLength(3);
      expect(sent[2]).not.toHaveProperty("confirm_negative_balance");
    });

    test("a purchase-contract fixation is resent with the flag too", async ({ page }) => {
      const sent: Sent[] = [];
      await open(page, `/comercial/compras/nova?contrato=${id(2)}`, dataset, (world) => refuseOnce(sent, world));
      await expect(page.getByRole("textbox", { name: "Quantidade" })).toBeFocused();
      await page.getByRole("textbox", { name: "Quantidade" }).fill("50");
      await answerNote(page);
      await page.getByRole("button", { name: "Registrar fixação", exact: true }).click();
      const dialog = page.getByRole("alertdialog", { name: DIALOG });
      await expect(dialog).toBeVisible();
      await dialog.getByRole("button", { name: "Voltar" }).click();
      await expect(page.getByRole("textbox", { name: "Quantidade" })).toBeFocused();
      await page.getByRole("button", { name: "Registrar fixação", exact: true }).click();
      await dialog.getByRole("button", { name: "Lançar assim" }).click();
      await expect(page.getByText("Fixação registrada", { exact: false }).first()).toBeVisible();
      expect(sent).toHaveLength(3);
      expect(sent[0]).toHaveProperty("contract");
      expect(sent[0]).not.toHaveProperty("confirm_negative_balance");
      expect(sent[2]).toMatchObject({ confirm_negative_balance: true });
      const { confirm_negative_balance: _flag, ...resent } = sent[2] as Sent;
      expect(resent).toEqual(sent[1]);
    });

    test("observes where the focus lands after a 409 on the confirmed request (design §4 is silent)", async ({ page }) => {
      const sent: Sent[] = [];
      await open(page, "/comercial/compras/nova", dataset, {
        "POST /purchases": (request) => {
          const body = request.postDataJSON() as Sent;
          sent.push(body);
          return body.confirm_negative_balance === true
            ? { status: 409, body: errorBody("conflict", "O saldo mudou. Atualize e tente de novo.") }
            : { status: 422, body: errorBody("negative_balance_unconfirmed", MESSAGE) };
        },
      });
      await fillPurchase(page);
      await page.getByRole("button", { name: "Registrar compra", exact: true }).click();
      const dialog = page.getByRole("alertdialog", { name: DIALOG });
      await dialog.getByRole("button", { name: "Lançar assim" }).click();
      await expect(dialog).toHaveCount(0);
      await expect(page.getByText("O saldo mudou. Atualize e tente de novo.")).toBeVisible();
      await expect(page).toHaveURL(/\/comercial\/compras\/nova$/);
      expect(sent).toHaveLength(2);
      await waitForAnimations(page);
      const landed = await page.evaluate(() => {
        const el = document.activeElement;
        if (!el || el === document.body) return "body";
        const label = el.getAttribute("aria-label") ?? (el.textContent ?? "").trim().slice(0, 40);
        return `${el.tagName.toLowerCase()}[role=${el.getAttribute("role") ?? ""}] "${label}"`;
      });
      test.info().annotations.push({ type: "focus-after-409", description: landed });
      console.log(`FOCUS-AFTER-409 ${dataset.name}: ${landed}`);
    });

    test("other 422s keep the existing placement and show no dialog", async ({ page }) => {
      await open(page, "/comercial/compras/nova", dataset, {
        "POST /purchases": () => ({ status: 422, body: errorBody("insufficient_stock", "Sem saldo suficiente.") }),
      });
      await fillPurchase(page);
      await page.getByRole("button", { name: "Registrar compra", exact: true }).click();
      await expect(page.getByText("Sem saldo suficiente.")).toBeVisible();
      await expect(page.getByRole("alertdialog")).toHaveCount(0);
      await expect(page.getByRole("textbox", { name: "Quantidade" })).toBeFocused();
    });
  });
}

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
        return { status: 201, body: { data: aMovement() } };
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
