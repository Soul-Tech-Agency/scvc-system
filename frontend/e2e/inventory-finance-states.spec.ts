import { expect, test, type Locator, type Page } from "@playwright/test";

import {
  TITLE_ID,
  aPurchase,
  aSale,
  aSaleItem,
  aTitleSummary,
} from "@/features/inventory/test/finance-factories";
import { aCompany, aMovement, aProduct, aStockBalance, errorBody, pageOf } from "@/test/factories";

import {
  expectAccessible,
  joao,
  openFinance,
  purchaseMovement,
  reply,
} from "./inventory-finance-mock";
import { chooseSaleAndReachTheBuyer } from "./inventory-steps";
import { focusIndicatorProblems, waitForAnimations, wcagViolations } from "./support/axe";
import { skipToContent, tabTo } from "./support/keyboard";
import { API_URL, owner, type Handlers } from "./support/mock-api";
import { sessionEndsOnUnauthorized } from "./support/session-ends";

const isPhone = (page: Page) => (page.viewportSize()?.width ?? 1280) < 768;

const reversedPurchase = aMovement({ ...purchaseMovement, reversed_by_id: "m9" });

const byFixations = (status: string) =>
  aSale({
    ...aTitleSummary({ title_id: null, title_has_settlements: null, title_amount: null }),
    items: [aSaleItem({ fixation_id: "f1", fixation_receivable_id: "r1", fixation_receivable_status: status })],
  });

const memberWithoutTitles = aCompany({
  id: owner.id,
  membership: {
    member_id: "m9",
    role: "restricted",
    permissions: ["movement:read", "movement:create", "purchase:read", "sale:read", "input_purchase:read"], effective_permissions: ["movement:read", "movement:create", "purchase:read", "sale:read", "input_purchase:read"],
  },
});

async function openDialog(page: Page, name: string) {
  await page.getByRole("button", { name: "Estornar" }).click();
  const dialog = page.getByRole("alertdialog", { name });
  await expect(dialog).toBeVisible();
  return dialog;
}

