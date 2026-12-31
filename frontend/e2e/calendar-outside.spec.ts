import { expect, test, type Locator, type Page } from "@playwright/test";

import { ACCOUNT_ID, TITLE_ID, aTitle, anAccount, anInstallment } from "@/features/finance/test/factories";
import { MONTH, aMonthAccount, aMonthDetail } from "@/features/finance/period-close/test/factories";
import { errorBody, pageOf } from "@/test/factories";

import { SHORT, open as openCommerce } from "./finance-commerce-world";
import { waitForHydration } from "./support/hydration";
import { mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const account = anAccount({ id: ACCOUNT_ID, name: "341 Itaú", opening_on: "2026-01-01" });
const title = aTitle({
  id: TITLE_ID,
  amount: 1_098_000,
  open_amount: 1_098_000,
  installments: [anInstallment({ amount: 1_098_000, open: 1_098_000 })],
});

async function openSettlement(page: Page) {
  const sent: string[] = [];
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf([account]) }),
    "GET /accounts/*": () => ({ status: 200, body: { data: account } }),
    "GET /categories": () => ({ status: 200, body: pageOf([]) }),
    "GET /partners": () => ({ status: 200, body: pageOf([]) }),
    "GET /offered-accounts": () => ({ status: 200, body: pageOf([]) }),
    "GET /cards": () => ({ status: 200, body: pageOf([]) }),
    "GET /documents": () => ({ status: 200, body: pageOf([]) }),
    "GET /titles/*": () => ({ status: 200, body: { data: title } }),
    "POST /settlements": (request) => {
      sent.push((request.postDataJSON() as { settled_on: string }).settled_on);
      return { status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") };
    },
  });
  await page.goto(`/financeiro/contas-a-pagar/${TITLE_ID}`);
  await waitForHydration(page);
  await page.getByRole("button", { name: "Dar baixa", exact: true }).click();
  const dialog = page.locator("[data-slot=dialog-content]");
  const amount = dialog.getByRole("textbox", { name: "Valor pago" });
  await expect(amount).not.toHaveValue("");
  await expect(amount).toBeFocused();
  const opener = dialog.getByRole("button", { name: "Abrir calendário" });
  const date = opener.locator("xpath=ancestor::*[@data-slot='input-group'][1]//input");
  const calendar = page.locator("[data-slot=calendar]");
  await date.fill("01/10/2026");
  await opener.click();
  await calendar.getByRole("button", { name: /, 8 de outubro/ }).click();
  await expect(calendar).toHaveCount(0);
  await expect(date).toHaveValue("08/10/2026");
  await opener.click();
  await expect(calendar).toBeVisible();
  return { sent, dialog, amount, date, opener, calendar, save: dialog.locator("button[type=submit]") };
}

async function openCloseSettings(page: Page) {
  await page.clock.install({ time: new Date("2026-08-15T15:00:00Z") });
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /period-closes/months": () => ({ status: 200, body: { data: [] } }),
    "GET /period-closes/months/*": () => ({ status: 200, body: { data: aMonthDetail({ accounts: [aMonthAccount({ last_closed_month: null })] }) } }),
    "GET /transactions": () => ({ status: 200, body: pageOf([]) }),
  });
  await page.goto(`/financeiro/fechamento/${MONTH}`);
  await waitForHydration(page);
  await page.getByRole("button", { name: "Ações da conta Sicredi Principal" }).click();
  await page.getByRole("menuitem", { name: "Configurar fechamento" }).click();
  const dialog = page.getByRole("dialog", { name: /^Configurar o fechamento/ });
  const month = dialog.getByRole("textbox", { name: "Primeiro mês a fechar" });
  await month.fill("05/2026");
  const months = page.getByRole("button", { name: /^maio de/ });
  await dialog.getByRole("button", { name: "Abrir os meses" }).click();
  await expect(months).toBeVisible();
  return { dialog, month, months };
}

async function openEmployeePayment(page: Page) {
  await openCommerce(page, "/financeiro/pagamentos-a-funcionarios/novo", SHORT, {
    "GET /accounts": () => ({ status: 200, body: pageOf([account]) }),
    "GET /members": () => ({ status: 200, body: pageOf([]) }),
    "GET /documents": () => ({ status: 200, body: pageOf([]) }),
  });
  const opener = page.locator("main").getByRole("button", { name: "Abrir os meses" });
  await opener.scrollIntoViewIfNeeded();
  const month = opener.locator("xpath=ancestor::*[@data-slot='input-group'][1]//input");
  await month.fill("05/2026");
  await opener.click();
  const months = page.getByRole("button", { name: /^maio de/ });
  await expect(months).toBeVisible();
  return { month, months, save: page.locator("main button[type=submit]").last() };
}

