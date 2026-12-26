import { expect, test, type Locator, type Page } from "@playwright/test";

import { anAccount } from "@/features/finance/test/factories";
import { bottomBarItems } from "@/lib/bottom-bar";
import { NAV_ITEMS } from "@/lib/navigation";
import { aPartnerListItem, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const accounts = Array.from({ length: 12 }, (_, index) => anAccount({ id: `a${index}`, name: `Conta ${index + 1}` }));

async function open(page: Page, path: string, width = 360, height = 700) {
  await page.setViewportSize({ width, height });
  await mockApi(page, {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf(accounts) }),
    "GET /partners": () => ({ status: 200, body: pageOf([aPartnerListItem()]) }),
  });
  await storeActiveCompany(page, owner.id);
  await page.goto(path);
}

const bar = (page: Page) => page.locator("[data-slot=bottom-bar]");

async function box(target: Locator) {
  const found = await target.boundingBox();
  if (!found) throw new Error("not on screen");
  return found;
}

test.describe("the phone's bottom bar", () => {
  for (const width of [360, 320]) {
    test(`fits a list at ${width} px and covers nothing`, async ({ page }) => {
      await open(page, "/financeiro/contas", width);
      const more = bar(page).getByRole("button", { name: /^Mais ?, contém a página atual$/ });
      await expect(more).toBeVisible();
      await expect(bar(page).getByRole("link")).toHaveCount(4);
      for (const place of await bar(page).locator("a, button").all()) {
        const { width: placeWidth, height } = await box(place);
        expect(Math.min(placeWidth, height)).toBeGreaterThanOrEqual(44);
      }
      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
      expect(await wcagViolations(page)).toEqual([]);

      await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
      const last = page.locator("main").locator("a, button").filter({ visible: true }).last();
      const { y, height } = await box(last);
      expect(y + height).toBeLessThanOrEqual((await box(bar(page))).y);
    });
  }

  for (const width of [360, 320]) {
    test(`breaks no label inside a word at ${width} px`, async ({ page }) => {
      const permissions = [...new Set(NAV_ITEMS.flatMap((item) => item.requires ?? []))];
      const members = [
        { role: "owner" as const, permissions: [] },
        ...permissions.map((permission) => ({ role: "restricted" as const, permissions: [permission] })),
      ];
      const labels = [
        ...new Set(
          members.flatMap((membership) =>
            (["farm", "grain_merchant"] as const).flatMap((kind) =>
              [true, false].flatMap((isEmployee) =>
                bottomBarItems(kind, membership, { isEmployee }).destinations.map(({ label }) => label),
              ),
            ),
          ),
        ),
      ];
      expect(labels).toContain("Aplicações");
      await open(page, "/financeiro/contas", width);
      await expect(bar(page).getByRole("link")).toHaveCount(4);
      const broken = await bar(page).evaluate((nav, words) => {
        const rest = [...nav.querySelectorAll<HTMLElement>("a > span:last-child")];
        nav.querySelectorAll<HTMLElement>("a, button").forEach((place) => (place.style.fontWeight = "600"));
        const isBroken = (label: string) => {
          rest.forEach((span) => (span.textContent = label));
          const text = rest[0].firstChild as Text;
          return [...label.matchAll(/\S+/g)].some((word) => {
            const range = document.createRange();
            range.setStart(text, word.index);
            range.setEnd(text, word.index + word[0].length);
            return new Set([...range.getClientRects()].map((rect) => Math.round(rect.top))).size > 1;
          });
        };
        return words.filter((label) => isBroken(label) || nav.scrollWidth > nav.clientWidth);
      }, labels);
      expect(broken).toEqual([]);
    });
  }

  test("keeps the next control in sight when Tab leaves a text field", async ({ page }) => {
    await open(page, "/financeiro/contas");
    await expect(bar(page).getByRole("link")).toHaveCount(4);
    await page.locator("main").evaluate((main) => {
      main.insertAdjacentHTML(
        "beforeend",
        '<div style="height:900px"></div><input aria-label="Campo"><div style="height:700px"></div><button type="button">No fim</button>',
      );
    });
    await page.getByRole("textbox", { name: "Campo" }).focus();
    await expect(bar(page)).toBeHidden();
    await page.keyboard.press("Tab");
    const last = page.getByRole("button", { name: "No fim" });
    await expect(last).toBeFocused();
    await expect(bar(page)).toBeVisible();
    const { y, height } = await box(last);
    expect(y + height).toBeLessThanOrEqual((await box(bar(page))).y);
  });

  test("never hides the control that has the focus", async ({ page }) => {
    await open(page, "/financeiro/contas");
    await expect(bar(page).getByRole("link")).toHaveCount(4);
    const top = (await box(bar(page))).y;
    const controls = page.locator("main").locator("a, button").filter({ visible: true });
    await controls.first().focus();
    for (let stop = 1; stop < (await controls.count()); stop += 1) {
      await page.keyboard.press("Tab");
      const bottom = await page.evaluate(() => {
        const focused = document.activeElement;
        return focused?.closest("main") ? focused.getBoundingClientRect().bottom : 0;
      });
      expect(bottom).toBeLessThanOrEqual(top);
    }
  });

  test("leaves the place to the action bar of a form", async ({ page }) => {
    await open(page, "/financeiro/contas/nova");
    await expect(page.locator("[data-bottom-actions]")).toBeVisible();
    await expect(bar(page)).toBeHidden();
  });

  test("goes away while a text field has the focus", async ({ page }) => {
    await open(page, "/parceiros");
    await expect(bar(page)).toBeVisible();
    const search = page.locator("main").getByRole("textbox", { name: "Buscar parceiros" });
    await search.focus();
    await expect(bar(page)).toBeHidden();
    await search.blur();
    await expect(bar(page)).toBeVisible();
  });

  test("keeps two destinations and Mais with the text at 200%", async ({ page }) => {
    await open(page, "/financeiro/contas");
    await expect(bar(page).getByRole("link")).toHaveCount(4);
    await page.evaluate(() => {
      document.documentElement.style.fontSize = "200%";
    });
    await expect(bar(page).getByRole("link")).toHaveCount(2);
    await expect(bar(page).getByRole("button", { name: /^Mais/ })).toBeVisible();
    expect(await bar(page).evaluate((nav) => nav.scrollWidth - nav.clientWidth)).toBeLessThanOrEqual(0);
  });

  test("marks the current page in forced colors, in the bar and in the side menu", async ({ page }) => {
    await page.emulateMedia({ forcedColors: "active" });
    await open(page, "/financeiro/contas");
    const mark = (target: Locator) =>
      target.evaluate((element) => {
        const probe = document.body.appendChild(document.createElement("i"));
        probe.style.backgroundColor = "Highlight";
        const highlight = getComputedStyle(probe).backgroundColor;
        probe.remove();
        return getComputedStyle(element, "::before").backgroundColor === highlight;
      });
    expect(await mark(bar(page).getByRole("button", { name: /^Mais/ }))).toBe(true);

    await page.setViewportSize({ width: 1280, height: 700 });
    const items = page.locator('[data-slot="sidebar-menu-button"]');
    const current = page.locator('[data-slot="sidebar-menu-button"][data-active="true"]');
    await expect(current).toBeVisible();
    expect(await mark(current)).toBe(true);
    await expect(items.first()).toHaveCSS("outline-style", "none");
    await items.first().focus();
    await page.keyboard.press("Tab");
    await expect(items.and(page.locator(":focus"))).toHaveCSS("outline-style", "solid");
  });

  test("is hidden on a short screen and from 768 px", async ({ page }) => {
    await open(page, "/financeiro/contas");
    await expect(bar(page)).toBeVisible();
    await page.setViewportSize({ width: 700, height: 400 });
    await expect(bar(page)).toBeHidden();
    await page.setViewportSize({ width: 768, height: 1024 });
    await expect(bar(page)).toHaveCount(0);
  });
});
