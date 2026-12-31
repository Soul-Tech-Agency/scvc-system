import { expect, test } from "@playwright/test";

import { CONTRACT_ID, SALE_CONTRACT_ID, SALE_ID, WITHDRAWAL_ID } from "@/features/finance/test/factories";
import { pageOf } from "@/test/factories";

import { UNBROKEN, expectAccessible, expectReachable, id, open, type Dataset } from "./finance-commerce-world";
import { wcagViolations } from "./support/axe";
import { chooseFirstOption } from "./support/combobox";

const PARTNER = "CerealistaAgropecuariaDosProdutoresRuraisDeMariliaLtdaEFilhos";

const STRESS: Dataset = {
  name: "an unbroken partner, an unbroken product and unbroken notes",
  partner: PARTNER,
  product: UNBROKEN,
  notes: "EntregaNaUnidadeDeCimaPortaoDoisComAvisoAoVigiaDaGuaritaEConferenciaDaBalancaAntesDeDescarregarTodaACargaDoDia",
};

const ROUTES: ReadonlyArray<readonly [string, string]> = [
  ["/comercial/lousa", "Lousa"],
  ["/comercial/contratos", "Contratos"],
  [`/comercial/contratos/${SALE_CONTRACT_ID}`, ""],
  [`/comercial/contratos/${CONTRACT_ID}`, ""],
  [`/comercial/contratos/${id(2)}`, ""],
  [`/comercial/contratos/${id(3)}`, ""],
  [`/comercial/contratos/${SALE_CONTRACT_ID}/editar`, ""],
  ["/comercial/contratos/novo?tipo=sale", "Novo contrato"],
  ["/comercial/compras", "Compras de grão"],
  [`/comercial/compras/${id(10)}`, ""],
  [`/comercial/compras/${id(13)}`, ""],
  [`/comercial/compras/${id(17)}`, ""],
  ["/comercial/compras/nova", "Registrar compra"],
  [`/comercial/compras/nova?contrato=${id(2)}`, "Registrar compra"],
  ["/comercial/vendas", "Vendas"],
  ["/comercial/vendas/retiradas", "Retiradas da companhia"],
  [`/comercial/vendas/${SALE_ID}`, ""],
  [`/comercial/vendas/${id(20)}`, ""],
  [`/comercial/vendas/${id(22)}`, ""],
  [`/comercial/vendas/${id(26)}`, ""],
  ["/comercial/retiradas", "Retiradas"],
  [`/comercial/retiradas/${WITHDRAWAL_ID}`, ""],
  [`/comercial/retiradas/${id(30)}`, ""],
  [`/comercial/retiradas/${id(33)}`, ""],
];

