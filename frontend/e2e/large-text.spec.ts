import { expect, test, type Locator, type Page } from "@playwright/test";

import { aCashBox, anAccount } from "@/features/finance/test/factories";
import { pageOf } from "@/test/factories";

import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const accounts = [
  anAccount({ id: "a1", name: "Cooperativa Principal", balance: 109_320_000 }),
  aCashBox({ id: "a2", name: "Caixa da balança" }),
];

async function openWithLargeText(page: Page, width: number) {
  await page.setViewportSize({ width, height: 760 });
  await mockApi(page, {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf(accounts) }),
  });
  await storeActiveCompany(page, owner.id);
  await page.goto("/financeiro/contas");
  await expect(page.getByRole("link", { name: "Cooperativa Principal" })).toBeVisible();
  await page.evaluate(() => {
    document.documentElement.style.fontSize = "200%";
  });
}

async function brokenWords(text: Locator): Promise<string[]> {
  return text.evaluate((element) => {
    const node = element.firstChild as Text;
    return [...node.data.matchAll(/\S+/g)]
      .filter((word) => {
        const range = document.createRange();
        range.setStart(node, word.index);
        range.setEnd(node, word.index + word[0].length);
        return new Set([...range.getClientRects()].map((rect) => Math.round(rect.top))).size > 1;
      })
      .map((word) => word[0]);
  });
}

for (const width of [360, 320]) {
  test(`with the text at 200% at ${width} px nothing overlaps in the header and in a list`, async ({ page }) => {
    await openWithLargeText(page, width);

    await expect(async () => {
      const overlaps = await page.getByRole("banner").evaluate((header) => {
        const boxes = [...header.querySelectorAll("a, button")]
          .map((each) => ({ name: each.getAttribute("aria-label") ?? each.textContent, box: each.getBoundingClientRect() }))
          .filter(({ box }) => box.width > 0);
        return boxes.flatMap((one, index) =>
          boxes
            .slice(index + 1)
            .filter(
              ({ box }) =>
                Math.min(one.box.right, box.right) - Math.max(one.box.left, box.left) > 1 &&
                Math.min(one.box.bottom, box.bottom) - Math.max(one.box.top, box.top) > 1,
            )
            .map((other) => `${one.name} / ${other.name}`),
        );
      });
      expect(overlaps).toEqual([]);
      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    }).toPass({ timeout: 5_000 });
    const company = page.getByRole("banner").getByText(owner.name, { exact: true });
    expect((await company.boundingBox())?.width ?? 0).toBeGreaterThan(60);
    expect(await brokenWords(page.getByRole("link", { name: "Cooperativa Principal" }))).toEqual([]);
    expect(await brokenWords(page.getByRole("link", { name: "Caixa da balança" }))).toEqual([]);
  });
}

test("a field that takes the focus stays below the header of two lines", async ({ page }) => {
  await openWithLargeText(page, 360);
  await page.goto("/financeiro/contas/nova");
  const name = page.getByRole("textbox", { name: "Nome" });
  await expect(name).toBeVisible();
  await page.evaluate(() => {
    document.documentElement.style.fontSize = "200%";
  });
  const header = page.getByRole("banner");
  await expect.poll(async () => (await header.boundingBox())?.height ?? 0).toBeGreaterThan(150);
  await expect
    .poll(() =>
      header.evaluate(
        (element: HTMLElement) =>
          document.documentElement.style.getPropertyValue("--header-height") === `${element.offsetHeight}px`,
      ),
    )
    .toBe(true);
  await name.evaluate((field) => {
    field.blur();
    window.scrollTo(0, window.scrollY + field.getBoundingClientRect().bottom);
    field.focus();
  });
  await expect
    .poll(async () => ((await name.boundingBox())?.y ?? 0) - ((await header.boundingBox())?.height ?? 0))
    .toBeGreaterThanOrEqual(0);
});
