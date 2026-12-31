import { expect, test } from "@playwright/test";

import { TITLE_ID } from "@/features/inventory/test/finance-factories";
import { aProduct, aStockBalance, errorBody, pageOf } from "@/test/factories";

import { expectAccessible, openFinance as open, reply } from "./inventory-finance-mock";
import { chooseSaleAndReachTheBuyer } from "./inventory-steps";
import { owner } from "./support/mock-api";

const diesel = aProduct({ id: "d1", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
const dieselForm = {
  "GET /products": () => reply(pageOf([diesel], 20)),
  "GET /products/*": () => reply({ data: diesel }),
  "GET /stock-balances": () =>
    reply(
      pageOf(
        [
          aStockBalance({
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
          }),
        ],
        100,
      ),
    ),
};

test.describe("Estorno com conta baixada", () => {
  test("warns about the baixa of the purchase's conta inside the dialog, accessible at every width", { tag: "@visual" }, async ({ page }) => {
    const calls = await open(page, "/estoque/movimentos/m1");

    await page.getByRole("button", { name: "Estornar" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Estornar a compra de Soja?" });
    const warning = dialog.getByRole("note");
    await expect(warning).toContainText("A conta a pagar desta compra tem baixa de R$ 109.800,00.");
    await expect(warning).toContainText("Estorne a baixa antes, para a conta sair junto.");
    await expect(warning.getByRole("link", { name: "Ver a conta a pagar" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    expect(calls).toContain("GET /purchases/pu1");
    await expectAccessible(page);
  });

  test("warns about the baixa of the sale's conta a receber", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/estoque/movimentos/m4");

    await page.getByRole("button", { name: "Estornar" }).click();
    const warning = page.getByRole("alertdialog", { name: "Estornar a venda de Soja?" }).getByRole("note");
    await expect(warning).toContainText("A conta a receber desta venda tem baixa de R$ 109.800,00.");
    await expect(warning.getByRole("link", { name: "Ver a conta a receber" })).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Venda no registro de movimento", () => {
  test("shows the price line with the acréscimo under the buyer, accessible at every width", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/estoque/movimentos/novo?tipo=transfer", dieselForm);

    await chooseSaleAndReachTheBuyer(page);
    const para = page.getByRole("group", { name: "Para" });
    await expect(para).toContainText(
      "O financeiro cobra a última lousa lançada mais R$ 15,00 por saca. Se não houver nenhuma lousa, a venda fica sem preço até alguém que pode editar vendas informar.",
    );
    const link = para.getByRole("link", { name: "Ver as configurações (abre em outra aba)", exact: true });
    await expect(link).toHaveAttribute("href", "/financeiro/configuracoes");
    await expect(link).toHaveAttribute("target", "_blank");
    await expect(link).toHaveAttribute("rel", "noopener");
    await expectAccessible(page);
  });

  test("leaves the price line out when the settings can not be read", { tag: "@visual" }, async ({ page }) => {
    let reads = 0;
    await open(page, "/estoque/movimentos/novo?tipo=transfer", {
      ...dieselForm,
      "GET /finance/settings": () => {
        reads += 1;
        return { status: 403, body: errorBody("forbidden", "Você não tem permissão.") };
      },
    });

    await chooseSaleAndReachTheBuyer(page);
    const para = page.getByRole("group", { name: "Para" });
    await expect(para.getByRole("combobox", { name: "Dono" })).toBeVisible();
    await expect.poll(() => reads).toBe(1);
    await expect(para.locator('[data-slot="skeleton"]')).toHaveCount(0);
    await expect(para.getByText(/O financeiro cobra/)).toHaveCount(0);
    await expectAccessible(page);
  });
});
