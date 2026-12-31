import { expect, test, type Locator, type Page } from "@playwright/test";

import { SALE_CONTRACT_ID, SOY_ID } from "@/features/finance/test/factories";

import { SHORT, id, onPhone, open } from "./finance-commerce-world";
import { focusIndicatorProblems, waitForAnimations } from "./support/axe";
import { skipToContent, tabTo } from "./support/keyboard";

// The list is only the server's answer to what was typed once it is not busy, its first option is marked
// and the live region has announced the count. Enter before that is held by the picker, so wait for it.
async function pickWhenSettled(page: Page, option: Locator): Promise<void> {
  await expect(page.locator("[cmdk-list]")).not.toHaveAttribute("aria-busy", "true", { timeout: 15_000 });
  await expect(option).toHaveAttribute("aria-selected", "true");
  await expect(page.locator('[cmdk-root] [aria-live="polite"]')).toHaveText(/\S/);
  await page.keyboard.press("Enter");
}

test.describe("Comercial with the keyboard only", () => {
  test("posts a lousa from the first Tab to the Enter that sends it, and gives the focus back", async ({ page }) => {
    test.slow();
    let body: unknown = null;
    await open(page, "/comercial/lousa", SHORT, {
      "POST /board-prices": (request) => {
        body = request.postDataJSON();
        return { status: 201, body: { data: { id: id(60), product_id: SOY_ID, product_name: "Soja", price_per_sack: 12_300, effective_at: new Date().toISOString(), created_at: new Date().toISOString() } } };
      },
    });
    const trigger = page.getByRole("button", { name: "Lançar lousa" }).first();
    await skipToContent(page);
    await tabTo(page, trigger);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Lançar lousa" });
    await expect(dialog.getByRole("combobox", { name: "Produto" })).toBeFocused();
    await waitForAnimations(page);
    await page.keyboard.press("Enter");
    await expect(page.locator("[cmdk-input]")).toBeFocused();
    await page.keyboard.type("Soj");
    await expect(page.getByRole("option", { name: /^Soja/ })).toBeVisible();
    await page.keyboard.press("Enter");
    await expect(dialog.getByRole("combobox", { name: "Produto" })).toContainText("Soja");
    await expect(dialog.getByRole("combobox", { name: "Produto" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("textbox", { name: "Preço por saca" })).toBeFocused();
    await page.keyboard.type("12300");
    await page.keyboard.press("Enter");
    await expect(page.getByText("Lousa lançada.")).toBeVisible();
    await expect(dialog).toHaveCount(0);
    expect(body).toMatchObject({ product_id: SOY_ID, price_per_sack: 12_300 });
    await expect(trigger).toBeFocused();
  });

  test("keeps the focus inside the lousa dialog and gives it back to the button on Esc", async ({ page }) => {
    test.slow();
    await open(page, "/comercial/lousa", SHORT);
    const trigger = page.getByRole("button", { name: "Lançar lousa" }).first();
    await skipToContent(page);
    await tabTo(page, trigger);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Lançar lousa" });
    await expect(dialog).toBeVisible();
    for (let stop = 0; stop < 12; stop += 1) {
      await page.keyboard.press("Tab");
      const inside = await page.evaluate(() => {
        const active = document.activeElement;
        return active !== null && active.closest("[role='dialog']") !== null;
      });
      expect(inside).toBe(true);
    }
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(trigger).toBeFocused();
  });

  test("moves the focus to the heading of the history after removing a lousa", async ({ page }) => {
    test.slow();
    await open(page, "/comercial/lousa", SHORT);
    const menu = page.getByRole("button", { name: /^Ações da lousa de / }).first();
    await skipToContent(page);
    await tabTo(page, menu);
    await page.keyboard.press("Enter");
    await page.getByRole("menuitem", { name: "Remover" }).focus();
    await page.keyboard.press("Enter");
    const confirm = page.getByRole("alertdialog");
    await expect(confirm).toBeVisible();
    await confirm.getByRole("button", { name: "Remover" }).focus();
    await page.keyboard.press("Enter");
    await expect(page.getByText("Lousa removida.")).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Histórico" })).toBeFocused();
  });

  test("opens the price dialog of a purchase from its row menu and gives the focus back on Esc", async ({ page }) => {
    test.slow();
    test.skip(onPhone(page), "the rows of a phone are cards, covered by the touch layout");
    await open(page, "/comercial/compras", SHORT);
    const row = page.getByRole("row", { name: /Sem preço/ }).first();
    const menu = row.getByRole("button", { name: /^Ações da compra de / });
    await skipToContent(page);
    await tabTo(page, menu);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("menu")).toBeVisible();
    // The menu opens on its first item, "Ver compra"; "Definir preço" is the next one.
    await expect(page.getByRole("menuitem", { name: "Ver compra" })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("menuitem", { name: "Definir preço" })).toBeFocused();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: /^Definir o preço da compra de / });
    await expect(dialog).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(menu).toBeFocused();
  });

  test("cancels a sale from the menu of its page and gives the focus back on Esc", async ({ page }) => {
    test.slow();
    await open(page, `/comercial/vendas/${id(20)}`, SHORT);
    const more = page.getByRole("button", { name: "Mais ações" });
    await skipToContent(page);
    await tabTo(page, more);
    await page.keyboard.press("Enter");
    await page.getByRole("menuitem", { name: "Cancelar venda" }).focus();
    await page.keyboard.press("Enter");
    const confirm = page.getByRole("dialog", { name: "Cancelar esta venda?" });
    await expect(confirm.getByRole("radio", { name: "Uso próprio" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(confirm).toHaveCount(0);
    await expect(more).toBeFocused();
  });

  test("moves the focus to the status block after a sale is canceled", async ({ page }) => {
    let canceled = false;
    await open(page, `/comercial/vendas/${id(20)}`, SHORT, (world) => ({
      "GET /sales/*": () => ({ status: 200, body: { data: canceled ? world.canceledSale : world.noBuyerSale } }),
      "POST /sales/*/cancel": () => {
        canceled = true;
        return { status: 200, body: { data: world.canceledSale } };
      },
    }));
    await page.getByRole("button", { name: "Cancelar venda" }).first().click();
    const confirm = page.getByRole("dialog", { name: "Cancelar esta venda?" });
    await expect(confirm.getByRole("radio", { name: "Uso próprio" })).toBeFocused();
    await page.keyboard.press("Space");
    await confirm.getByRole("textbox", { name: "Motivo" }).fill("Consumo na sede");
    await confirm.getByRole("button", { name: "Cancelar venda" }).focus();
    await page.keyboard.press("Enter");
    await expect(page.getByText("Venda cancelada.")).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Situação: Cancelada" })).toBeFocused();
  });

  test("registers a fixation from the contract with the keyboard and gives the focus back", async ({ page }) => {
    // Long keyboard flow (plus axe scans): needs more than the default 30s when the machine is busy.
    test.slow();
    let body: unknown = null;
    await open(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, SHORT, {
      "POST /fixations": (request) => {
        body = request.postDataJSON();
        return { status: 201, body: { data: { id: id(61), contract_id: SALE_CONTRACT_ID, fixed_on: "2026-03-10", quantity: 60_000_000, price_per_sack: 13_000, used_quantity: 0, free_quantity: 60_000_000, receivable_id: null, receivable_amount: null, receivable_status: null, created_at: "2026-03-10T12:00:00Z" } } };
      },
    });
    const trigger = page.getByRole("button", { name: "Registrar fixação" }).first();
    await skipToContent(page);
    await tabTo(page, trigger);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Registrar fixação" });
    const quantity = dialog.getByRole("textbox", { name: "Quantidade fixada" });
    await expect(quantity).toBeFocused();
    await page.keyboard.press("ControlOrMeta+A");
    await page.keyboard.type("1000");
    await dialog.getByRole("textbox", { name: "Preço por saca (do comprador)" }).focus();
    await page.keyboard.type("13000");
    await page.keyboard.press("Enter");
    await expect(page.getByText("Fixação registrada.")).toBeVisible();
    await expect(dialog).toHaveCount(0);
    expect(body).toMatchObject({ contract_id: SALE_CONTRACT_ID, price_per_sack: 13_000 });
    await expect(trigger).toBeFocused();
  });

  test("registers a purchase by the lousa with the keyboard, sending it with Enter from the quantity", async ({ page }) => {
    // Long keyboard flow (three comboboxes and typing): needs more than the default 30s when the machine is busy.
    test.slow();
    let body: unknown = null;
    await open(page, "/comercial/compras/nova", SHORT, (world) => ({
      "POST /purchases": (request) => {
        body = request.postDataJSON();
        return { status: 201, body: { data: world.pendingPurchase } };
      },
    }));
    await expect(page.getByRole("combobox", { name: "Produtor" })).toBeFocused();
    await waitForAnimations(page);
    await page.keyboard.press("Enter");
    await expect(page.locator("[cmdk-input]")).toBeFocused();
    await page.keyboard.type("Ana");
    // Each lookup below waits on a query (partners, harvests, lousa price): slow when the machine is busy.
    await pickWhenSettled(page, page.getByRole("option", { name: /^Ana/ }).first());
    await expect(page.getByRole("combobox", { name: "Produtor" })).toContainText("Ana", { timeout: 15_000 });
    await expect(page.getByRole("combobox", { name: "Produtor" })).toBeFocused();
    await tabTo(page, page.getByRole("combobox", { name: "Produto", exact: true }));
    await page.keyboard.press("Enter");
    await expect(page.locator("[cmdk-input]")).toBeFocused();
    await page.keyboard.type("Soj");
    await pickWhenSettled(page, page.getByRole("option", { name: /^Soja/ }));
    await expect(page.getByRole("combobox", { name: "Produto", exact: true })).toContainText("Soja", { timeout: 15_000 });
    await expect(page.getByRole("combobox", { name: "Safra" })).toContainText("Soja 2025/26", { timeout: 15_000 });
    await tabTo(page, page.getByRole("textbox", { name: "Quantidade" }));
    await page.keyboard.type("200");
    await expect(page.getByText(/^Lousa usada: R\$/)).toBeVisible({ timeout: 15_000 });
    await tabTo(page, page.getByRole("radio", { name: "Sim, a nota já está aqui" }));
    await page.keyboard.press("Space");
    await expect(page.getByRole("radio", { name: "Sim, a nota já está aqui" })).toBeChecked();
    await page.getByRole("textbox", { name: "Quantidade" }).focus();
    await page.keyboard.press("Enter");
    await expect.poll(() => body).not.toBeNull();
    expect(body).toMatchObject({ quantity: 12_000_000, producer_note: "with_note", spot_price: { premium: 0 } });
  });

  test("moves the focus to the heading of the fixations after one is removed", async ({ page }) => {
    await open(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, SHORT);
    await page.getByRole("button", { name: /^Remover a fixação de / }).last().click();
    const confirm = page.getByRole("alertdialog");
    await confirm.getByRole("textbox", { name: /Motivo da remoção/ }).fill("Preço digitado errado.");
    await confirm.getByRole("button", { name: "Remover" }).focus();
    await page.keyboard.press("Enter");
    await expect(page.getByText("Fixação removida.")).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Fixações" })).toBeFocused();
  });

  test("moves the focus to the heading of the links after one is removed", async ({ page }) => {
    await open(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, SHORT);
    await page.getByRole("button", { name: /^Ações da ligação com / }).click();
    await page.getByRole("menuitem", { name: "Remover a ligação" }).click();
    const confirm = page.getByRole("alertdialog");
    await confirm.getByRole("button", { name: "Remover" }).focus();
    await page.keyboard.press("Enter");
    await expect(page.getByText("Ligação removida.")).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Ligações" })).toBeFocused();
  });

  test("moves the focus to the title of the page after a contract is closed", async ({ page }) => {
    await open(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, SHORT);
    await page.getByRole("button", { name: "Mais ações" }).click();
    await page.getByRole("menuitem", { name: "Encerrar contrato" }).click();
    const confirm = page.getByRole("alertdialog");
    await confirm.getByRole("button", { name: "Encerrar contrato" }).focus();
    await page.keyboard.press("Enter");
    await expect(page.getByText("Contrato encerrado.")).toBeVisible();
    await expect(page.getByRole("heading", { level: 1 })).toBeFocused();
  });

  test("shows a visible focus on every control of the lists and pages", { tag: "@visual" }, async ({ page }) => {
    test.slow(); // walks five pages and measures every control: ~25 s alone, over the 30 s default under load
    for (const path of ["/comercial/lousa", "/comercial/contratos", "/comercial/compras", "/comercial/vendas", "/comercial/retiradas"]) {
      await open(page, path, SHORT);
      await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
      await page.locator("body").click({ position: { x: 1, y: 1 } });
      expect(await focusIndicatorProblems(page, 22), path).toEqual([]);
    }
    for (const path of [`/comercial/contratos/${SALE_CONTRACT_ID}`, `/comercial/compras/${id(11)}`, `/comercial/vendas/${id(22)}`, `/comercial/retiradas/${id(30)}`]) {
      await open(page, path, SHORT);
      await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
      await page.locator("body").click({ position: { x: 1, y: 1 } });
      expect(await focusIndicatorProblems(page, 22), path).toEqual([]);
    }
  });
});
