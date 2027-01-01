import { expect, test, type Page } from "@playwright/test";

import {
  ACCOUNT_ID,
  CARRIER_ID,
  DIESEL_ID,
  FREIGHT_ID,
  INPUT_PURCHASE_ID,
  PARTNER_ID,
  TICKET_ID,
  TITLE_ID,
  aCategory,
  aFreight,
  aTicket,
  anAccount,
  anInputPurchase,
  anInputPurchaseItem,
  someSettings,
} from "@/features/finance/test/factories";
import { aCompany, aMovement, aMovementLine, aPartner, aProduct, errorBody, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { applyFilters, isPhone, openFilters } from "./support/phone-filters";
import { mockApi, owner, signedIn, storeActiveCompany, type Handlers, horizontalOverflow } from "./support/mock-api";

const posto = aPartner({ id: PARTNER_ID, name: "Posto Boa Estrada", types: ["customer"] });
const alfa = aPartner({ id: CARRIER_ID, name: "Transp. Alfa", types: ["carrier"] });
const diesel = aProduct({ id: DIESEL_ID, name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
const urea = aProduct({
  id: "01960000-0000-7000-8000-0000000000d3",
  name: "Ureia 46%",
  category: "fertilizer",
  subcategory: "urea",
  unit: "kilogram",
});
const seed = aProduct({
  id: "01960000-0000-7000-8000-0000000000d4",
  name: "Semente Exemplo",
  category: "seed",
  package_grams: 20_000,
});
const soja = aProduct();
const purchase = anInputPurchase();
const entry = aMovement({
  id: "01960000-0000-7000-8000-000000000301",
  kind: "entry",
  origin: "input_purchase",
  origin_id: INPUT_PURCHASE_ID,
  transfer_purpose: null,
  lines: [aMovementLine({ product_name: "Diesel S10", quantity: 2_000_000 })],
});
const canceled = anInputPurchase({
  id: "01960000-0000-7000-8000-0000000001d2",
  supplier_name: "Agro Sul",
  invoice_number: null,
  status: "canceled",
  items: [anInputPurchaseItem({ product_name: "Ureia 46%", product_unit: "kilogram", quantity: 500_000, cost: 2_200_000 }), anInputPurchaseItem()],
  total: 3_400_000,
  title_id: null,
});
const reverted = anInputPurchase({
  id: "01960000-0000-7000-8000-0000000001d3",
  status: "reverted",
  title_has_settlements: true,
});
const informed = aFreight({
  id: "01960000-0000-7000-8000-0000000001c2",
  carrier_name: "Transp. Beta",
  ticket_id: null,
  ticket_scale_code: null,
  terms: "fob",
  company_pays: false,
  payment: null,
  informed_value: 320_000,
  title_id: null,
  title_has_settlements: null,
});
const settledFreight = aFreight({
  id: "01960000-0000-7000-8000-0000000001c3",
  carrier_name: "Transp. Gama",
  title_has_settlements: true,
});

function operations(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /finance/settings": () => ({ status: 200, body: { data: someSettings() } }),
    "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
    "GET /accounts/*": () => ({ status: 200, body: { data: anAccount() } }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory({ name: "Combustível" })]) }),
    "GET /categories/*": () => ({ status: 200, body: { data: aCategory({ name: "Combustível" }) } }),
    "GET /partners": () => ({ status: 200, body: pageOf([posto, alfa]) }),
    "GET /partners/*": (_request, [id]) => ({ status: 200, body: { data: id === CARRIER_ID ? alfa : posto } }),
    "GET /products": () => ({ status: 200, body: pageOf([diesel, urea, soja]) }),
    "GET /products/*": () => ({ status: 200, body: { data: diesel } }),
    "GET /input-purchases": () => ({ status: 200, body: pageOf([purchase, canceled, reverted], 20) }),
    "GET /input-purchases/*": () => ({ status: 200, body: { data: purchase } }),
    "GET /movements": () => ({ status: 200, body: pageOf([entry]) }),
    "GET /invoices": () => ({ status: 200, body: pageOf([]) }),
    "GET /freights": () => ({ status: 200, body: pageOf([aFreight(), informed, settledFreight], 20) }),
    "GET /freights/*": () => ({ status: 200, body: { data: aFreight() } }),
    "GET /tickets": (request) => {
      const code = new URL(request.url()).searchParams.get("scale_code");
      return { status: 200, body: pageOf(code === "48213" ? [aTicket()] : [], 20) };
    },
    "GET /tickets/*": () => ({ status: 200, body: { data: aTicket() } }),
    ...extra,
  };
}

