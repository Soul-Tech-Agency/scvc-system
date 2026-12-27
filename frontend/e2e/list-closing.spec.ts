import { expect, test, type Locator, type Page } from "@playwright/test";

import { ACCOUNT_ID, CASH_ID, TITLE_ID, aCashBox, aTitle, anAccount, anInstallment } from "@/features/finance/test/factories";
import { aTicket, aTicketDiscount } from "@/features/weighing/test/factories";
import { errorBody, pageOf } from "@/test/factories";

import { waitForHydration } from "./support/hydration";
import { mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";
import { openAs, weighing } from "./weighing-mock";

const accounts = [
  anAccount({ id: ACCOUNT_ID, name: "341 Itaú", opening_on: "2026-01-01" }),
  aCashBox({ id: CASH_ID, name: "237 Bradesco", opening_on: "2026-01-01" }),
];
const title = aTitle({
  id: TITLE_ID,
  amount: 1_098_000,
  open_amount: 1_098_000,
  installments: [
    anInstallment({ number: 1, amount: 549_000, open: 549_000 }),
    anInstallment({ number: 2, due_on: "2026-12-30", amount: 549_000, open: 549_000 }),
  ],
});
const ticket = aTicket({
  id: "f4",
  scale_code: "247",
  stock_status: "reverted",
  stock_movement_id: null,
  discounts: [aTicketDiscount({ measured_value: "14", discount_percentage: "3" })],
});

type Lists = { list: Locator; next: Locator; save: Locator };

const listBefore = (field: Locator) => field.locator('xpath=preceding::button[@role="combobox"][1]');

async function openTitle(page: Page) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf(accounts) }),
    "GET /accounts/*": (_request, [id]) => ({ status: 200, body: { data: accounts.find((account) => account.id === id) } }),
    "GET /categories": () => ({ status: 200, body: pageOf([]) }),
    "GET /partners": () => ({ status: 200, body: pageOf([]) }),
    "GET /offered-accounts": () => ({ status: 200, body: pageOf([]) }),
    "GET /cards": () => ({ status: 200, body: pageOf([]) }),
    "GET /documents": () => ({ status: 200, body: pageOf([]) }),
    "GET /titles/*": () => ({ status: 200, body: { data: title } }),
    "POST /settlements": () => ({ status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") }),
  });
  await page.goto(`/financeiro/contas-a-pagar/${TITLE_ID}`);
  await waitForHydration(page);
}

async function openSettlement(page: Page): Promise<Lists> {
  await openTitle(page);
  await page.getByRole("button", { name: "Dar baixa", exact: true }).click();
  const dialog = page.locator("[data-slot=dialog-content]");
  const next = dialog.getByRole("textbox", { name: "Valor pago" });
  await expect(next).not.toHaveValue("");
  return { list: listBefore(next), next, save: dialog.locator("button[type=submit]") };
}

async function openTicketCorrection(page: Page): Promise<Lists> {
  await openAs(page, "/balanca/tickets/f4/corrigir", weighing({ "GET /tickets/*": () => ({ status: 200, body: { data: ticket } }) }));
  const next = page.getByRole("textbox", { name: "Medido" });
  await expect(next).toHaveValue("14");
  return { list: listBefore(next), next, save: page.locator("main button[type=submit]").last() };
}

const center = async (locator: Locator) => {
  const box = (await locator.boundingBox())!;
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
};