test.describe(`Comercial with ${STRESS.name}`, () => {
  for (const [path, heading] of ROUTES) {
    test(`keeps ${path} inside the screen`, { tag: "@visual" }, async ({ page }) => {
      await open(page, path, STRESS);
      await expect(page.getByRole("heading", { level: 1, name: heading || undefined })).toBeVisible();
      await expectAccessible(page);
    });
  }

  test("keeps the link dialog without candidates inside the screen", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/comercial/contratos/${CONTRACT_ID}`, STRESS, {
      "GET /contracts": () => ({ status: 200, body: pageOf([]) }),
    });
    await page.getByRole("button", { name: "Mais ações" }).click();
    await page.getByRole("menuitem", { name: "Ligar a contrato de venda" }).click();
    const dialog = page.getByRole("dialog", { name: "Ligar a contrato de venda" });
    await expect(dialog.getByText(/^Nenhum contrato aberto de .* com quantidade livre\.$/)).toBeVisible();
    await expectReachable(page, dialog);
    expect(await wcagViolations(page)).toEqual([]);
    await expectAccessible(page);
  });

  test("keeps the link dialog with a candidate and its chooser inside the screen", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/comercial/contratos/${id(6)}`, STRESS, (world) => ({
      "GET /contracts": (request) => {
        const query = new URL(request.url()).searchParams;
        return { status: 200, body: pageOf(query.get("kind") === "sale" ? [{ ...world.saleFixar, id: id(7) }] : world.contracts) };
      },
    }));
    await page.getByRole("button", { name: "Mais ações" }).click();
    await page.getByRole("menuitem", { name: "Ligar a contrato de venda" }).click();
    const dialog = page.getByRole("dialog", { name: "Ligar a contrato de venda" });
    await expect(dialog.getByRole("textbox", { name: "Quantidade ligada" })).toBeVisible();
    await expectReachable(page, dialog);
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("combobox", { name: "Contrato de venda" }).click();
    await expect(page.getByRole("option").first()).toBeVisible();
    await expectReachable(page, page.getByRole("listbox"));
  });

  test("keeps the fixation dialog inside the screen", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, STRESS);
    await page.getByRole("button", { name: "Registrar fixação" }).first().click();
    const dialog = page.getByRole("dialog", { name: "Registrar fixação" });
    await expect(dialog.getByRole("textbox", { name: "Quantidade fixada" })).toBeFocused();
    await dialog.getByRole("textbox", { name: "Preço por saca (do comprador)" }).pressSequentially("13000");
    await expectReachable(page, dialog);
    await expectAccessible(page);
  });

  test("keeps the sale dialog without a contract of the buyer inside the screen", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/comercial/vendas/${id(20)}`, STRESS, {
      "GET /contracts": () => ({ status: 200, body: pageOf([]) }),
    });
    await page.getByRole("status").getByRole("button", { name: "Definir comprador e preço" }).click();
    const dialog = page.getByRole("dialog", { name: "Definir o comprador e o preço" });
    await dialog.getByRole("combobox", { name: "Comprador" }).click();
    await page.getByRole("option").first().click();
    await dialog.getByRole("radio", { name: "Contrato de venda" }).check();
    await expect(dialog.getByText(/^Nenhum contrato aberto de .* para a safra /)).toBeVisible();
    await expectReachable(page, dialog);
    expect(await wcagViolations(page)).toEqual([]);
    await expectAccessible(page);
  });

  test("keeps the close and remove confirmations of a contract inside the screen", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/comercial/contratos", STRESS);
    await page.getByRole("button", { name: /^Ações do contrato com / }).nth(1).click();
    await page.getByRole("menuitem", { name: "Encerrar contrato" }).click();
    const close = page.getByRole("alertdialog");
    await expectReachable(page, close);
    expect(await wcagViolations(page)).toEqual([]);
    await expectAccessible(page);
  });

  test("keeps the link removal confirmation inside the screen", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, STRESS);
    await page.getByRole("button", { name: /^Ações da ligação com / }).click();
    await page.getByRole("menuitem", { name: "Remover a ligação" }).click();
    const confirm = page.getByRole("alertdialog");
    await expectReachable(page, confirm);
    expect(await wcagViolations(page)).toEqual([]);
    await expectAccessible(page);
  });

  test("keeps the price dialog of a purchase in contract mode inside the screen", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/comercial/compras/${id(11)}`, STRESS);
    await page.getByRole("status").getByRole("button", { name: "Definir preço" }).click();
    const dialog = page.getByRole("dialog", { name: /^Definir o preço da compra de / });
    await dialog.getByRole("radio", { name: "Por um contrato" }).check();
    await dialog.getByRole("combobox", { name: "Contrato" }).click();
    await page.getByRole("option").first().click();
    await expectReachable(page, dialog);
    expect(await dialog.evaluate((element) => element.scrollWidth - element.clientWidth)).toBeLessThanOrEqual(0);
    await expectAccessible(page);
  });

  test("keeps the purchase form with a chosen producer and contract inside the screen", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    await open(page, "/comercial/compras/nova", STRESS);
    await chooseFirstOption(page, page.getByRole("combobox", { name: "Produtor" }));
    await chooseFirstOption(page, page.getByRole("combobox", { name: "Produto", exact: true }));
    await expect(page.getByRole("combobox", { name: "Safra" })).toContainText("2025/26");
    await page.getByRole("textbox", { name: "Quantidade" }).fill("100");
    await page.getByRole("radio", { name: "Por um contrato" }).check();
    await chooseFirstOption(page, page.getByRole("combobox", { name: "Contrato" }));
    await expectAccessible(page);
  });
});
