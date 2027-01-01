import { expect, test, type Page } from "@playwright/test";

import { aMovement, aProduct, aStockBalance, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { skipToContent, startInForm, tabTo } from "./support/keyboard";
import { mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const diesel = aProduct({ id: "d1", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
const dieselBalance = aStockBalance({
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
const purchase = aMovement({ id: "m1", company_id: owner.id });

function handlers(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /products": () => ({ status: 200, body: pageOf([diesel], 20) }),
    "GET /products/*": () => ({ status: 200, body: { data: diesel } }),
    "GET /stock-balances": () => ({ status: 200, body: pageOf([dieselBalance], 100) }),
    "GET /harvests": () => ({ status: 200, body: pageOf([]) }),
    "GET /partners": () => ({ status: 200, body: pageOf([]) }),
    "GET /movements": () => ({ status: 200, body: pageOf([]) }),
    "GET /movements/*": () => ({ status: 200, body: { data: purchase } }),
    ...extra,
  };
}

async function open(page: Page, path: string, extra: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, handlers(extra));
  await page.goto(path);
  await waitForHydration(page);
}

test.describe("Registrar movimento with the keyboard only", () => {
  test("registers an exit from the first Tab to the Enter that sends it", async ({ page }) => {
    test.slow();
    let body: unknown = null;
    await open(page, "/estoque/movimentos/novo", {
      "POST /movements": (request) => {
        body = request.postDataJSON();
        return { status: 201, body: { negative_balances: [], data: aMovement() } };
      },
    });

    await startInForm(page);
    await tabTo(page, page.getByRole("radio", { name: "Entrada" }));
    await page.keyboard.press("ArrowDown", { delay: 60 });
    await expect(page.getByRole("radio", { name: "Saída" })).toBeChecked();
    await expect(page.getByRole("radio", { name: "Saída" })).toBeFocused();
    await expect(page.getByText("Campos de saída mostrados")).toBeAttached();

    await tabTo(page, page.getByRole("button", { name: "Continuar" }));
    await page.keyboard.press("Enter");
    await expect(page.getByRole("heading", { level: 2, name: "Produto e quantidade" })).toBeVisible();
    await expect(
      page.getByRole("status").filter({ hasText: "Etapa 2 de 2: Produto e quantidade" }),
    ).toBeAttached();
    await expect(page.getByRole("combobox", { name: "Produto", exact: true })).toBeFocused();
    await page.keyboard.press("Enter");
    const search = page.getByRole("combobox", { name: "Buscar produto" });
    await expect(search).toBeFocused();
    await page.keyboard.type("Diesel");
    await expect(page.getByRole("option", { name: /^Diesel S10/ })).toBeVisible();
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Enter");
    await expect(page.getByRole("combobox", { name: "Produto", exact: true })).toHaveText(/Diesel S10/);
    await expect(page.getByRole("combobox", { name: "Produto", exact: true })).toBeFocused();

    await tabTo(page, page.getByRole("textbox", { name: "Quantidade" }));
    await page.keyboard.type("1200");
    await expect(page.getByText("Custo estimado: R$ 7.320,00 (custo médio de R$ 6,10 por L)")).toBeVisible();
    await page.keyboard.press("Enter");

    await expect(page.getByText("Saída registrada.")).toBeVisible();
    await expect(page).toHaveURL(/\/estoque\/movimentos$/);
    expect(body).toEqual({
      kind: "exit",
      lines: [{ product_id: "d1", owner_id: null, harvest_id: null, quantity: 1_200_000 }],
    });
  });

  test("sends the cursor to the first field in error and reads its message", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    await open(page, "/estoque/movimentos/novo?tipo=exit");

    await startInForm(page);
    await tabTo(page, page.getByRole("textbox", { name: "Quantidade" }));
    await page.keyboard.press("Enter");

    const product = page.getByRole("combobox", { name: "Produto", exact: true });
    await expect(product).toBeFocused();
    await expect(product).toHaveAccessibleDescription("Escolha o produto.");
    await expect(page.getByRole("textbox", { name: "Quantidade" })).toHaveAccessibleDescription(
      "Informe a quantidade.",
    );
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("reaches Usar tudo and Mais detalhes by keyboard and fills the whole balance", async ({ page }) => {
    test.slow();
    await open(page, "/estoque/movimentos/novo?tipo=exit&produto=d1");

    await expect(page.getByText("Disponível: 3.000 L")).toBeVisible({ timeout: 15_000 });
    await startInForm(page);
    await tabTo(page, page.getByRole("button", { name: "Usar tudo" }));
    await page.keyboard.press("Enter");
    await expect(page.getByRole("textbox", { name: "Quantidade" })).toHaveValue("3000");

    await tabTo(page, page.getByRole("button", { name: /Mais detalhes/ }));
    await page.keyboard.press("Enter");
    await expect(page.getByRole("textbox", { name: "Data" })).toBeVisible();
    await expect(page.getByRole("button", { name: /Mais detalhes/ })).toHaveAttribute("aria-expanded", "true");
  });

  test("announces the cleared form and puts the focus on Produto after Registrar e adicionar outro", async ({
    page,
  }) => {
    await open(page, "/estoque/movimentos/novo?tipo=exit&produto=d1", {
      "POST /movements": () => ({ status: 201, body: { negative_balances: [], data: aMovement() } }),
    });

    await page.getByRole("textbox", { name: "Quantidade" }).fill("1");
    await page.getByRole("button", { name: "Registrar e adicionar outro" }).click();

    await expect(
      page.getByRole("status").filter({ hasText: "Saída registrada. Formulário limpo. Etapa 2 de 2." }),
    ).toBeAttached();
    await expect(page.getByRole("combobox", { name: "Produto", exact: true })).toBeFocused();
    await expect(page.getByRole("button", { name: "Registrar saída" })).toBeVisible();
  });

  test("walks a transfer with Enter and Voltar, ending on the button that registers it", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    await open(page, "/estoque/movimentos/novo?tipo=transfer&produto=d1");

    await startInForm(page);
    await tabTo(page, page.getByRole("radio", { name: "Correção de dono ou safra" }));
    await page.keyboard.press("Space");
    await expect(page.getByRole("radio", { name: "Correção de dono ou safra" })).toBeChecked();
    await tabTo(page, page.getByRole("button", { name: "Continuar" }));
    await page.keyboard.press("Enter");
    await expect(page.getByRole("heading", { level: 2, name: "Produto e quantidade" })).toBeVisible();

    await tabTo(page, page.getByRole("textbox", { name: "Quantidade" }));
    await page.keyboard.type("10");
    await page.keyboard.press("Enter");
    await expect(page.getByRole("heading", { level: 2, name: "Para onde" })).toBeVisible();
    await expect(page.getByRole("combobox", { name: "Dono" })).toBeFocused();

    await tabTo(page, page.getByRole("button", { name: "Voltar" }));
    await page.keyboard.press("Enter");
    await expect(page.getByRole("heading", { level: 2, name: "Produto e quantidade" })).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Quantidade" })).toHaveValue("10");
    expect(await wcagViolations(page)).toEqual([]);
  });
});

test.describe("The estorno dialog with the keyboard only", () => {
  test("opens on Cancelar, closes with Escape back on Estornar, asks for the reason, and confirms with Enter", { tag: "@visual" }, async ({ page }) => {
    // Long keyboard flow (plus axe scans): needs more than the default 30s when the machine is busy.
    test.slow();
    let reversed = false;
    await open(page, "/estoque/movimentos/m1", {
      "GET /movements/*": () => ({
        status: 200,
        body: { data: reversed ? { ...purchase, reversed_by_id: "m9" } : purchase },
      }),
      "POST /movements/*/reverse": () => {
        reversed = true;
        return { status: 200, body: { data: { ...purchase, reversed_by_id: "m9" } } };
      },
    });

    const trigger = page.getByRole("button", { name: "Estornar" });
    await skipToContent(page);
    await tabTo(page, trigger);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("alertdialog", { name: "Estornar a compra de Soja?" });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);

    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(trigger).toBeFocused();

    await page.keyboard.press("Enter");
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Estornar" })).toBeFocused();
    await page.keyboard.press("Enter");
    const reason = dialog.getByRole("textbox", { name: "Motivo do estorno" });
    await expect(reason).toBeFocused();
    await expect(reason).toHaveAccessibleDescription("Informe o motivo do estorno.");
    expect(await wcagViolations(page)).toEqual([]);
    await page.keyboard.type("Lançada por engano");
    await page.keyboard.press("Tab");
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Estornar" })).toBeFocused();
    await page.keyboard.press("Enter");

    await expect(page.getByText("Compra estornada.")).toBeVisible();
    await expect(dialog).toBeHidden();
    await expect(page.getByRole("heading", { level: 1, name: "Transferência de Soja" })).toBeFocused();
    await expect(page.getByRole("link", { name: "Ver o estorno" })).toBeVisible();
  });

  test("keeps the focus inside the dialog when the API refuses and reads the refusal", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/estoque/movimentos/m1", {
      "POST /movements/*/reverse": () => ({
        status: 422,
        body: { error: { code: "insufficient_stock", message: "Saldo insuficiente.", field: null } },
      }),
    });

    await page.getByRole("button", { name: "Estornar" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Estornar a compra de Soja?" });
    await dialog.getByRole("textbox", { name: "Motivo do estorno" }).fill("Lançada por engano");
    await dialog.getByRole("button", { name: "Estornar" }).click();

    await expect(dialog.getByText("Saldo insuficiente.")).toBeVisible();
    await expect(dialog.getByText("O estoque já não tem a quantidade.")).toBeVisible();
    await expect(dialog.getByRole("alert")).toContainText("Saldo insuficiente.");
    const inside = await dialog.evaluate((element) => element.contains(document.activeElement));
    expect(inside).toBe(true);
    expect(await wcagViolations(page)).toEqual([]);
  });
});

test.describe("Lists with the keyboard only", () => {
  test("opens the actions of a balance with the keyboard and reaches Registrar movimento", async ({ page }) => {
    test.slow();
    await open(page, "/estoque/saldos");

    const actions = page.getByRole("button", { name: /^Ações de Diesel S10/ }).first();
    await skipToContent(page);
    await tabTo(page, actions);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("menuitem", { name: "Ver movimentos" })).toBeVisible();
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("menuitem", { name: "Registrar movimento" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(actions).toBeFocused();
  });
});