test.describe("a list on a phone", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

  test("never takes the focus back from the field the person touched while it was still closing", async ({ page }) => {
    const { list, next } = await openTicketCorrection(page);
    await next.scrollIntoViewIfNeeded();
    const field = await center(next);
    await page.addStyleTag({
      content:
        "@keyframes slow-close { to { opacity: 0.5 } } [data-slot=sheet-content][data-state=closed] { animation: slow-close 1s !important; pointer-events: none !important }",
    });
    await list.tap();
    const option = page.getByRole("option").first();
    await expect(option).toBeVisible();
    await option.tap();
    await expect(page.locator("[data-slot=sheet-overlay]")).toHaveCount(0);
    await expect(page.locator("[data-slot=sheet-content][data-state=closed]")).toBeVisible();
    await page.touchscreen.tap(field.x, field.y);
    await expect(next).toBeFocused();
    await expect(page.locator("[data-slot=sheet-content]")).toHaveCount(0);

    await expect(next).toBeFocused();
    await next.press("ControlOrMeta+a");
    await page.keyboard.type("18", { delay: 60 });
    await expect(next).toHaveValue("18");
  });

  for (const [name, open] of [["the settlement's account", openSettlement], ["the ticket's discount", openTicketCorrection]] as const) {
    test(`closes at once after a touch, and the next touch and numbers reach the next field (${name})`, async ({ page }) => {
      const { list, next } = await open(page);
      await next.scrollIntoViewIfNeeded();
      const field = await center(next);
      await list.tap();
      const option = page.getByRole("option").first();
      await expect(option).toBeVisible();
      const choice = await center(option);
      await page.touchscreen.tap(choice.x, choice.y);
      expect(await page.getByRole("option").count()).toBe(0);
      await page.touchscreen.tap(field.x, field.y);
      await expect(next).toBeFocused();
      await next.press("ControlOrMeta+a");
      await page.keyboard.type("18", { delay: 60 });
      await expect(next).toHaveValue(/18/);
    });

    test(`does not pass the touch that chooses to the button behind the option (${name})`, async ({ page }) => {
      const { list, save } = await open(page);
      const sent: string[] = [];
      page.on("request", (request) => {
        if (request.method() !== "GET") sent.push(`${request.method()} ${request.url()}`);
      });
      await save.evaluate((button) => button.addEventListener("click", () => button.setAttribute("data-touched", "")));
      await list.tap();
      const option = page.getByRole("option").first();
      await expect(option).toBeVisible();
      await page.waitForTimeout(400);
      const choice = await center(option);
      await save.evaluate((button, { x, y }) => {
        let left = 0;
        let top = 0;
        button.style.transition = "none";
        button.style.zIndex = "1";
        const stayBehindTheFinger = () => {
          const box = button.getBoundingClientRect();
          left += x - box.x - box.width / 2;
          top += y - box.y - box.height / 2;
          button.style.transform = `translate(${left}px, ${top}px)`;
          requestAnimationFrame(stayBehindTheFinger);
        };
        stayBehindTheFinger();
      }, choice);
      await page.touchscreen.tap(choice.x, choice.y);
      await expect(page.getByRole("option")).toHaveCount(0);
      await expect
        .poll(() => save.evaluate((button, { x, y }) => button.contains(document.elementFromPoint(x, y)), choice))
        .toBe(true);
      await page.waitForTimeout(400);

      await expect(save).not.toHaveAttribute("data-touched");
      expect(sent).toEqual([]);
      await page.touchscreen.tap(choice.x, choice.y);
      await expect(save).toHaveAttribute("data-touched");
    });
  }
});

