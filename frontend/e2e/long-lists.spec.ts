import { expect, test, type Locator, type Page } from "@playwright/test";

import { waitForAnimations } from "./support/axe";
import { openInteractivePage, startInteractiveServer } from "./support/interactive-page";

test.use({ hasTouch: true });

test.beforeAll(async () => {
  await startInteractiveServer("long-lists");
});

const LISTS = ["Seleção", "Seleção abaixo", "Busca", "Opções", "Painel", "Menu", "Nome"];
const PLACES = [
  { name: "on the page", search: "" },
  { name: "in a dialog", search: "?cenario=dialogo" },
];
const HEIGHTS = [
  { name: "the whole screen", height: 800 },
  { name: "the keyboard open", height: 420 },
];

const PAUSE = 300;

async function scrollerOf(page: Page, last: Locator): Promise<Locator> {
  await last.evaluate((element) => {
    let parent = element.parentElement;
    while (parent && !(parent.scrollHeight > parent.clientHeight + 1 && /auto|scroll/.test(getComputedStyle(parent).overflowY))) {
      parent = parent.parentElement;
    }
    parent?.setAttribute("data-scroller", "");
  });
  return page.locator("[data-scroller]");
}

async function swipe(page: Page, scroller: Locator) {
  const box = await scroller.boundingBox();
  if (!box) throw new Error("The list is not on the screen");
  const bottom = Math.min(box.y + box.height, page.viewportSize()?.height ?? 800);
  const x = box.x + box.width / 2;
  const start = bottom - 12;
  const step = (start - box.y - 12) / 10;
  if (page.context().browser()?.browserType().name() === "chromium") {
    const client = await page.context().newCDPSession(page);
    await client.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x, y: start }] });
    for (let move = 1; move <= 10; move += 1) {
      await client.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [{ x, y: start - move * step }] });
      await page.waitForTimeout(16);
    }
    await client.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    await client.detach();
  } else {
    await scroller.evaluate(async (element, distance) => {
      const target = element.querySelector("[role=option], [role=menuitem]") ?? element;
      const touch = (type: string) => {
        const event = new Event(type, { bubbles: true, cancelable: true });
        Object.assign(event, { touches: [], targetTouches: [], changedTouches: [{ clientX: 0, clientY: 0 }] });
        target.dispatchEvent(event);
      };
      touch("touchstart");
      touch("touchmove");
      for (let move = 0; move < 10; move += 1) {
        element.scrollTop += distance;
        await new Promise((resolve) => requestAnimationFrame(resolve));
      }
      touch("touchend");
    }, step);
  }
  await page.waitForTimeout(PAUSE);
}

const topOf = (option: Locator) => option.evaluate((element) => element.getBoundingClientRect().top);

const isSeen = (option: Locator) =>
  option.evaluate((element) => {
    const { left, width, top, height } = element.getBoundingClientRect();
    const seen = document.elementFromPoint(left + width / 2, top + height / 2);
    return seen !== null && (element.contains(seen) || seen.contains(element));
  });

for (const { name: place, search } of PLACES) {
  for (const { name: size, height } of HEIGHTS) {
    test.describe(`Long lists ${place}, with ${size}`, () => {
      for (const list of LISTS) {
        test(`"${list}" follows the finger to its last option`, async ({ page }, testInfo) => {
          test.skip(testInfo.project.name === "tablet", "the same lists as on the desktop");
          test.slow();
          await page.setViewportSize({ width: page.viewportSize()?.width ?? 360, height });
          await openInteractivePage(page, "long-lists", { search });
          if (search) await page.getByRole("button", { name: "Abrir" }).tap();
          const isName = list === "Nome";
          const trigger = page.getByLabel(list, { exact: true }).first();
          const first = page.getByText("Unidade 1", { exact: true }).last();
          const last = page.getByText(isName ? "Unidade 20" : "Unidade 60", { exact: true }).last();
          if (isName) await trigger.fill("uni");
          else await trigger.tap();
          await expect(last).toBeAttached();
          await waitForAnimations(page);
          const scroller = await scrollerOf(page, last);

          let top = await topOf(first);
          for (let turn = 0; turn < 60 && !(await isSeen(last)); turn += 1) {
            await swipe(page, scroller);
            const next = await topOf(first);
            if (!(await isSeen(last))) expect(next, `swipe ${turn + 1}`).toBeLessThan(top);
            top = next;
          }
          await last.tap();
          if (isName) await expect(trigger).toHaveValue("Unidade 20");
          else await expect(trigger).toContainText("Unidade 60");
        });
      }
    });
  }
}
