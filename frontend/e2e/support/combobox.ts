import { expect, type Locator, type Page } from "@playwright/test";

// Picking an option closes the list with an exit animation and only then gives the focus back to the
// combobox. Opening the next combobox before that makes the late focus return close the new list,
// so wait until the list is gone and the focus is back.
export async function chooseFirstOption(page: Page, combobox: Locator): Promise<void> {
  await combobox.click();
  await page.getByRole("option").first().click();
  await expect(page.getByRole("listbox")).toHaveCount(0);
  await expect(combobox).toBeFocused();
}