test.describe("a touch outside an open list on a phone", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

  const dialogOf = (page: Page) => page.locator("[data-slot=dialog-content]");

  async function openAccounts(page: Page) {
    const { list, next, save } = await openSettlement(page);
    const sent: string[] = [];
    page.on("request", (request) => {
      if (request.method() === "POST") sent.push(new URL(request.url()).pathname);
    });
    await list.tap();
    await page.getByRole("option").first().tap();
    await expect(list).toBeFocused();
    await next.fill("2375");
    const reopen = async () => {
      await list.tap();
      await expect(page.getByRole("option").first()).toBeVisible();
      await page.waitForTimeout(300);
    };
    return { list, next, save, sent, reopen };
  }

  async function expectOnlyTheListClosed(page: Page, { list, next, sent }: { list: Locator; next: Locator; sent: string[] }) {
    await page.waitForTimeout(500);
    expect(sent).toEqual([]);
    await expect(page.getByRole("option")).toHaveCount(0);
    await expect(dialogOf(page)).toBeVisible();
    await expect(list).toBeFocused();
    await expect(next).toHaveValue("23,75");
  }

  test("on the button that pays only closes the list, and the next touch pays once", async ({ page }) => {
    const form = await openAccounts(page);
    await form.reopen();
    const pay = await center(form.save);
    await page.touchscreen.tap(pay.x, pay.y);
    await expectOnlyTheListClosed(page, form);

    await page.touchscreen.tap(pay.x, pay.y);
    await expect.poll(() => form.sent.length).toBeGreaterThan(0);
    await page.waitForTimeout(500);
    expect(form.sent).toHaveLength(1);
  });

  test("right after the one that closes it still works", async ({ page }) => {
    const form = await openAccounts(page);
    await form.reopen();
    const pay = await center(form.save);
    await page.touchscreen.tap(pay.x, pay.y);
    await page.touchscreen.tap(pay.x, pay.y);
    await expect.poll(() => form.sent.length).toBe(1);
  });

  test("on the list's own field leaves it closed", async ({ page }) => {
    const form = await openAccounts(page);
    const field = await center(form.list);
    await form.reopen();
    await page.touchscreen.tap(field.x, field.y);
    await expectOnlyTheListClosed(page, form);
    await page.touchscreen.tap(field.x, field.y);
    await expect(page.getByRole("option").first()).toBeVisible();
  });

  for (const target of ["the X", "Cancelar", "another list", "a link", "a checkbox", "the dark backdrop"] as const) {
    test(`on ${target} only closes the list`, async ({ page }) => {
      const form = await openAccounts(page);
      const dialog = dialogOf(page);
      await dialog.evaluate((element) => {
        const extra = document.createElement("div");
        extra.innerHTML = '<a href="#touched" data-testid="link">link</a> <input type="checkbox" data-testid="checkbox" />';
        element.prepend(extra);
      });
      const targets = {
        "the X": dialog.locator("[data-slot=dialog-close]").last(),
        Cancelar: dialog.getByRole("button", { name: "Cancelar" }),
        "another list": dialog.getByRole("combobox").filter({ hasText: "vence" }),
        "a link": page.getByTestId("link"),
        "a checkbox": page.getByTestId("checkbox"),
      };
      const spot = target === "the dark backdrop" ? { x: 195, y: 20 } : await center(targets[target]);
      await form.reopen();
      await page.touchscreen.tap(spot.x, spot.y);
      await expectOnlyTheListClosed(page, form);
      expect(new URL(page.url()).hash).toBe("");
      await expect(page.getByTestId("checkbox")).not.toBeChecked();
    });
  }

  test("then a key press on a button of the dialog still only presses that button", async ({ page }) => {
    const form = await openAccounts(page);
    await form.reopen();
    await page.touchscreen.tap(195, 20);
    await expectOnlyTheListClosed(page, form);
    await form.save.focus();
    await page.keyboard.press("Enter");
    await expect.poll(() => form.sent.length).toBe(1);
  });

  type Point = { x: number; y: number };

  // Only Chromium lets a test hold a finger down. In WebKit the page gets the same events in the same order, and the
  // click follows the browser's own rule: it is made at the end of the touch, unless the page canceled it.
  async function holdFinger(page: Page, chromium: boolean, from: Point, ms: number, to = from) {
    if (chromium) {
      const fingers = await page.context().newCDPSession(page);
      const send = (type: "touchStart" | "touchMove" | "touchEnd", points: Point[]) =>
        fingers.send("Input.dispatchTouchEvent", { type, touchPoints: points });
      await send("touchStart", [from]);
      await page.waitForTimeout(ms);
      if (to !== from) await send("touchMove", [to]);
      await send("touchEnd", []);
      return;
    }
    await page.evaluate(
      async ({ x, y, wait }) => {
        const pointer = { bubbles: true, cancelable: true, composed: true, pointerType: "touch", isPrimary: true, clientX: x, clientY: y };
        const at = () => document.elementFromPoint(x, y) ?? document.documentElement;
        const touched = at();
        touched.dispatchEvent(new PointerEvent("pointerdown", pointer));
        const touchEvent = (type: string) =>
          Object.defineProperty(new Event(type, { bubbles: true, cancelable: true, composed: true }), "touches", { value: [] });
        touched.dispatchEvent(touchEvent("touchstart"));
        await new Promise((resolve) => setTimeout(resolve, wait));
        touched.dispatchEvent(new PointerEvent("pointerup", pointer));
        if (!touched.dispatchEvent(touchEvent("touchend"))) return;
        const target = at();
        for (const type of ["mousedown", "mouseup"]) target.dispatchEvent(new MouseEvent(type, { ...pointer, detail: 1 }));
        if (target instanceof HTMLElement) target.click();
      },
      { ...from, wait: ms },
    );
  }

  for (const ms of [30, 100, 200, 350, 500, 900, 2000]) {
    test(`that lasts ${ms} ms on the button that pays only closes the list`, async ({ page, browserName }) => {
      const form = await openAccounts(page);
      await form.reopen();
      const pay = await center(form.save);
      await holdFinger(page, browserName === "chromium", pay, ms);
      await expectOnlyTheListClosed(page, form);

      await page.touchscreen.tap(pay.x, pay.y);
      await expect.poll(() => form.sent.length).toBe(1);
    });
  }

  for (const ms of [30, 300, 900]) {
    test(`that lasts ${ms} ms on a button of the page only closes an open menu`, async ({ page, browserName }) => {
      await openTitle(page);
      const settle = await center(page.getByRole("button", { name: "Dar baixa", exact: true }));
      const menu = page.getByRole("button", { name: /^Safra padrão/ });
      await menu.tap();
      await expect(page.getByRole("menu")).toBeVisible();
      await page.waitForTimeout(300);
      await holdFinger(page, browserName === "chromium", settle, ms);
      await page.waitForTimeout(500);
      await expect(page.getByRole("menu")).toHaveCount(0);
      await expect(dialogOf(page)).toHaveCount(0);

      await page.touchscreen.tap(settle.x, settle.y);
      await expect(dialogOf(page)).toBeVisible();
    });
  }

  for (const [name, startsOnTheList] of [["starts on the list and ends outside", true], ["starts outside and ends on the list", false]] as const) {
    test(`that ${name} never pays nor changes the choice`, async ({ page, browserName }) => {
      test.skip(browserName !== "chromium", "only Chromium lets a test move a finger");
      const form = await openAccounts(page);
      const choice = await form.list.textContent();
      await form.reopen();
      const pay = await center(form.save);
      const option = await center(page.getByRole("option").last());
      await holdFinger(page, true, startsOnTheList ? option : pay, 300, startsOnTheList ? pay : option);
      await page.waitForTimeout(500);
      expect(form.sent).toEqual([]);
      if ((await page.getByRole("option").count()) > 0) await page.keyboard.press("Escape");
      await expect(form.list).toHaveText(choice ?? "");
      await expect(dialogOf(page)).toBeVisible();

      await page.touchscreen.tap(pay.x, pay.y);
      await expect.poll(() => form.sent.length).toBe(1);
    });
  }
});