async function open(page: Page, path: string, handlers: Handlers = operations(), companyId = owner.id) {
  await storeActiveCompany(page, companyId);
  const calls = await mockApi(page, handlers);
  await page.goto(path);
  await waitForHydration(page);
  return calls;
}

async function expectAccessible(page: Page) {
  await page.mouse.move(0, 0);
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test.describe("Compras de insumos: the list", () => {
  test("lists the row actions in the spec's order and opens the estorno from the row", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/compras-de-insumos");

    await expect(page.getByText("3 compras")).toBeVisible();
    await expect(page.getByText("Ureia 46% e mais 1 item").filter({ visible: true }).first()).toBeVisible();
    await expect(page.getByText(/sem nota/).first()).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Ações da compra de insumos de Posto Boa Estrada" }).first().click();
    const items = page.getByRole("menu").getByRole("menuitem");
    await expect(items).toHaveText(["Ver compra", "Ver conta a pagar", "Ver movimentos", "Estornar compra", "Ver histórico"]);
    await page.getByRole("menuitem", { name: "Estornar compra" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Estornar a compra de insumos?" });
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Ações da compra de insumos de Posto Boa Estrada" }).first()).toBeFocused();
  });

  test("offers only the actions that fit a canceled purchase", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/compras-de-insumos?situacao=canceled", {
      ...operations(),
      "GET /input-purchases": () => ({ status: 200, body: pageOf([canceled], 20) }),
    });

    await page.getByRole("button", { name: "Ações da compra de insumos de Agro Sul" }).click();
    await expect(page.getByRole("menu").getByRole("menuitem")).toHaveText(["Ver compra", "Ver movimentos", "Ver histórico"]);
    await page.keyboard.press("Escape");
    if (isPhone(page)) {
      // On a phone the state is shown as the phone-only chip of the bar.
      await expect(page.getByRole("button", { name: /Situação: Canceladas/ })).toBeVisible();
    } else {
      await expect(page.getByRole("combobox", { name: "Situação: Canceladas" })).toBeVisible();
    }
    await expectAccessible(page);
  });

  test("filters by situation and by the period and clears them", { tag: "@visual" }, async ({ page }) => {
    const queries: string[] = [];
    await open(
      page,
      "/financeiro/compras-de-insumos",
      operations({
        "GET /input-purchases": (request) => {
          queries.push(new URL(request.url()).search);
          return { status: 200, body: pageOf([purchase], 20) };
        },
      }),
    );

    const filters = await openFilters(page);
    await expect(filters.getByRole("button", { name: /Período: Últimos 30 dias/ })).toBeVisible();
    await filters.getByRole("combobox", { name: "Situação: Todas" }).click();
    await expect(page.getByRole("option")).toHaveText(["Todas", "Registradas", "Canceladas", "Desfeitas"]);
    await page.getByRole("option", { name: "Desfeitas" }).click();
    await applyFilters(page);
    await expect(page).toHaveURL(/situacao=reverted/);
    await expect.poll(() => queries.at(-1)).toContain("status=reverted");
    await expect.poll(() => queries.at(-1)).toMatch(/from=\d{4}-\d{2}-\d{2}/);
    await expect.poll(() => queries.at(-1)).toMatch(/to=\d{4}-\d{2}-\d{2}/);
    await page.getByRole("button", { name: "Limpar filtros" }).click();
    await expect(page).not.toHaveURL(/situacao=/);
    await expectAccessible(page);
  });

  test("shows the empty period with its two ways out and the filtered empty list", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/compras-de-insumos", {
      ...operations(),
      "GET /input-purchases": () => ({ status: 200, body: pageOf([], 20) }),
    });

    await expect(page.getByRole("heading", { name: "Nenhuma compra de insumos neste período" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Mudar o período" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Registrar compra de insumos" }).first()).toBeVisible();
    await expectAccessible(page);

    await page.goto("/financeiro/compras-de-insumos?situacao=reverted");
    await expect(page.getByRole("heading", { name: "Nada encontrado" })).toBeVisible();
    await expect(
      page.getByText("Nenhuma compra corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros."),
    ).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Uma compra de insumos: the status block", () => {
  test("waits for the stock and says so when the entries appear", { tag: "@visual" }, async ({ page }) => {
    test.setTimeout(60_000);
    let reads = 0;
    await open(page, `/financeiro/compras-de-insumos/${INPUT_PURCHASE_ID}`, {
      ...operations(),
      "GET /movements": () => {
        reads += 1;
        return { status: 200, body: pageOf(reads <= 2 ? [] : [entry]) };
      },
    });

    await expect(page.getByRole("heading", { level: 2, name: "Situação: Registrada" })).toBeVisible();
    await expect(
      page.getByText("Aguardando o estoque: as entradas ainda não foram registradas. Costuma levar poucos segundos."),
    ).toBeVisible();
    await expect(page.getByRole("button", { name: "Estornar compra" })).toHaveCount(0);
    await expectAccessible(page);

    await expect(page.getByText(/O estoque registrou as entradas\./).first()).toBeVisible({ timeout: 20_000 });
    await expect(page.getByRole("link", { name: "Ver os movimentos" }).first()).toBeVisible();
    await expect(page.getByRole("button", { name: "Estornar compra" })).toBeVisible();
    await expectAccessible(page);
  });

  test("explains a canceled purchase", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/financeiro/compras-de-insumos/${canceled.id}`, {
      ...operations(),
      "GET /input-purchases/*": () => ({ status: 200, body: { data: canceled } }),
    });
    await expect(page.getByRole("heading", { level: 2, name: "Situação: Cancelada" })).toBeVisible();
    await expect(
      page.getByText("Esta compra foi cancelada e não gera conta a pagar. As entradas dela foram estornadas no estoque."),
    ).toBeVisible();
    await expect(page.getByText("Nada a corrigir: esta compra não vale.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Estornar compra" })).toHaveCount(0);
    await expectAccessible(page);
  });

  test("explains an undone purchase", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/financeiro/compras-de-insumos/${reverted.id}`, {
      ...operations(),
      "GET /input-purchases/*": () => ({ status: 200, body: { data: reverted } }),
    });
    await expect(page.getByRole("heading", { level: 2, name: "Situação: Desfeita" })).toBeVisible();
    await expect(
      page.getByText(
        "O estoque estornou as entradas desta compra, mas a conta a pagar já tinha baixa e foi mantida. Estorne as baixas da conta para fechá-la.",
      ),
    ).toBeVisible();
    await expect(page.getByText("Estorne as baixas da conta a pagar.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Ver a conta a pagar" }).first()).toBeVisible();
    await expectAccessible(page);
  });

  test("warns that a baixa keeps the conta when the purchase is reversed", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/financeiro/compras-de-insumos/${INPUT_PURCHASE_ID}`, {
      ...operations(),
      "GET /input-purchases/*": () => ({
        status: 200,
        body: { data: anInputPurchase({ title_has_settlements: true }) },
      }),
    });

    await expect(
      page.getByText(
        "A conta a pagar desta compra tem baixa. Estorne a baixa antes: com baixa, a compra não é desfeita.",
      ),
    ).toBeVisible();
    await expect(page.getByRole("link", { name: "Editar a conta" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}/editar`,
    );
    await expectAccessible(page);
  });

  test("shows the status block without the stock lines to a member without movement:read", { tag: "@visual" }, async ({ page }) => {
    const clerk = aCompany({
      id: "c-clerk",
      membership: {
        member_id: "m-clerk",
        role: "restricted",
        permissions: ["input_purchase:read", "title:read"], effective_permissions: ["input_purchase:read", "title:read"],
      },
    });
    await open(
      page,
      `/financeiro/compras-de-insumos/${INPUT_PURCHASE_ID}`,
      { ...operations(), ...signedIn({ companies: [clerk] }) },
      clerk.id,
    );

    await expect(page.getByRole("heading", { level: 2, name: "Situação: Registrada" })).toBeVisible();
    await expect(page.getByText(/Aguardando o estoque/)).toHaveCount(0);
    await expect(page.getByRole("link", { name: "Ver os movimentos" })).toHaveCount(0);
    await expect(page.getByRole("link", { name: "Ver a conta a pagar" }).first()).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Registrar compra de insumos", () => {
  test("pays the purchase right away from an account, following the purchase date", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await open(
      page,
      "/financeiro/compras-de-insumos/nova",
      operations({
        "POST /input-purchases": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: purchase } };
        },
      }),
    );

    await page.getByRole("combobox", { name: "Fornecedor" }).click();
    await page.getByRole("option", { name: /^Posto Boa Estrada/ }).click();
    await page.getByRole("combobox", { name: "Categoria" }).click();
    await page.getByRole("option", { name: "Combustível" }).click();
    await page.getByRole("combobox", { name: "Produto do item 1" }).click();
    await page.getByRole("option", { name: /^Diesel S10/ }).click();
    await page.getByRole("textbox", { name: "Quantidade do item 1" }).fill("2000");
    await page.getByRole("textbox", { name: "Custo total do item 1" }).fill("12.000,00");
    await expect(page.getByText("R$ 6,00 / L").first()).toBeVisible();
    await expect(page.getByText("Total da compra: R$ 12.000,00").first()).toBeVisible();

    await page.getByRole("textbox", { name: "Data da compra" }).fill("10/10/2026");
    await page.getByRole("textbox", { name: "Nota (opcional)" }).fill("123456");
    await expect(
      page.getByText("A conta a pagar será descrita como “Compra de insumos (NF 123456) em 10/10/2026”."),
    ).toBeVisible();

    await page.getByText("Já foi pago", { exact: true }).click();
    await expect(page.getByRole("combobox", { name: "Pago com a conta" })).toContainText("Sicredi Principal");
    await expect(page.getByRole("textbox", { name: "Data do pagamento" })).toHaveValue("10/10/2026");
    await expect(
      page.getByText("A conta a pagar nasce já paga: sai R$ 12.000,00 da conta Sicredi Principal em 10/10/2026."),
    ).toBeVisible();
    await page.getByRole("textbox", { name: "Data do pagamento" }).fill("11/10/2026");
    await page.getByRole("textbox", { name: "Data da compra" }).fill("09/10/2026");
    await expect(page.getByRole("textbox", { name: "Data do pagamento" })).toHaveValue("11/10/2026");
    await expectAccessible(page);

    await page.getByRole("button", { name: "Registrar compra de insumos" }).click();
    await expect(page.getByText("Compra de insumos registrada.")).toBeVisible();
    expect(body).toEqual({
      supplier_id: PARTNER_ID,
      purchased_on: "2026-10-09",
      invoice_number: "123456",
      category_id: aCategory().id,
      items: [{ product_id: DIESEL_ID, quantity: 2_000_000, cost: 1_200_000 }],
      paid_from: { account_id: ACCOUNT_ID, settled_on: "2026-10-11" },
    });
  });

  test("types a seed by the package, with the keyboard", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      "/financeiro/compras-de-insumos/nova",
      operations({ "GET /products": () => ({ status: 200, body: pageOf([seed, urea]) }) }),
    );
    const kilos = page.getByRole("textbox", { name: "Quantidade do item 1" });
    const packages = page.getByRole("textbox", { name: "Embalagens de 20 kg do item 1 (opcional)" });
    await expect(packages).toHaveCount(0);
    await page.getByRole("combobox", { name: "Produto do item 1" }).click();
    await page.getByRole("option", { name: /^Semente Exemplo/ }).click();
    await kilos.focus();
    await page.keyboard.press("Tab");
    await expect(packages).toBeFocused();
    await expect(page.getByText("Informe a quantidade.")).toHaveCount(0);
    await page.keyboard.type("40");
    await expect(kilos).toHaveValue("800");
    await page.keyboard.press("Tab");
    await expect(page.getByRole("textbox", { name: "Custo total do item 1" })).toBeFocused();
    await page.keyboard.type("440000");
    await expect(page.getByText("R$ 5,50 / kg")).toBeVisible();
    await expect(page.getByText("R$ 110,00 por embalagem")).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("combobox", { name: "Produto do item 1" }).click();
    await page.getByRole("option", { name: /^Ureia 46%/ }).click();
    await expect(packages).toHaveCount(0);
    await expect(kilos).toHaveValue("");
    await expect(kilos).toHaveAccessibleDescription("Quantidade apagada. Digite de novo.");
    await expectAccessible(page);
  });

  test("adds, removes and totals items and shows the grain product disabled", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/compras-de-insumos/nova");

    await page.getByRole("button", { name: "Adicionar item" }).click();
    await expect(page.getByRole("combobox", { name: "Produto do item 2" })).toBeFocused();
    await page.keyboard.press("Enter");
    const grain = page.getByRole("option", { name: /Soja/ });
    await expect(grain).toHaveAttribute("aria-disabled", "true");
    await expect(grain).toContainText("É grão: use a compra de grão.");
    await page.getByRole("option", { name: /^Ureia 46%/ }).click();
    await page.getByRole("textbox", { name: "Quantidade do item 2" }).fill("500");
    await page.getByRole("textbox", { name: "Custo total do item 2" }).fill("1.000,00");
    await expect(page.getByText("R$ 2,00 / kg").first()).toBeVisible();
    await expect(page.getByText("Total da compra: R$ 1.000,00").first()).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Remover o item 2" }).click();
    await expect(page.getByRole("combobox", { name: "Produto do item 2" })).toHaveCount(0);
    await expect(page.getByRole("combobox", { name: "Produto do item 1" })).toBeFocused();
    await expect(page.getByRole("button", { name: /^Remover o item/ })).toHaveCount(0);
  });

  test("places the grain refusal under the product and keeps what was typed", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      "/financeiro/compras-de-insumos/nova",
      operations({
        "POST /input-purchases": () => ({
          status: 422,
          body: errorBody("product_is_grain", "O produto é grão. Use a compra de grão.", "items.0.product_id"),
        }),
      }),
    );

    await page.getByRole("combobox", { name: "Fornecedor" }).click();
    await page.getByRole("option", { name: /^Posto Boa Estrada/ }).click();
    await page.getByRole("combobox", { name: "Categoria" }).click();
    await page.getByRole("option", { name: "Combustível" }).click();
    await page.getByRole("combobox", { name: "Produto do item 1" }).click();
    await page.getByRole("option", { name: /^Diesel S10/ }).click();
    await page.getByRole("textbox", { name: "Quantidade do item 1" }).fill("10");
    await page.getByRole("textbox", { name: "Custo total do item 1" }).fill("60,00");
    await page.getByRole("button", { name: "Registrar compra de insumos" }).click();

    const product = page.getByRole("combobox", { name: "Produto do item 1" });
    await expect(product).toHaveAccessibleDescription(/O produto é grão\. Use a compra de grão\./);
    await expect(page.getByRole("textbox", { name: "Custo total do item 1" })).toHaveValue("60,00");
    await expectAccessible(page);
  });

  test("keeps the button disabled without permission to read the products", { tag: "@visual" }, async ({ page }) => {
    const clerk = aCompany({
      id: "c-clerk",
      membership: {
        member_id: "m-clerk",
        role: "restricted",
        permissions: ["input_purchase:create", "partner:read", "category:read"], effective_permissions: ["input_purchase:create", "partner:read", "category:read"],
      },
    });
    await open(
      page,
      "/financeiro/compras-de-insumos/nova",
      { ...operations(), ...signedIn({ companies: [clerk] }) },
      clerk.id,
    );

    await expect(page.getByText("Você não tem permissão para ver os produtos.").first()).toBeVisible();
    await expect(page.getByRole("button", { name: "Registrar compra de insumos" })).toBeDisabled();
    await expectAccessible(page);
  });

  test("refuses a total of zero and an item without a product", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/compras-de-insumos/nova");

    await page.getByRole("button", { name: "Registrar compra de insumos" }).click();
    await expect(page.getByText("Escolha o fornecedor.")).toBeVisible();
    await expect(page.getByText("Escolha o produto.")).toBeVisible();
    await expect(page.getByText("O total da compra precisa ser maior que zero.")).toBeVisible();
    await expect(page.getByText("Corrija os campos marcados para continuar.")).toBeVisible();
    await expect(page.getByRole("combobox", { name: "Fornecedor" })).toBeFocused();
    await expectAccessible(page);
  });
});

