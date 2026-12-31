import { expect, test, type Locator, type Page } from "@playwright/test";

import { CONTRACT_ID, SALE_CONTRACT_ID, aContract, aSaleContract } from "@/features/finance/test/factories";
import { aTicket, aTicketDiscount } from "@/features/weighing/test/factories";
import { errorBody, pageOf } from "@/test/factories";

import { farming, farmOwner, HARVEST_ID } from "./farming-mock";
import { waitForHydration } from "./support/hydration";
import { mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";
import { openAs, weighing } from "./weighing-mock";

const sales = [
  aSaleContract({ id: SALE_CONTRACT_ID, partner_name: "Empresa Alfa" }),
  aSaleContract({ id: "c-dois", partner_name: "Empresa Beta" }),
];

async function openLink(page: Page) {
  const sent: string[] = [];
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /contracts/*": (_request, [id]) => ({ status: 200, body: { data: sales.find((sale) => sale.id === id) ?? aContract() } }),
    "GET /contracts": (request) => ({ status: 200, body: pageOf(new URL(request.url()).searchParams.get("kind") === "sale" ? sales : [], 20) }),
    "GET /contract-links": () => ({ status: 200, body: pageOf([]) }),
    "GET /documents": () => ({ status: 200, body: pageOf([]) }),
    "POST /contract-links": () => {
      sent.push("link");
      return { status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") };
    },
  });
  await page.goto(`/comercial/contratos/${CONTRACT_ID}`);
  await waitForHydration(page);
  await page.getByRole("button", { name: "Ligar a contrato de venda" }).first().click();
  const dialog = page.getByRole("dialog", { name: "Ligar a contrato de venda" });
  const list = dialog.getByRole("combobox", { name: "Contrato de venda" });
  await list.click();
  await page.getByRole("option", { name: /Alfa/ }).click();
  const quantity = dialog.getByRole("textbox", { name: "Quantidade ligada" });
  await expect(quantity).toHaveValue("500,00");
  await list.click();
  await expect(page.getByRole("option", { name: /Beta/ })).toBeVisible();
  return { sent, dialog, list, quantity, save: dialog.locator("button[type=submit]") };
}

async function openDiscount(page: Page) {
  const ticket = aTicket({
    id: "f4",
    scale_code: "247",
    stock_status: "reverted",
    stock_movement_id: null,
    discounts: [aTicketDiscount({ measured_value: "14", discount_percentage: "3" })],
  });
  await openAs(page, "/balanca/tickets/f4/corrigir", weighing({ "GET /tickets/*": () => ({ status: 200, body: { data: ticket } }) }));
  const measured = page.getByRole("textbox", { name: "Medido" });
  await expect(measured).toHaveValue("14");
  const list = measured.locator('xpath=preceding::button[@role="combobox"][1]');
  const chosen = await list.innerText();
  await list.click();
  await expect(page.getByRole("option").first()).toBeVisible();
  return { list, chosen, measured };
}

type Press = (page: Page, target: Locator) => Promise<void>;

async function pointOf(target: Locator) {
  const box = (await target.boundingBox())!;
  return { x: box.x + box.width - 6, y: box.y + box.height - 6 };
}

const mouse: Press = async (page, target) => {
  const { x, y } = await pointOf(target);
  await page.mouse.click(x, y);
};
const touch: Press = async (page, target) => {
  const { x, y } = await pointOf(target);
  await page.touchscreen.tap(x, y);
};

async function hold(page: Page, target: Locator, by: "mouse" | "finger", ms: number) {
  const point = await pointOf(target);
  if (by === "mouse") {
    await page.mouse.move(point.x, point.y);
    await page.mouse.down();
    await page.waitForTimeout(ms);
    await page.mouse.up();
    return;
  }
  const client = await page.context().newCDPSession(page);
  await client.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [point] });
  await page.waitForTimeout(ms);
  await client.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
}

for (const [name, press] of [["mouse", mouse], ["finger", touch]] as const) {
  test.describe(`an open search list, with the ${name}`, () => {
    test.use({ viewport: { width: 1024, height: 900 }, hasTouch: name === "finger" });

    test("the first press on the save button only closes it, and the next one saves once", async ({ page }) => {
      const { sent, dialog, list, quantity, save } = await openLink(page);

      await press(page, save);
      await expect(page.getByRole("option")).toHaveCount(0);
      await page.waitForTimeout(300);
      expect(sent).toEqual([]);
      await expect(list).toContainText("Alfa");
      await expect(quantity).toHaveValue("500,00");

      await press(page, save);
      await expect.poll(() => sent).toEqual(["link"]);
      await expect(dialog).toBeVisible();
    });

    test("numbers typed after closing it over a button change nothing", async ({ page }) => {
      const { sent, list, quantity, save } = await openLink(page);

      await press(page, save);
      await page.keyboard.type("25");
      await page.waitForTimeout(300);

      await expect(page.getByRole("option")).toHaveCount(0);
      await expect(list).toContainText("Alfa");
      await expect(quantity).toHaveValue("500,00");
      expect(sent).toEqual([]);
    });

    test("a press on a field closes it and the numbers go to that field", async ({ page }) => {
      const { list, chosen, measured } = await openDiscount(page);

      await press(page, measured);
      await expect(page.getByRole("option")).toHaveCount(0);
      await expect(measured).toBeFocused();
      await measured.press("ControlOrMeta+a");
      await page.keyboard.type("18");

      await expect(measured).toHaveValue("18");
      await expect(list).toHaveText(chosen);
    });

    test("the close button of the dialog waits for the next press", async ({ page }) => {
      const { dialog, quantity } = await openLink(page);
      const cancel = dialog.getByRole("button", { name: "Cancelar" });

      await press(page, cancel);
      await expect(page.getByRole("option")).toHaveCount(0);
      await page.waitForTimeout(400);
      await expect(dialog).toBeVisible();
      await expect(quantity).toHaveValue("500,00");
    });

    test("the backdrop of the dialog closes only the list, then the dialog", async ({ page }) => {
      const { dialog, quantity } = await openLink(page);
      const backdrop = page.locator("[data-slot=dialog-overlay]");
      const corner = async () => (name === "mouse" ? page.mouse.click(12, 12) : page.touchscreen.tap(12, 12));

      await expect(backdrop).toBeVisible();
      await corner();
      await expect(page.getByRole("option")).toHaveCount(0);
      await page.waitForTimeout(400);
      await expect(dialog).toBeVisible();
      await expect(quantity).toHaveValue("500,00");

      await corner();
      await expect(dialog).toBeHidden();
    });

    test("a long press on the save button only closes it too", async ({ page, browserName }) => {
      test.skip(name === "finger" && browserName !== "chromium", "only Chromium can hold a finger down");
      const { sent, quantity, save } = await openLink(page);

      await hold(page, save, name, 700);
      await expect(page.getByRole("option")).toHaveCount(0);
      await page.waitForTimeout(300);

      expect(sent).toEqual([]);
      await expect(quantity).toHaveValue("500,00");
    });

    test("the search field answers the first press", async ({ page }) => {
      await openLink(page);
      const search = page.locator("[data-slot=command-input]");

      await press(page, search);
      await page.keyboard.type("beta");

      await expect(search).toHaveValue("beta");
    });
  });
}

for (const by of ["mouse", "finger"] as const) {
  test.describe(`a dialog opened from inside the search list, with the ${by}`, () => {
    test.use({ hasTouch: by === "finger" });
    const pressing = (target: Locator) => (by === "mouse" ? target.click() : target.tap());

    test("answers its first press", async ({ page }) => {
      await page.setViewportSize({ width: 1024, height: 900 });
      await storeActiveCompany(page, farmOwner.id);
      await mockApi(page, { ...farming(), "GET /plantings": () => ({ status: 200, body: pageOf([]) }) });
      await page.goto(`/lavoura/colheitas/nova?safra=${HARVEST_ID}`);
      await waitForHydration(page);
      const list = page.locator("main").getByRole("combobox", { name: "Talhão" });
      await expect(list).toBeEnabled();
      await pressing(list);
      await pressing(page.locator("[data-slot=popover-content]").getByRole("button", { name: "Adicionar plantio" }));
      const dialog = page.getByRole("dialog", { name: "Adicionar plantio" });
      await expect(dialog).toBeVisible();
      await expect(page.locator("[data-slot=popover-content]")).toHaveCount(0);

      await pressing(dialog.getByRole("button", { name: "Cancelar" }));

      await expect(dialog).toBeHidden();
    });
  });
}

test.describe("an open search list, with the keyboard", () => {
  test.use({ viewport: { width: 1024, height: 900 } });

  test("Esc closes only the list and returns to it", async ({ page }) => {
    const { dialog, list } = await openLink(page);

    await page.keyboard.press("Escape");

    await expect(page.getByRole("option")).toHaveCount(0);
    await expect(dialog).toBeVisible();
    await expect(list).toBeFocused();
  });
});