test.describe("Estorno com conta baixada, por operação", () => {
  test("warns about the conta a pagar of a purchase of supplies, accessible at every width", { tag: "@visual" }, async ({ page }) => {
    const calls = await openFinance(page, "/estoque/movimentos/m5");

    const dialog = await openDialog(page, "Estornar a compra de insumos?");

    const warning = dialog.getByRole("note");
    await expect(warning).toContainText(
      "A conta a pagar desta compra tem baixa de R$ 109.800,00. Estorne a baixa antes, para a conta sair junto.",
    );
    await expect(warning.getByRole("link", { name: "Ver a conta a pagar" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
    expect(calls).toContain("GET /input-purchases/ip1");
    await expectAccessible(page);
  });

  test("warns without an amount and without a link about a sale priced by fixations", { tag: "@visual" }, async ({ page }) => {
    const calls = await openFinance(page, "/estoque/movimentos/m4", {
      "GET /sales": () => reply(pageOf([byFixations("partial")], 1)),
    });

    const dialog = await openDialog(page, "Estornar a venda de Soja?");

    const warning = dialog.getByRole("note");
    await expect(warning).toContainText("A conta a receber desta venda tem baixa. Estorne a baixa antes");
    await expect(warning).not.toContainText("R$");
    await expect(warning.getByRole("link")).toHaveCount(0);
    expect(calls.filter((call) => call.startsWith("GET /titles"))).toEqual([]);
    await expectAccessible(page);
  });

  test("shows no warning for a sale priced by fixations that has no baixa", { tag: "@visual" }, async ({ page }) => {
    const calls = await openFinance(page, "/estoque/movimentos/m4", {
      "GET /sales": () => reply(pageOf([byFixations("open")], 1)),
    });

    const dialog = await openDialog(page, "Estornar a venda de Soja?");

    await expect.poll(() => calls.includes("GET /sales")).toBe(true);
    await expect(dialog.getByRole("note")).toHaveCount(0);
    await expectAccessible(page);
  });

  test("says there is a baixa, with no amount and no link, to a member without title:read", { tag: "@visual" }, async ({ page }) => {
    const calls = await openFinance(page, "/estoque/movimentos/m1", {}, { company: memberWithoutTitles });

    const dialog = await openDialog(page, "Estornar a compra de Soja?");

    const warning = dialog.getByRole("note");
    await expect(warning).toContainText(
      "A conta a pagar desta compra tem baixa. Estorne a baixa antes, para a conta sair junto.",
    );
    await expect(warning).not.toContainText("R$");
    await expect(warning.getByRole("link")).toHaveCount(0);
    expect(calls.filter((call) => call.startsWith("GET /titles"))).toEqual([]);
    await expectAccessible(page);
  });

  test("makes no finance call and draws no warning without the operation's read permission", async ({ page }) => {
    const titlesOnly = aCompany({
      id: owner.id,
      membership: {
        member_id: "m9",
        role: "restricted",
        permissions: ["movement:read", "movement:create", "title:read"], effective_permissions: ["movement:read", "movement:create", "title:read"],
      },
    });
    const calls = await openFinance(page, "/estoque/movimentos/m1", {}, { company: titlesOnly });

    const dialog = await openDialog(page, "Estornar a compra de Soja?");

    await expect(dialog.getByRole("button", { name: "Estornar" })).toBeEnabled();
    await expect(dialog.getByRole("note")).toHaveCount(0);
    expect(calls.filter((call) => /\/(purchases|sales|titles|input-purchases)/.test(call))).toEqual([]);
  });

  test("makes no finance call before the dialog opens", async ({ page }) => {
    const calls = await openFinance(page, "/estoque/movimentos/m1");

    await expect(page.getByRole("button", { name: "Estornar" })).toBeVisible();
    await page.waitForLoadState("networkidle");

    expect(calls.filter((call) => /\/(purchases|sales|titles|input-purchases)(\/|$)/.test(call))).toEqual([]);
  });
});

test.describe("Estorno com conta baixada, quando uma leitura falha", () => {
  test("keeps the link and drops the amount when the title read is refused", { tag: "@visual" }, async ({ page }) => {
    await openFinance(page, "/estoque/movimentos/m1", {
      "GET /titles/*": () => reply(errorBody("forbidden", "Você não tem permissão."), 403),
    });

    const dialog = await openDialog(page, "Estornar a compra de Soja?");

    const warning = dialog.getByRole("note");
    await expect(warning).toContainText("A conta a pagar desta compra tem baixa. Estorne a baixa antes");
    await expect(warning).not.toContainText("R$");
    await expect(warning.getByRole("link", { name: "Ver a conta a pagar" })).toBeVisible();
    await expectAccessible(page);
  });

  test("leaves the warning out and still estorna when the purchase read keeps failing", { tag: "@visual" }, async ({ page }) => {
    let reversed = false;
    const calls = await openFinance(page, "/estoque/movimentos/m1", {
      "GET /purchases/*": () => reply(errorBody("internal", "Erro inesperado."), 500),
      "GET /movements/*": () => reply({ data: reversed ? reversedPurchase : purchaseMovement }),
      "POST /movements/*/reverse": () => {
        reversed = true;
        return reply({ data: reversedPurchase });
      },
    });

    const dialog = await openDialog(page, "Estornar a compra de Soja?");

    await expect
      .poll(() => calls.filter((call) => call === "GET /purchases/pu1").length, { timeout: 15_000 })
      .toBe(3);
    await expect(dialog.getByRole("note")).toHaveCount(0);
    await expect(page.getByText("Erro inesperado.")).toHaveCount(0);
    await expectAccessible(page);

    await dialog.getByRole("textbox", { name: "Motivo do estorno" }).fill("Lançada por engano");
    await dialog.getByRole("button", { name: "Estornar" }).click();
    await expect(page.getByText("Compra estornada.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Ver o estorno" })).toBeVisible();
  });

  test("leaves the warning out and still estorna when the connection to the purchase drops", async ({ page }) => {
    let reversed = false;
    await openFinance(page, "/estoque/movimentos/m1", {
      "GET /movements/*": () => reply({ data: reversed ? reversedPurchase : purchaseMovement }),
      "POST /movements/*/reverse": () => {
        reversed = true;
        return reply({ data: reversedPurchase });
      },
    });
    await page.route(`${API_URL}/purchases/*`, (route) => route.abort("failed"));
    let failures = 0;
    page.on("requestfailed", (request) => {
      if (request.url().includes("/purchases/")) failures += 1;
    });

    const dialog = await openDialog(page, "Estornar a compra de Soja?");

    await expect.poll(() => failures, { timeout: 15_000 }).toBeGreaterThanOrEqual(3);
    await expect(dialog.getByRole("button", { name: "Estornar" })).toBeEnabled();
    await expect(dialog.getByRole("note")).toHaveCount(0);

    await dialog.getByRole("textbox", { name: "Motivo do estorno" }).fill("Lançada por engano");
    await dialog.getByRole("button", { name: "Estornar" }).click();
    await expect(page.getByText("Compra estornada.")).toBeVisible();
  });

  test("sends a 401 on the warning's read to /entrar and keeps the path to come back", async ({ page }) => {
    await openFinance(
      page,
      "/estoque/movimentos/m1",
      {
        "GET /purchases/*": () =>
          reply(errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar."), 401),
      },
      { wrap: sessionEndsOnUnauthorized },
    );

    await page.getByRole("button", { name: "Estornar" }).click();

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Festoque%2Fmovimentos%2Fm1&motivo=sessao$/);
  });
});

test.describe("Estorno com conta baixada, a baixa que mudou", () => {
  test("reads the conta again when the person comes back after reversing its baixa", async ({ page }) => {
    let withSettlements = true;
    const calls = await openFinance(page, "/estoque/movimentos/m1", {
      "GET /purchases/*": () => reply({ data: aPurchase(aTitleSummary({ title_has_settlements: withSettlements })) }),
    });

    let dialog = await openDialog(page, "Estornar a compra de Soja?");
    await dialog.getByRole("link", { name: "Ver a conta a pagar" }).click();
    await expect(page).toHaveURL(new RegExp(`/financeiro/contas-a-pagar/${TITLE_ID}$`));
    withSettlements = false;
    await page.goBack();
    await expect(page).toHaveURL(/\/estoque\/movimentos\/m1$/);

    dialog = await openDialog(page, "Estornar a compra de Soja?");

    await expect.poll(() => calls.filter((call) => call === "GET /purchases/pu1").length).toBe(2);
    await expect(dialog.getByRole("note")).toHaveCount(0);
  });
});

test.describe("Estorno com conta baixada, o estorno segue", () => {
  test("estorna with the warning on screen and shows the new state of the page", { tag: "@visual" }, async ({ page }) => {
    let reversed = false;
    await openFinance(page, "/estoque/movimentos/m1", {
      "GET /movements/*": () => reply({ data: reversed ? reversedPurchase : purchaseMovement }),
      "POST /movements/*/reverse": () => {
        reversed = true;
        return reply({ data: reversedPurchase });
      },
    });

    const dialog = await openDialog(page, "Estornar a compra de Soja?");
    await expect(dialog.getByRole("note")).toContainText("tem baixa de R$ 109.800,00");
    await dialog.getByRole("textbox", { name: "Motivo do estorno" }).fill("Lançada por engano");
    await dialog.getByRole("button", { name: "Estornar" }).click();

    await expect(page.getByText("Compra estornada.")).toBeVisible();
    await expect(dialog).toBeHidden();
    await expect(page.getByRole("link", { name: "Ver o estorno" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Estornar" })).toHaveCount(0);
    await expectAccessible(page);
  });
});

test.describe("Estorno com conta baixada, só com o teclado", () => {
  test("opens on Cancelar, cycles through the link and the reason, and gives the focus back on Escape", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    await openFinance(page, "/estoque/movimentos/m1");

    const trigger = page.getByRole("button", { name: "Estornar" });
    await skipToContent(page);
    await tabTo(page, trigger);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("alertdialog", { name: "Estornar a compra de Soja?" });
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    const link = dialog.getByRole("link", { name: "Ver a conta a pagar" });
    await expect(link).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);

    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Estornar" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(link).toBeFocused();
    const reason = dialog.getByRole("textbox", { name: "Motivo do estorno" });
    await page.keyboard.press("Tab");
    await expect(reason).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    await page.keyboard.press("Shift+Tab");
    await expect(reason).toBeFocused();
    const inside = await dialog.evaluate((element) => element.contains(document.activeElement));
    expect(inside).toBe(true);

    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(trigger).toBeFocused();
  });

  test("shows a focus indicator on every stop of the dialog", { tag: "@visual" }, async ({ page }) => {
    await openFinance(page, "/estoque/movimentos/m1");

    await page.getByRole("button", { name: "Estornar" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Estornar a compra de Soja?" });
    await expect(dialog.getByRole("link", { name: "Ver a conta a pagar" })).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();

    expect(await focusIndicatorProblems(page, 4)).toEqual([]);
  });
});

async function dialogReach(page: Page, dialog: Locator) {
  await waitForAnimations(page);
  return dialog.evaluate((element) => {
    const rect = element.getBoundingClientRect();
    const style = getComputedStyle(element);
    const height = window.innerHeight;
    return {
      top: rect.top,
      bottom: rect.bottom,
      height,
      fits: rect.top >= 0 && rect.bottom <= height,
      scrolls: /auto|scroll/.test(style.overflowY) && rect.height <= height,
    };
  });
}

test.describe("Estorno com conta baixada, em uma tela de celular baixa", () => {
  for (const [id, name] of [
    ["m1", "Estornar a compra de Soja?"],
    ["m4", "Estornar a venda de Soja?"],
    ["m5", "Estornar a compra de insumos?"],
  ] as const) {
    for (const height of [640, 568]) {
      test(`keeps the dialog of ${name} reachable on a 360 x ${height} screen`, async ({ page }) => {
        test.skip(!isPhone(page), "phone only");
        await page.setViewportSize({ width: 360, height });
        await openFinance(page, `/estoque/movimentos/${id}`);

        const dialog = await openDialog(page, name);
        await expect(dialog.getByRole("note")).toBeVisible();

        const reach = await dialogReach(page, dialog);
        expect(reach.fits || reach.scrolls, JSON.stringify(reach)).toBe(true);
        const box = await dialog.boundingBox();
        expect(box?.x ?? -1).toBeGreaterThanOrEqual(0);
        expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(360);
      });
    }
  }

  test("keeps the dialog stacked with the confirm button first, wide enough to tap, with the warning", async ({
    page,
  }) => {
    test.skip(!isPhone(page), "phone only");
    await openFinance(page, "/estoque/movimentos/m1");

    const dialog = await openDialog(page, "Estornar a compra de Soja?");
    await expect(dialog.getByRole("note")).toBeVisible();
    await waitForAnimations(page);

    const confirm = await dialog.getByRole("button", { name: "Estornar" }).boundingBox();
    const cancel = await dialog.getByRole("button", { name: "Cancelar" }).boundingBox();
    const warning = await dialog.getByRole("note").boundingBox();
    expect(confirm && cancel && confirm.y < cancel.y).toBe(true);
    expect(confirm?.height ?? 0).toBeGreaterThanOrEqual(43.5);
    expect(cancel?.height ?? 0).toBeGreaterThanOrEqual(43.5);
    expect(warning && confirm && warning.y + warning.height <= confirm.y).toBe(true);
  });
});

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

const dieselForm = {
  "GET /products": () => reply(pageOf([diesel], 20)),
  "GET /products/*": () => reply({ data: diesel }),
  "GET /stock-balances": () => reply(pageOf([dieselBalance], 100)),
};

const SALE_ROUTE = "/estoque/movimentos/novo?tipo=transfer";
const PRICE = "O financeiro cobra a última lousa lançada mais R$ 15,00 por saca.";

test.describe("Venda no registro de movimento, estados", () => {
  test("shows a skeleton while the settings load and the line after, accessible at every width", { tag: "@visual" }, async ({
    page,
  }) => {
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    await openFinance(page, SALE_ROUTE, {
      ...dieselForm,
      "GET /finance/settings": async () => {
        await gate;
        return reply({ data: { drying_cleaning_fee_per_sack: null, withdrawal_markup_per_sack: 1_500 } });
      },
    });

    await chooseSaleAndReachTheBuyer(page);
    const para = page.getByRole("group", { name: "Para" });
    await expect(para.locator('[data-slot="skeleton"]')).toBeVisible();
    await expect(para.getByText(/O financeiro cobra/)).toHaveCount(0);
    await expectAccessible(page);

    release();
    await expect(para.getByText(/O financeiro cobra/)).toContainText(PRICE);
    await expect(para.locator('[data-slot="skeleton"]')).toHaveCount(0);
    await expectAccessible(page);
  });

  test("drops the skeleton and draws no line when the settings keep failing", { tag: "@visual" }, async ({ page }) => {
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    let reads = 0;
    const calls = await openFinance(page, SALE_ROUTE, {
      ...dieselForm,
      "GET /finance/settings": async () => {
        reads += 1;
        if (reads === 1) await gate;
        return reply(errorBody("internal", "Erro inesperado."), 500);
      },
    });

    await chooseSaleAndReachTheBuyer(page);
    const para = page.getByRole("group", { name: "Para" });
    await expect(para.locator('[data-slot="skeleton"]')).toBeVisible();
    release();
    await expect(para.locator('[data-slot="skeleton"]')).toHaveCount(0, { timeout: 15_000 });

    expect(calls.filter((call) => call === "GET /finance/settings")).toHaveLength(3);
    await expect(para.getByText(/O financeiro cobra/)).toHaveCount(0);
    await expect(para.getByRole("combobox", { name: "Dono" })).toBeVisible();
    await expect(page.getByText("Erro inesperado.")).toHaveCount(0);
    await expectAccessible(page);
  });

  test("draws no line when the connection to the settings drops", { tag: "@visual" }, async ({ page }) => {
    await openFinance(page, SALE_ROUTE, dieselForm);
    await page.route(`${API_URL}/finance/settings`, (route) => route.abort("failed"));

    await chooseSaleAndReachTheBuyer(page);
    const para = page.getByRole("group", { name: "Para" });
    await expect(para.locator('[data-slot="skeleton"]')).toHaveCount(0, { timeout: 15_000 });

    await expect(para.getByText(/O financeiro cobra/)).toHaveCount(0);
    await expect(para.getByRole("combobox", { name: "Dono" })).toBeVisible();
    await expectAccessible(page);
  });

  test("registers the sale with the price line on screen", async ({ page }) => {
    let body: unknown = null;
    await openFinance(page, SALE_ROUTE, {
      ...dieselForm,
      "GET /movements": () => reply(pageOf([])),
      "POST /movements": (request) => {
        body = request.postDataJSON();
        return reply({ negative_balances: [], data: aMovement() }, 201);
      },
    });

    await chooseSaleAndReachTheBuyer(page);
    const para = page.getByRole("group", { name: "Para" });
    await expect(para.getByText(/O financeiro cobra/)).toContainText(PRICE);
    await para.getByRole("combobox", { name: "Dono" }).click();
    await page.getByRole("option", { name: new RegExp(joao.name) }).click();
    await page.getByRole("button", { name: "Registrar transferência" }).click();

    await expect(page.getByText("Transferência registrada.")).toBeVisible();
    await expect(page).toHaveURL(/\/estoque\/movimentos$/);
    expect(body).toEqual({
      kind: "transfer",
      transfer_purpose: "sale",
      lines: [
        { product_id: "d1", owner_id: null, harvest_id: null, quantity: 50_000 },
        { product_id: "d1", owner_id: "pj", harvest_id: null, quantity: 50_000 },
      ],
    });
  });
});

test.describe("Venda no registro de movimento, o acréscimo que mudou", () => {
  test("shows the new acréscimo when the person comes back from the finance settings", async ({ page }) => {
    let markup = 1_000;
    const settings = () => ({
      drying_cleaning_fee_per_sack: 350,
      withdrawal_markup_per_sack: markup,
      shareholders: [],
      buyer_payment_business_days: null,
      producer_payment_business_days: null,
    });
    const handlers: Handlers = {
      ...dieselForm,
      "GET /finance/settings": () => reply({ data: settings() }),
      "PATCH /finance/settings": (request) => {
        markup = request.postDataJSON().withdrawal_markup_per_sack;
        return reply({ data: settings() });
      },
    };
    await openFinance(page, SALE_ROUTE, handlers);

    await chooseSaleAndReachTheBuyer(page);
    await expect(page.getByText(/O financeiro cobra/)).toContainText("mais R$ 10,00 por saca");
    const link = page.getByRole("link", { name: "Ver as configurações (abre em outra aba)" });
    await expect(link).toHaveAttribute("target", "_blank");
    const opened = page.context().waitForEvent("page");
    await link.click();
    const settingsTab = await opened;
    await settingsTab.waitForURL(/\/financeiro\/configuracoes$/);
    await openFinance(settingsTab, "/financeiro/configuracoes", handlers);
    await settingsTab.getByRole("textbox", { name: /^Acréscimo na compra para retirada por saca/ }).fill("15,00");
    await settingsTab
      .locator("form")
      .filter({ has: settingsTab.getByRole("textbox", { name: /^Acréscimo na compra para retirada por saca/ }) })
      .getByRole("button", { name: "Salvar" })
      .click();
    await expect(settingsTab.getByText("Alterações salvas.")).toBeVisible();
    await settingsTab.close();

    await page.bringToFront();
    await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));

    await expect(page).toHaveURL(/\/estoque\/movimentos\/novo\?tipo=transfer&etapa=3$/);
    await expect(page.getByText(/O financeiro cobra/)).toContainText("mais R$ 15,00 por saca");
    await page.getByRole("button", { name: "Voltar" }).click();
    await expect(page.getByRole("heading", { level: 2, name: "Produto e quantidade" })).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Quantidade" })).toHaveValue("50");
    await page.getByRole("button", { name: "Voltar" }).click();
    await expect(page.getByRole("radio", { name: "Venda" })).toBeChecked();
  });
});

test.describe("Venda no registro de movimento, só com o teclado", () => {
  test("chooses Venda, reaches the buyer and then the link to the settings, and follows it", async ({ page }) => {
    await openFinance(page, SALE_ROUTE, dieselForm);

    await tabTo(page, page.getByRole("radio", { name: "Correção de dono ou safra" }));
    await page.keyboard.press("ArrowRight", { delay: 60 });
    await expect(page.getByRole("radio", { name: "Transferência sem cobrança" })).toBeChecked();
    await page.keyboard.press("ArrowRight", { delay: 60 });
    await expect(page.getByRole("radio", { name: "Venda" })).toBeChecked();
    await tabTo(page, page.getByRole("button", { name: "Continuar" }));
    await page.keyboard.press("Enter");
    await expect(page.getByRole("heading", { level: 2, name: "Produto e quantidade" })).toBeVisible();

    await expect(page.getByRole("combobox", { name: "Produto", exact: true })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("combobox", { name: "Buscar produto" })).toBeFocused();
    await page.keyboard.type("Diesel");
    await expect(page.getByRole("option", { name: /Diesel/ }).first()).toBeVisible();
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Enter");
    await expect(page.getByRole("combobox", { name: "Produto", exact: true })).toHaveText(/Diesel S10/);
    await expect(page.getByRole("combobox", { name: "Produto", exact: true })).toBeFocused();
    await tabTo(page, page.getByRole("textbox", { name: "Quantidade" }));
    await page.keyboard.type("50");
    await page.keyboard.press("Enter");
    await expect(page.getByRole("heading", { level: 2, name: "Para onde" })).toBeVisible();

    const para = page.getByRole("group", { name: "Para" });
    const buyer = para.getByRole("combobox", { name: "Dono" });
    const link = para.getByRole("link", { name: "Ver as configurações (abre em outra aba)" });
    await expect(link).toBeVisible();
    await tabTo(page, buyer);
    await expect(buyer).toHaveAccessibleDescription(
      /^O financeiro cobra a última lousa lançada mais R\$\s15,00 por saca\. .* Ver as configurações \(abre em outra aba\)$/,
    );
    await page.keyboard.press("Tab");
    await expect(link).toBeFocused();
    const ring = await link.evaluate((element) => {
      const style = getComputedStyle(element);
      return style.boxShadow !== "none" || style.outlineStyle !== "none";
    });
    expect(ring).toBe(true);

    const opened = page.context().waitForEvent("page");
    await page.keyboard.press("Enter");
    const settingsTab = await opened;
    await settingsTab.waitForURL(/\/financeiro\/configuracoes$/);
    await settingsTab.close();
    await expect(page).toHaveURL(/\/estoque\/movimentos\/novo\?tipo=transfer&etapa=3$/);
    await expect(page.getByRole("heading", { level: 2, name: "Para onde" })).toBeVisible();
  });
});