async function countPresses(target: Locator) {
  await target.evaluate((element) => element.addEventListener("click", () => {
    element.setAttribute("data-presses", String(Number(element.getAttribute("data-presses") ?? 0) + 1));
  }));
}

type Pointer = "mouse" | "finger";

async function press(page: Page, target: Locator, by: Pointer) {
  const uncovered = await target.evaluate((element) => {
    const { left, top, width, height } = element.getBoundingClientRect();
    for (const across of [0.5, 0.06, 0.94]) {
      for (const down of [0.5, 0.15, 0.85]) {
        const point = { x: left + width * across, y: top + height * down };
        if (element.contains(document.elementFromPoint(point.x, point.y))) return point;
      }
    }
    return null;
  });
  if (!uncovered) throw new Error("the calendar covers the whole target");
  if (by === "mouse") await page.mouse.click(uncovered.x, uncovered.y);
  else await page.touchscreen.tap(uncovered.x, uncovered.y);
}

for (const by of ["mouse", "finger"] as const) {
  test.describe(`an open calendar, with the ${by}`, () => {
    test.use({ viewport: { width: 1024, height: 700 }, hasTouch: by === "finger" });

    test("the first press on the save button only closes it, and the next one saves once", async ({ page }) => {
      const { sent, amount, date, calendar, save } = await openSettlement(page);
      const typed = await amount.inputValue();

      await press(page, save, by);
      await expect(calendar).toHaveCount(0);
      await page.waitForTimeout(300);
      expect(sent).toEqual([]);
      await expect(date).toHaveValue("08/10/2026");
      await expect(amount).toHaveValue(typed);

      await press(page, save, by);
      await expect.poll(() => sent).toEqual(["2026-10-08"]);
    });

    test("the backdrop closes only the calendar, then the dialog", async ({ page }) => {
      const { dialog, amount, date, calendar } = await openSettlement(page);
      const typed = await amount.inputValue();
      const corner = () => (by === "mouse" ? page.mouse.click(12, 12) : page.touchscreen.tap(12, 12));

      await corner();
      await expect(calendar).toHaveCount(0);
      await page.waitForTimeout(400);
      await expect(dialog).toBeVisible();
      await expect(amount).toHaveValue(typed);
      await expect(date).toHaveValue("08/10/2026");

      await corner();
      await expect(dialog).toBeHidden();
    });

    test("the months of a dialog close alone over a button and over the backdrop", async ({ page }) => {
      const { dialog, month, months } = await openCloseSettings(page);
      const opener = dialog.getByRole("button", { name: "Abrir os meses" });

      await press(page, dialog.getByRole("button", { name: "Fechar" }), by);
      await expect(months).toHaveCount(0);
      await page.waitForTimeout(400);
      await expect(dialog).toBeVisible();

      await opener.click();
      await expect(months).toBeVisible();
      await (by === "mouse" ? page.mouse.click(12, 12) : page.touchscreen.tap(12, 12));
      await expect(months).toHaveCount(0);
      await page.waitForTimeout(400);
      await expect(dialog).toBeVisible();
      await expect(month).toHaveValue("05/2026");
    });

    test("the months of a page close alone over the save button", async ({ page }) => {
      const { month, months, save } = await openEmployeePayment(page);
      await countPresses(save);

      await press(page, save, by);
      await expect(months).toHaveCount(0);
      await expect(save).not.toHaveAttribute("data-presses");
      await expect(month).toHaveValue("05/2026");

      await press(page, save, by);
      await expect(save).toHaveAttribute("data-presses", "1");
    });

    test("a press on a field closes it and goes to that field", async ({ page }) => {
      const { amount, date, calendar } = await openSettlement(page);

      await press(page, amount, by);
      await expect(calendar).toHaveCount(0);
      await expect(amount).toBeFocused();
      await page.waitForTimeout(300);
      await page.keyboard.press("ControlOrMeta+a");
      await page.keyboard.type("2375");
      await expect(amount).toHaveValue("23,75");
      await expect(date).toHaveValue("08/10/2026");
    });
  });
}

