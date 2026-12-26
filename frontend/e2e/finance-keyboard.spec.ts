import { expect, test, type Page } from "@playwright/test";

import {
  accountPageOf,
  ACCOUNT_ID,
  EXPENSE_ID,
  PARTNER_ID,
  TITLE_ID,
  aCashBox,
  aCategory,
  aFreight,
  aSettlement,
  aTitle,
  aTransaction,
  anAccount,
  anInputPurchase,
  anInstallment,
} from "@/features/finance/test/factories";
import { aPartner, aProduct, pageOf } from "@/test/factories";

import { focusIndicatorProblems, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { skipToContent, startInForm, tabTo } from "./support/keyboard";
import { waitForContent } from "./support/loading";
import { mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const energy = aTitle({
  overdue: true,
  next_due_on: "2026-10-02",
  installments: [anInstallment({ due_on: "2026-10-02", overdue: true })],
});

function handlers(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: accountPageOf([anAccount(), aCashBox()]) }),
    "GET /accounts/*": () => ({ status: 200, body: { data: anAccount() } }),
    "GET /categories": (request) => {
      const kind = new URL(request.url()).searchParams.get("kind");
      const rows = [aCategory(), aCategory({ id: "income", name: "Outras receitas", kind: "income" })];
      return { status: 200, body: pageOf(kind ? rows.filter((row) => row.kind === kind) : rows) };
    },
    "GET /categories/*": () => ({ status: 200, body: { data: aCategory() } }),
    "GET /partners": () => ({ status: 200, body: pageOf([aPartner({ id: PARTNER_ID, name: "CPFL" })]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: aPartner({ id: PARTNER_ID, name: "CPFL" }) } }),
    "GET /products": () => ({ status: 200, body: pageOf([aProduct({ name: "Diesel S10", category: "fuel", unit: "liter" })]) }),
    "GET /transactions": () => ({ status: 200, body: pageOf([aTransaction()], 20) }),
    "GET /titles": (request) => {
      const query = new URL(request.url()).searchParams;
      const totals = { open_amount: 184_000, overdue_amount: 184_000 };
      if (query.get("status") === "overdue" && query.get("per_page") === "1") {
        return { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 1, totals } } };
      }
      return { status: 200, body: { data: [energy], meta: { page: 1, per_page: 20, total: 1, totals } } };
    },
    "GET /titles/*": () => ({ status: 200, body: { data: energy } }),
    "GET /freights": () => ({ status: 200, body: pageOf([aFreight()], 20) }),
    "GET /freights/*": () => ({ status: 200, body: { data: aFreight() } }),
    "GET /input-purchases": () => ({ status: 200, body: pageOf([anInputPurchase()], 20) }),
    "GET /movements": () => ({ status: 200, body: pageOf([]) }),
    "GET /tickets": () => ({ status: 200, body: pageOf([], 20) }),
    "GET /invoices": () => ({ status: 200, body: pageOf([]) }),
    "GET /finance/settings": () => ({
      status: 200,
      body: { data: { drying_cleaning_fee_per_sack: 300, withdrawal_markup_per_sack: 1_000 } },
    }),
    "GET /withdrawals": () => ({ status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 0 } } }),
    ...extra,
  };
}

async function open(page: Page, path: string, extra: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, handlers(extra));
  await page.goto(path);
  await waitForHydration(page);
}

