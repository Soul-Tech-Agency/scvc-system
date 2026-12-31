import { expect, test, type Page } from "@playwright/test";

import { aCompany } from "@/test/factories";

import { signedIn } from "./support/mock-api";
import { openAs, weighing } from "./weighing-mock";

const NAMES = ["Cerealista Boa Safra", "Cerealista Boa Vista", "Agropecuária Santa Rita"];
const companies = NAMES.map((name, index) => aCompany({ id: `n${index}`, name }));

async function visibleName(page: Page, name: string) {
  const text = page.getByRole("banner").getByText(name, { exact: true });
  await expect(text).toBeVisible();
  return text.evaluate((element) => {
    const range = document.createRange();
    range.selectNodeContents(element);
    const box = element.getBoundingClientRect();
    const lines = [...range.getClientRects()];
    return {
      lines: new Set(lines.map((line) => Math.round(line.top))).size,
      isCut: lines.some((line) => line.right > box.right + 1 || line.bottom > box.bottom + 1),
      hasBrokenWord: [...(element.textContent ?? "").matchAll(/\S+/g)].some((word) => {
        const part = document.createRange();
        part.setStart(element.firstChild as Text, word.index);
        part.setEnd(element.firstChild as Text, word.index + word[0].length);
        return new Set([...part.getClientRects()].map((line) => Math.round(line.top))).size > 1;
      }),
    };
  });
}

test("keeps the name on one line with an ellipsis at 320 px, breaking no word in two", async ({ page }) => {
  await page.setViewportSize({ width: 320, height: 640 });
  await openAs(page, "/balanca/tickets", { ...weighing(), ...signedIn({ companies }) }, "n0");
  const header = page.getByRole("banner");
  await expect(header.getByRole("button", { name: /^Avisos/ })).toBeVisible();

  expect(await visibleName(page, NAMES[0])).toMatchObject({ lines: 1, hasBrokenWord: false });
  await expect(header.getByRole("button", { name: new RegExp(NAMES[0]) }).locator("svg")).toBeHidden();
  expect(await header.evaluate((element) => element.scrollWidth - element.clientWidth)).toBeLessThanOrEqual(0);
});

for (const [index, name] of NAMES.entries()) {
  for (const large of [false, true]) {
    test(`shows the whole of "${name}" in the header${large ? " with the text at 200%" : ""}`, async ({ page }) => {
      await openAs(page, "/balanca/tickets", { ...weighing(), ...signedIn({ companies }) }, `n${index}`);
      if (large) {
        await page.evaluate(() => {
          document.documentElement.style.fontSize = "200%";
        });
      }
      const header = page.getByRole("banner");
      await expect(header.getByRole("button", { name: /^Avisos/ })).toBeVisible();

      const shown = await visibleName(page, name);

      expect(shown).toMatchObject({ isCut: false, hasBrokenWord: false });
      expect(shown.lines).toBeLessThanOrEqual(2);
      if (!large) expect((await header.boundingBox())?.height).toBe(56);
      expect(await header.evaluate((element) => element.scrollWidth - element.clientWidth)).toBeLessThanOrEqual(0);
    });
  }
}
