import { expect, test, type Locator, type Page } from "@playwright/test";

import { FUNRURAL_ID, openWithholdings } from "./finance-withholdings-world";

test.use({ hasTouch: true, viewport: { width: 393, height: 659 } });

async function openRate(page: Page): Promise<Locator> {
  await openWithholdings(page, `/financeiro/impostos-retidos/impostos/${FUNRURAL_ID}`);
  const field = page.getByRole("textbox", { name: "Percentual", exact: true });
  await expect(field).toHaveValue("1,63");
  return field;
}

const caretOf = (field: Locator) =>
  field.evaluate((input: HTMLInputElement) => [input.selectionStart, input.selectionEnd]);

test("what is typed after a tap replaces the filled percentual", async ({ page }) => {
  const field = await openRate(page);
  await field.tap();
  await page.keyboard.type("7,55");
  await expect(field).toHaveValue("7,55");
});

test("a second tap places the caret, to change part of the percentual", async ({ page }) => {
  const field = await openRate(page);
  await field.tap();
  await page.waitForTimeout(600);
  await field.tap();
  const [start, end] = await caretOf(field);
  expect(start).toBe(end);
  await page.keyboard.press("End");
  await page.keyboard.press("Backspace");
  await page.keyboard.type("5");
  await expect(field).toHaveValue("1,65");
});

test("the caret stays in the middle of the percentual while a digit is changed", async ({ page }) => {
  const field = await openRate(page);
  await field.tap();
  await page.waitForTimeout(600);
  await field.tap();
  await page.keyboard.press("End");
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("Backspace");
  await page.keyboard.type("5");
  await expect(field).toHaveValue("1,53");
});

test("the percentual is cleared and typed again", async ({ page }) => {
  const field = await openRate(page);
  await field.tap();
  await page.keyboard.press("Backspace");
  await expect(field).toHaveValue("");
  await page.keyboard.type("7,55");
  await expect(field).toHaveValue("7,55");
});

test("pasted text replaces the filled percentual", async ({ page }) => {
  const field = await openRate(page);
  await field.tap();
  await page.evaluate(() => document.execCommand("insertText", false, "7,55"));
  await expect(field).toHaveValue("7,55");
});
