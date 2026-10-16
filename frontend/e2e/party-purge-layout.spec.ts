import { expect, test, type Locator, type Page } from "@playwright/test";

import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, storeActiveCompany } from "./support/mock-api";
import { activePurgeApi, removedCompany, removedPurgeApi, SCHEDULED } from "./party-purge-mock";

const PHONE_MAX = 639;
const TOUCH_TARGET = 44;
const MINIMUM_TARGET = 24;

function widthOf(page: Page): number {
  return page.viewportSize()?.width ?? 1280;
}

async function box(locator: Locator) {
  const found = await locator.boundingBox();
  if (!found) throw new Error("the element has no box");
  return found;
}

test.describe("Apagar a companhia, layout", () => {
  test("stacks the buttons full width at 44 px on a phone, the primary on top, and side by side from 640 px", async ({
    page,
  }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = activePurgeApi();
    await mockApi(page, handlers);
    await page.goto("/companhia/apagar");
    await waitForHydration(page);

    const primary = await box(page.getByRole("button", { name: "Receber código" }));
    const secondary = await box(page.getByRole("link", { name: "Cancelar" }));
    const form = await box(page.locator("main form"));

    if (widthOf(page) <= PHONE_MAX) {
      expect(primary.height).toBeGreaterThanOrEqual(TOUCH_TARGET);
      expect(secondary.height).toBeGreaterThanOrEqual(TOUCH_TARGET);
      expect(Math.abs(primary.width - form.width)).toBeLessThanOrEqual(1);
      expect(Math.abs(secondary.width - form.width)).toBeLessThanOrEqual(1);
      expect(primary.y).toBeLessThan(secondary.y);
    } else {
      expect(Math.abs(primary.y - secondary.y)).toBeLessThanOrEqual(2);
      expect(secondary.x).toBeLessThan(primary.x);
      expect(Math.abs(primary.x + primary.width - (form.x + form.width))).toBeLessThanOrEqual(1);
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("makes the options 44 px rows and keeps the page within max-w-2xl", async ({ page }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = activePurgeApi();
    await mockApi(page, handlers);
    await page.goto("/companhia/apagar");
    await waitForHydration(page);

    for (const name of ["WhatsApp", "E-mail"]) {
      const row = await box(page.locator("label", { has: page.getByRole("radio", { name }) }));
      expect(row.height).toBeGreaterThanOrEqual(TOUCH_TARGET);
    }
    const heading = await box(page.getByRole("heading", { level: 1, name: "Apagar a companhia" }));
    const column = await box(page.getByRole("heading", { level: 2, name: "Como funciona" }));
    expect(column.width).toBeLessThanOrEqual(672);
    expect(heading.x).toBeGreaterThanOrEqual(0);
    const fontSize = await page
      .getByRole("region", { name: "Como funciona" })
      .getByRole("list")
      .evaluate((list) => getComputedStyle(list).fontSize);
    expect(Number.parseFloat(fontSize)).toBeGreaterThanOrEqual(16);
  });

  test("collapses the trail to a single link below 640 px", async ({ page }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = activePurgeApi();
    await mockApi(page, handlers);
    await page.goto("/companhia/apagar");
    await waitForHydration(page);

    const trail = page.getByRole("navigation", { name: "Trilha de navegação" });
    if (widthOf(page) <= PHONE_MAX) {
      await expect(trail).toBeHidden();
      await expect(page.getByRole("main").getByRole("link", { name: "Dados da companhia" })).toBeVisible();
    } else {
      await expect(trail.getByRole("link", { name: "Dados da companhia" })).toBeVisible();
      await expect(trail.getByText("Apagar a companhia")).toBeVisible();
    }
  });

  test("joins the six slots of the code, 44 px each, and keeps the links of the step big enough to touch", async ({
    page,
  }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = activePurgeApi();
    await mockApi(page, handlers);
    await page.goto("/companhia/apagar?pedido=p1&canal=whatsapp");
    await waitForHydration(page);
    await expect(page.getByRole("textbox", { name: "Código de 6 dígitos" })).toBeFocused();

    const slots = page.locator("[data-slot='input-otp-slot']");
    await expect(slots).toHaveCount(6);
    const boxes = await Promise.all((await slots.all()).map((slot) => box(slot)));
    for (const slot of boxes) {
      expect(slot.height).toBeGreaterThanOrEqual(TOUCH_TARGET);
      expect(slot.width).toBeGreaterThanOrEqual(TOUCH_TARGET);
    }
    if (widthOf(page) <= PHONE_MAX) {
      const total = boxes[5].x + boxes[5].width - boxes[0].x;
      expect(Math.abs(total - 264)).toBeLessThanOrEqual(8);
    }
    const minimum = widthOf(page) <= PHONE_MAX ? TOUCH_TARGET : MINIMUM_TARGET;
    for (const name of ["Receber em outro lugar", "Pedir novo código"]) {
      const link = await box(page.getByRole("button", { name }));
      expect(link.height).toBeGreaterThanOrEqual(minimum);
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("shows the scheduled request with its cancel button full width on a phone", async ({ page }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = activePurgeApi({}, { scheduled: true });
    await mockApi(page, handlers);
    await page.goto("/companhia/apagar");
    await waitForHydration(page);

    const cancel = await box(page.getByRole("button", { name: "Cancelar o pedido", exact: true }));
    const note = await box(page.getByText(/^Até lá, a companhia funciona como sempre/));
    expect(cancel.height).toBeGreaterThanOrEqual(widthOf(page) <= PHONE_MAX ? TOUCH_TARGET : 36);
    if (widthOf(page) <= PHONE_MAX) {
      expect(Math.abs(cancel.width - note.width)).toBeLessThanOrEqual(2);
    } else {
      expect(cancel.x).toBeGreaterThan(note.x + note.width / 2);
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("shows the shell's banner in two lines at most, with its button full width and 44 px high on a phone", async ({
    page,
  }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = activePurgeApi({}, { scheduled: true });
    await mockApi(page, handlers);
    await page.goto("/companhia");
    await waitForHydration(page);

    const banner = page.getByRole("status").filter({ hasText: "Esta companhia será apagada" });
    const sentence = banner.locator("p");
    const action = banner.getByRole("button", { name: "Cancelar o pedido para apagar a companhia" });
    await expect(action).toBeVisible();
    const lineHeight = await sentence.evaluate((element) => Number.parseFloat(getComputedStyle(element).lineHeight));
    const sentenceBox = await box(sentence);
    expect(sentenceBox.height).toBeLessThanOrEqual(lineHeight * 2 + 1);
    const actionBox = await box(action);
    const bannerBox = await box(banner);
    if (widthOf(page) <= PHONE_MAX) {
      expect(actionBox.height).toBeGreaterThanOrEqual(TOUCH_TARGET);
      expect(actionBox.y).toBeGreaterThanOrEqual(sentenceBox.y + sentenceBox.height - 1);
      expect(actionBox.width).toBeGreaterThan(bannerBox.width * 0.7);
    } else {
      expect(Math.abs(actionBox.y - sentenceBox.y)).toBeLessThan(sentenceBox.height);
      expect(actionBox.x).toBeGreaterThan(sentenceBox.x);
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});

test.describe("Companhias removidas, layout", () => {
  test("shows the main button of each item full width at 44 px on a phone, and the row's menu as a 44 px target", async ({
    page,
  }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = removedPurgeApi([
      removedCompany(),
      removedCompany({ id: "r2", name: "Cerealista Antiga", document: "98765432000198", kind: "grain_merchant", purge: SCHEDULED }),
    ]);
    await mockApi(page, handlers);
    await page.goto("/companhias/removidas");
    await expect(page.getByText("2 companhias")).toBeVisible();

    const menu = await box(page.getByRole("button", { name: "Ações de Fazenda Santa Luzia" }));
    const button = await box(page.getByRole("link", { name: "Apagar os dados de Fazenda Santa Luzia" }));
    if (widthOf(page) <= PHONE_MAX) {
      const item = await box(page.getByRole("listitem").filter({ hasText: "Fazenda Santa Luzia" }));
      expect(menu.width).toBeGreaterThanOrEqual(TOUCH_TARGET);
      expect(menu.height).toBeGreaterThanOrEqual(TOUCH_TARGET);
      expect(button.height).toBeGreaterThanOrEqual(TOUCH_TARGET);
      expect(button.width).toBeGreaterThan(item.width * 0.8);
    } else {
      expect(button.height).toBeGreaterThanOrEqual(32);
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});