test.describe("Financeiro with the keyboard only", () => {
  test("gives a baixa from the conta's page, from the first Tab to the Enter that sends it", async ({ page }) => {
    test.slow();
    let body: unknown = null;
    await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, {
      "GET /accounts": () => ({ status: 200, body: accountPageOf([anAccount()]) }),
      "POST /settlements": (request) => {
        body = request.postDataJSON();
        return { status: 201, body: { data: aSettlement() } };
      },
    });

    await skipToContent(page);
    await tabTo(page, page.getByRole("button", { name: "Dar baixa", exact: true }));
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Dar baixa em Energia de setembro" });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("textbox", { name: "Valor pago" })).toBeFocused();
    await page.keyboard.press("ControlOrMeta+A");
    await page.keyboard.type("1000");
    await expect(dialog.getByRole("textbox", { name: "Valor pago" })).toHaveValue("10,00");
    await page.keyboard.press("Enter");

    await expect(page.getByText("Baixa registrada.")).toBeVisible();
    await expect(dialog).toHaveCount(0);
    await expect(page.getByRole("heading", { level: 2, name: "Parcelas" })).toBeFocused();
    expect(body).toMatchObject({ amount: 1_000, installment_number: 1, account_id: ACCOUNT_ID });
  });

  test("keeps the focus inside the dialog of a baixa and gives it back to the button on Esc", async ({ page }) => {
    test.slow();
    await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`);

    const trigger = page.getByRole("button", { name: "Dar baixa", exact: true });
    await skipToContent(page);
    await tabTo(page, trigger);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Dar baixa em Energia de setembro" });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("combobox", { name: "Pagar com" })).toBeFocused();
    for (let stop = 0; stop < 14; stop += 1) {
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

  test("opens a row menu, reaches Dar baixa with the arrows and returns to the menu button on Esc", async ({ page }) => {
    test.slow();
    await open(page, "/financeiro/contas-a-pagar");

    const menuButton = page.getByRole("button", { name: "Ações da conta Energia de setembro" });
    await skipToContent(page);
    await tabTo(page, menuButton);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("menuitem", { name: "Ver conta" })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("menuitem", { name: "Dar baixa em Energia de setembro" })).toBeFocused();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Dar baixa em Energia de setembro" });
    await expect(dialog).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(menuButton).toBeFocused();
  });

  test("registers a saída from the first Tab to the Enter that sends it", async ({ page }) => {
    // Long keyboard flow (plus axe scans): needs more than the default 30s when the machine is busy.
    test.slow();
    let body: unknown = null;
    await open(page, "/financeiro/lancamentos/novo", {
      "GET /accounts": () => ({ status: 200, body: accountPageOf([anAccount()]) }),
      "POST /transactions": (request) => {
        body = request.postDataJSON();
        return { status: 201, body: { data: aTransaction() } };
      },
    });

    await skipToContent(page);
    await tabTo(page, page.getByRole("radio", { name: "Entrada" }));
    await page.keyboard.press("ArrowDown", { delay: 60 });
    await expect(page.getByRole("radio", { name: "Saída" })).toBeChecked();
    await expect(page.getByRole("radio", { name: "Saída" })).toBeFocused();
    await expect(page.getByText("Campos de saída mostrados")).toBeAttached();

    await tabTo(page, page.getByRole("textbox", { name: "Valor" }));
    await page.keyboard.type("3800");
    await tabTo(page, page.getByRole("textbox", { name: "Descrição" }));
    await page.keyboard.type("Tarifa bancária");
    await tabTo(page, page.getByRole("combobox", { name: "Categoria" }));
    await page.keyboard.press("Enter");
    await expect(page.getByRole("option", { name: "Energia" })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("combobox", { name: "Categoria" })).toContainText("Energia");
    // The focus comes back to the trigger after the list closes; Shift+Tab before that starts from the wrong place.
    await expect(page.getByRole("combobox", { name: "Categoria" })).toBeFocused();
    await page.keyboard.press("Shift+Tab");
    await expect(page.getByRole("textbox", { name: "Descrição" })).toBeFocused();
    await page.keyboard.press("Enter");

    await expect(page.getByText("Saída registrada.")).toBeVisible();
    expect(body).toMatchObject({
      account_id: ACCOUNT_ID,
      direction: "out",
      amount: 3_800,
      description: "Tarifa bancária",
      category_id: EXPENSE_ID,
    });
  });

  test("sends the cursor to the first field in error and reads its message", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    await open(page, "/financeiro/lancamentos/novo?tipo=saida");

    await startInForm(page);
    await tabTo(page, page.getByRole("textbox", { name: "Valor" }));
    await page.keyboard.press("Enter");

    const account = page.getByRole("combobox", { name: "Conta" });
    await expect(account).toBeFocused();
    await expect(account).toHaveAccessibleDescription("Escolha a conta.");
    await expect(page.getByRole("textbox", { name: "Valor" })).toHaveAccessibleDescription("Informe o valor.");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("splits a conta into parcelas and fixes the sum without the mouse", async ({ page }) => {
    test.slow();
    await open(page, `/financeiro/contas-a-pagar/nova?parceiro=${PARTNER_ID}`);

    await startInForm(page);
    await tabTo(page, page.getByRole("textbox", { name: "Valor total" }));
    await page.keyboard.type("100000");
    await tabTo(page, page.getByRole("textbox", { name: "Dividir em" }));
    await page.keyboard.press("ControlOrMeta+A");
    await page.keyboard.type("2");
    await tabTo(page, page.getByRole("button", { name: "Dividir" }));
    await page.keyboard.press("Enter");

    await expect(page.getByRole("textbox", { name: "Vencimento da parcela 1", exact: true })).toBeFocused();
    await expect(page.getByRole("textbox", { name: "Valor da parcela 1", exact: true })).toHaveValue("500,00");
    await tabTo(page, page.getByRole("textbox", { name: "Valor da parcela 2", exact: true }));
    await page.keyboard.press("ControlOrMeta+A");
    await page.keyboard.type("40000");
    await expect(page.getByText("Faltam R$ 100,00 para fechar o valor.").first()).toBeVisible();
    await tabTo(page, page.getByRole("button", { name: "Remover a parcela 2" }));
    await page.keyboard.press("Enter");
    await expect(page.getByRole("textbox", { name: "Valor da parcela 2", exact: true })).toHaveCount(0);
    await expect(page.getByRole("textbox", { name: "Vencimento da parcela 1", exact: true })).toBeFocused();
  });
});

const FOCUS_PATHS = [
  "/financeiro/contas",
  "/financeiro/lancamentos",
  "/financeiro/lancamentos/novo?tipo=transferencia",
  "/financeiro/categorias",
  "/financeiro/contas-a-pagar",
  `/financeiro/contas-a-pagar/${TITLE_ID}`,
  "/financeiro/fretes",
  "/financeiro/compras-de-insumos/nova",
];

test.describe("Financeiro: the focus indicator", () => {
  for (const path of FOCUS_PATHS) {
    test(`shows a visible focus indicator on every stop of ${path}`, { tag: "@visual" }, async ({ page }) => {
      await open(page, path);
      await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
      await waitForContent(page);
      const phone = (page.viewportSize()?.width ?? 1280) < 768;
      expect(await focusIndicatorProblems(page, phone ? 30 : 45)).toEqual([]);
    });
  }
});