test.describe("Fretes: the list", () => {
  test("lists the row actions and says why a freight with a baixa is not removed", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/fretes");

    await expect(page.getByText("3 fretes")).toBeVisible();
    await expect(page.getByText(/informado:/).first()).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Ações do frete de Transp. Alfa" }).click();
    await expect(page.getByRole("menu").getByRole("menuitem")).toHaveText([
      "Editar",
      "Ver ticket",
      "Ver conta a pagar",
      "Ver histórico",
      "Remover",
    ]);
    await page.keyboard.press("Escape");

    await page.getByRole("button", { name: "Ações do frete de Transp. Gama" }).click();
    const remove = page.getByRole("menuitem", { name: /Remover/ });
    await expect(remove).toHaveAttribute("aria-disabled", "true");
    await expect(remove).toHaveAccessibleDescription("A conta a pagar já tem baixa.");
    await page.keyboard.press("Escape");

    await page.getByRole("button", { name: "Ações do frete de Transp. Beta" }).click();
    await expect(page.getByRole("menu").getByRole("menuitem")).toHaveText(["Editar", "Ver histórico", "Remover"]);
  });

  test("explains the refusal for a baixa inside the dialog with the way to the conta", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      "/financeiro/fretes",
      operations({
        "DELETE /freights/*": () => ({
          status: 422,
          body: errorBody("title_has_settlements", "A conta a pagar do frete tem baixa."),
        }),
      }),
    );

    await page.getByRole("button", { name: "Ações do frete de Transp. Alfa" }).click();
    await page.getByRole("menuitem", { name: "Remover" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Remover o frete de Transp. Alfa?" });
    await expect(dialog).toContainText(
      "Ele sai da lista de fretes e a conta a pagar dele fica no histórico como Estornada. Só é possível enquanto a conta não tem baixa. Esta ação não pode ser desfeita.",
    );
    await dialog.getByRole("button", { name: "Remover" }).click();
    await expect(dialog.getByText("A conta a pagar do frete tem baixa.")).toBeVisible();
    await expect(dialog.getByText("Estorne a baixa da conta a pagar do frete e tente de novo.")).toBeVisible();
    await expect(dialog.getByRole("link", { name: "Ver a conta a pagar" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("removes a freight the other side pays and returns the focus to the heading", async ({ page }) => {
    let removed = false;
    await open(
      page,
      "/financeiro/fretes",
      operations({
        "GET /freights": () => ({
          status: 200,
          body: pageOf(removed ? [aFreight(), settledFreight] : [aFreight(), informed, settledFreight], 20),
        }),
        "DELETE /freights/*": () => {
          removed = true;
          return { status: 200, body: { data: informed } };
        },
      }),
    );

    await page.getByRole("button", { name: "Ações do frete de Transp. Beta" }).click();
    await page.getByRole("menuitem", { name: "Remover" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Remover o frete de Transp. Beta?" });
    await expect(dialog).toContainText("Ele sai da lista de fretes. Esta ação não pode ser desfeita.");
    await dialog.getByRole("button", { name: "Remover" }).click();
    await expect(page.getByText("Frete removido.")).toBeVisible();
    await expect(page.getByRole("heading", { level: 1, name: "Fretes" })).toBeFocused();
  });

  test("keeps the chip of one ticket and clears it", async ({ page }) => {
    const queries: string[] = [];
    await open(
      page,
      `/financeiro/fretes?ticket=${TICKET_ID}`,
      operations({
        "GET /freights": (request) => {
          queries.push(new URL(request.url()).search);
          return { status: 200, body: pageOf([aFreight()], 20) };
        },
      }),
    );

    await expect(page.getByRole("button", { name: /Só deste ticket: 48213/ })).toBeVisible();
    await expect.poll(() => queries.at(-1)).toContain(`ticket_id=${TICKET_ID}`);
    expect(queries.at(-1)).not.toMatch(/from=/);
    await page.getByRole("button", { name: /Só deste ticket/ }).click();
    await expect(page).not.toHaveURL(/ticket=/);
    await expect.poll(() => queries.at(-1)).toMatch(/from=\d{4}-\d{2}-\d{2}/);
  });

  test("filters by who pays", { tag: "@visual" }, async ({ page }) => {
    const queries: string[] = [];
    await open(
      page,
      "/financeiro/fretes",
      operations({
        "GET /freights": (request) => {
          queries.push(new URL(request.url()).search);
          return { status: 200, body: pageOf([informed], 20) };
        },
      }),
    );

    const filters = await openFilters(page);
    await filters.getByRole("combobox", { name: "Quem paga: Todos" }).click();
    await expect(page.getByRole("option")).toHaveText(["Todos", "A companhia paga", "O outro lado paga"]);
    await page.getByRole("option", { name: "O outro lado paga" }).click();
    await applyFilters(page);
    await expect(page).toHaveURL(/paga=false/);
    await expect.poll(() => queries.at(-1)).toContain("company_pays=false");
    await expectAccessible(page);
  });

  test("shows the empty period and the empty filter", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/fretes", {
      ...operations(),
      "GET /freights": () => ({ status: 200, body: pageOf([], 20) }),
    });

    await expect(page.getByRole("heading", { name: "Nenhum frete neste período" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Mudar o período" })).toBeVisible();
    await expectAccessible(page);
    await page.goto("/financeiro/fretes?paga=true");
    await expect(page.getByRole("heading", { name: "Nada encontrado" })).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Registrar ou editar frete", () => {
  const farm = aCompany({ id: "c-farm", kind: "farm", name: "Fazenda Santa Luzia" });

  test("registers a fixed freight the company pays, with no ticket on a farm", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await open(
      page,
      "/financeiro/fretes/novo",
      {
        ...operations({
          "POST /freights": (request) => {
            body = request.postDataJSON();
            return { status: 201, body: { data: aFreight() } };
          },
        }),
        ...signedIn({ companies: [farm] }),
      },
      farm.id,
    );

    await expect(page.getByRole("textbox", { name: "Código do ticket" })).toHaveCount(0);
    await expect(page.getByRole("combobox", { name: "Transportadora" })).toBeFocused();
    await page.getByRole("combobox", { name: "Transportadora" }).click();
    await page.getByRole("option", { name: /^Transp\. Alfa/ }).click();
    await page.getByText("CIF", { exact: true }).click();
    await page.getByText("A companhia paga", { exact: true }).click();
    await page.getByRole("combobox", { name: "Forma de cobrança" }).click();
    await page.getByRole("option", { name: "Valor fixo" }).click();
    await expect(page.getByRole("textbox", { name: "Toneladas" })).toHaveCount(0);
    await page.getByRole("textbox", { name: "Valor do frete" }).fill("1.500,00");
    await page.getByRole("textbox", { name: "Vencimento da conta a pagar" }).fill("20/11/2026");
    await expect(page.getByText("Valor do frete: R$ 1.500,00").first()).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Registrar frete" }).click();
    await expect(page.getByText("Frete registrado.")).toBeVisible();
    expect(body).toEqual({
      carrier_id: CARRIER_ID,
      terms: "cif",
      company_pays: true,
      payment: { method: "fixed", rate: 150_000, due_on: "2026-11-20" },
    });
  });

  test("works the value out by km and records the informed value when the other side pays", { tag: "@visual" }, async ({ page }) => {
    const bodies: unknown[] = [];
    await open(
      page,
      "/financeiro/fretes/novo",
      {
        ...operations({
          "POST /freights": (request) => {
            bodies.push(request.postDataJSON());
            return { status: 201, body: { data: aFreight() } };
          },
        }),
        ...signedIn({ companies: [farm] }),
      },
      farm.id,
    );

    await page.getByRole("combobox", { name: "Transportadora" }).click();
    await page.getByRole("option", { name: /^Transp\. Alfa/ }).click();
    await page.getByText("FOB", { exact: true }).click();
    await page.getByText("A companhia paga", { exact: true }).click();
    await page.getByRole("combobox", { name: "Forma de cobrança" }).click();
    await page.getByRole("option", { name: "Por km" }).click();
    await page.getByRole("textbox", { name: "Valor por km" }).fill("8,50");
    await page.getByRole("textbox", { name: "Quilômetros" }).fill("120,5");
    await page.getByRole("textbox", { name: "Vencimento da conta a pagar" }).fill("20/11/2026");
    await expect(page.getByText("Valor do frete: R$ 1.024,25").first()).toBeVisible();
    await page.getByRole("textbox", { name: "Quilômetros" }).fill("1,2345");
    await page.getByRole("button", { name: "Registrar frete" }).click();
    await expect(page.getByText("Use até 3 casas decimais.")).toBeVisible();
    await page.getByRole("textbox", { name: "Quilômetros" }).fill("120,5");
    await page.getByRole("button", { name: "Registrar frete" }).click();
    await expect(page.getByText("Frete registrado.")).toBeVisible();
    expect(bodies[0]).toMatchObject({ payment: { method: "per_km", rate: 850, measure: "120.5" } });

    await page.goto("/financeiro/fretes/novo");
    await page.getByRole("combobox", { name: "Transportadora" }).click();
    await page.getByRole("option", { name: /^Transp\. Alfa/ }).click();
    await page.getByText("FOB", { exact: true }).click();
    await page.getByText("O outro lado paga", { exact: true }).click();
    await expect(page.getByText("O outro lado paga este frete. Aqui ele fica só registrado, sem conta a pagar.")).toBeVisible();
    await page.getByRole("textbox", { name: "Valor informado pela transportadora (opcional)" }).fill("3.200,00");
    await expectAccessible(page);
    await page.getByRole("button", { name: "Registrar frete" }).click();
    await expect(page.getByText("Frete registrado.").first()).toBeVisible();
    expect(bodies[1]).toEqual({
      carrier_id: CARRIER_ID,
      terms: "fob",
      company_pays: false,
      informed_value: 320_000,
    });
  });

  test("finds the ticket by its code and decides who pays from it", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await open(
      page,
      "/financeiro/fretes/novo",
      operations({
        "POST /freights": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: aFreight() } };
        },
      }),
    );

    await page.getByRole("textbox", { name: "Código do ticket" }).fill("99999");
    await page.getByRole("button", { name: "Buscar" }).click();
    await expect(page.getByText("Nenhum ticket com este código.").first()).toBeVisible();
    await page.getByRole("textbox", { name: "Código do ticket" }).fill("48213");
    await page.getByRole("button", { name: "Buscar" }).click();
    await expect(page.getByText("Ticket 48213 · Saída · Soja · 18.000 kg líquidos · 14/10/2026")).toBeVisible();
    await expect(page.getByRole("combobox", { name: "Transportadora" })).toContainText("Transp. Alfa");
    await page.getByText("FOB", { exact: true }).click();
    await expect(page.getByText("O outro lado paga este frete: é uma saída com FOB.")).toBeVisible();
    await page.getByText("CIF", { exact: true }).click();
    await expect(page.getByText("A companhia paga este frete: é uma saída com CIF.")).toBeVisible();
    await page.getByRole("combobox", { name: "Forma de cobrança" }).click();
    await page.getByRole("option", { name: "Por tonelada" }).click();
    await expect(page.getByRole("textbox", { name: "Toneladas" })).toHaveValue("18,000");
    await expect(page.getByText("Peso líquido do ticket: 18,000 t. Você pode mudar.")).toBeVisible();
    await page.getByRole("textbox", { name: "Valor por tonelada" }).fill("300,00");
    await page.getByRole("textbox", { name: "Vencimento da conta a pagar" }).fill("20/11/2026");
    await expect(page.getByText("Valor do frete: R$ 5.400,00").first()).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Trocar" }).click();
    await expect(page.getByRole("textbox", { name: "Código do ticket" })).toBeVisible();
    expect(body).toBeNull();
  });

  test("locks the payment of a freight whose conta has a baixa", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await open(
      page,
      `/financeiro/fretes/${settledFreight.id}`,
      operations({
        "GET /freights/*": () => ({ status: 200, body: { data: settledFreight } }),
        "PATCH /freights/*": (request) => {
          body = request.postDataJSON();
          return { status: 200, body: { data: settledFreight } };
        },
      }),
    );

    await expect(page.getByRole("heading", { level: 1, name: "Frete de Transp. Gama" })).toBeVisible();
    await expect(
      page.getByText(
        "A conta a pagar deste frete já tem baixa, então a transportadora, o valor e o vencimento não podem mudar. Para mudá-los, estorne a baixa na conta.",
      ),
    ).toBeVisible();
    await expect(page.getByRole("link", { name: "Ver a conta a pagar" })).toBeVisible();
    await expect(page.getByRole("combobox", { name: "Transportadora" })).toHaveCount(0);
    await expect(page.getByRole("combobox", { name: "Forma de cobrança" })).toHaveCount(0);
    await expect(page.getByText("Para mudar quem paga, remova este frete e registre outro.")).toBeVisible();
    await expectAccessible(page);
    expect(body).toBeNull();
  });

  test("shows the freight read-only to a member who may only read it", { tag: "@visual" }, async ({ page }) => {
    const reader = aCompany({
      id: "c-reader",
      membership: { member_id: "m-reader", role: "restricted", permissions: ["freight:read"], effective_permissions: ["freight:read"] },
    });
    await open(
      page,
      `/financeiro/fretes/${FREIGHT_ID}`,
      { ...operations(), ...signedIn({ companies: [reader] }) },
      reader.id,
    );

    await expect(page.getByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeVisible();
    await expect(page.locator("main").getByRole("textbox")).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Voltar" })).toBeVisible();
    await expectAccessible(page);
  });

  test("asks for what is missing with the spec's words", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/fretes/novo");

    await page.getByRole("button", { name: "Registrar frete" }).click();
    await expect(page.getByText("Escolha a transportadora.")).toBeVisible();
    await expect(page.getByText("Escolha a condição do frete.")).toBeVisible();
    await expect(page.getByText("Escolha quem paga o frete.")).toBeVisible();
    await expectAccessible(page);
    await waitForAnimations(page);
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
  });
});