test.describe("a list with the keyboard", () => {
  for (const [name, open, typed] of [
    ["the settlement's account", openSettlement, "23,75"],
    ["the ticket's discount", openTicketCorrection, "2375"],
  ] as const) {
    test(`Enter chooses and the next Tab and numbers reach the next field (${name})`, async ({ page }) => {
      const { list, next } = await open(page);
      await list.focus();
      await page.keyboard.press("Enter");
      await expect(page.getByRole("option").first()).toBeVisible();
      await page.waitForTimeout(400);
      await page.keyboard.press("Enter");
      expect(await page.getByRole("option").count()).toBe(0);
      await expect(list).toBeFocused();
      await page.keyboard.press("Tab");
      await expect(next).toBeFocused();
      await next.press("ControlOrMeta+a");
      await page.keyboard.type("2375", { delay: 60 });
      await expect(next).toHaveValue(typed);
    });

    test(`Esc returns the focus to the list (${name})`, async ({ page }) => {
      const { list } = await open(page);
      await list.focus();
      await page.keyboard.press("Enter");
      await expect(page.getByRole("option").first()).toBeVisible();
      await page.keyboard.press("Escape");
      await expect(page.getByRole("option")).toHaveCount(0);
      await expect(list).toBeFocused();
    });
  }

  for (const [name, choice] of [["account", "341 Itaú"], ["installment", "1 · vence"]] as const) {
    test(`digits typed before leaving the closed list never change the ${name}`, async ({ page }) => {
      const { list: account, next } = await openSettlement(page);
      const installment = page.locator("[data-slot=dialog-content]").getByRole("combobox").filter({ hasText: "vence" });
      const list = name === "account" ? account : installment;
      const amount = await next.inputValue();
      await list.focus();
      await page.keyboard.press("Enter");
      await expect(page.getByRole("option").first()).toBeVisible();
      await page.keyboard.press("Home");
      await page.keyboard.press("Enter");
      await expect(list).toBeFocused();
      for (const key of ["2", "3", "7", "5"]) await page.keyboard.press(key, { delay: 60 });
      await expect(list).toContainText(choice);
      await expect(next).toHaveValue(amount);
    });
  }
});