test.describe("an open calendar in a side panel of a phone", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

  test("the first touch on the backdrop closes only the calendar", async ({ page }) => {
    await openCommerce(page, "/financeiro/fretes", SHORT, { "GET /freights": () => ({ status: 200, body: pageOf([]) }) });
    await page.getByRole("button", { name: /^Filtros/ }).tap();
    const sheet = page.getByRole("dialog", { name: "Filtros" });
    await page.getByRole("button", { name: /Últimos 30 dias/ }).tap();
    await page.getByRole("radio", { name: "Personalizado" }).tap();
    const from = page.getByRole("textbox", { name: "De" });
    await from.fill("01/10/2026");
    await page.getByRole("button", { name: "Abrir calendário" }).first().tap();
    const calendar = page.locator("[data-slot=calendar]");
    await expect(calendar).toBeVisible();

    const top = await page.evaluate(() => document.elementFromPoint(195, 6)?.getAttribute("data-slot"));
    expect(top).toBe("sheet-overlay");
    await page.touchscreen.tap(195, 6);
    await expect(calendar).toHaveCount(0);
    await page.waitForTimeout(400);
    await expect(sheet).toBeVisible();
    await expect(from).toHaveValue("01/10/2026");
  });
});

test.describe("an open calendar, with the keyboard", () => {
  test.use({ viewport: { width: 1024, height: 700 } });

  test("opens on the chosen day in a dialog, walks with the arrows and chooses with Enter", async ({ page }) => {
    const { sent, dialog, date, opener, calendar } = await openSettlement(page);
    await page.keyboard.press("Escape");
    await expect(calendar).toHaveCount(0);
    await expect(opener).toBeFocused();

    await page.keyboard.press("Enter");
    await expect(calendar.getByRole("button", { name: /, 8 de outubro/ })).toBeFocused();
    await page.keyboard.press("ArrowRight");
    await expect(calendar.getByRole("button", { name: /, 9 de outubro/ })).toBeFocused();
    await page.keyboard.press("Enter");

    await expect(calendar).toHaveCount(0);
    await expect(date).toHaveValue("09/10/2026");
    await expect(opener).toBeFocused();
    await expect(dialog).toBeVisible();
    expect(sent).toEqual([]);
  });

  test("the Tab goes round inside the calendar of a dialog, and Esc returns to its button", async ({ page }) => {
    const { dialog, opener, calendar } = await openSettlement(page);
    await page.keyboard.press("Escape");
    await page.keyboard.press("Enter");
    const day = calendar.getByRole("button", { name: /, 8 de outubro/ });
    await expect(day).toBeFocused();

    for (let presses = 0; presses < 3; presses += 1) {
      await page.keyboard.press("Tab");
      await expect(calendar.locator(":focus")).toHaveCount(1);
    }
    await expect(day).toBeFocused();
    await page.keyboard.press("Escape");

    await expect(calendar).toHaveCount(0);
    await expect(dialog).toBeVisible();
    await expect(opener).toBeFocused();
  });

  test("the months of a dialog are reached and chosen", async ({ page }) => {
    const { dialog, month, months } = await openCloseSettings(page);
    await page.keyboard.press("Escape");
    await expect(months).toHaveCount(0);

    await page.keyboard.press("Enter");
    await expect(months).toBeFocused();
    await page.keyboard.press("Tab");
    await page.keyboard.press("Enter");

    await expect(months).toHaveCount(0);
    await expect(month).toHaveValue("06/2026");
    await expect(dialog).toBeVisible();
  });

  test("walks with the arrows in the calendar of a page too, and Esc returns to its button", async ({ page }) => {
    await openCommerce(page, "/comercial/compras/nova", SHORT);
    const opener = page.locator("main").getByRole("button", { name: "Abrir calendário" }).first();
    const date = opener.locator("xpath=ancestor::*[@data-slot='input-group'][1]//input");
    const calendar = page.locator("[data-slot=calendar]");
    await date.fill("08/10/2026");
    await opener.focus();

    await page.keyboard.press("Enter");
    await expect(calendar.getByRole("button", { name: /, 8 de outubro/ })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(calendar.getByRole("button", { name: /, 15 de outubro/ })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(calendar).toHaveCount(0);
    await expect(date).toHaveValue("15/10/2026");

    await opener.focus();
    await page.keyboard.press("Enter");
    await expect(calendar.getByRole("button", { name: /, 15 de outubro/ })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(calendar).toHaveCount(0);
    await expect(opener).toBeFocused();
  });

  test("Esc closes only the calendar and returns to its button", async ({ page }) => {
    const { dialog, opener, calendar } = await openSettlement(page);

    await page.keyboard.press("Escape");

    await expect(calendar).toHaveCount(0);
    await expect(dialog).toBeVisible();
    await expect(opener).toBeFocused();
  });
});
