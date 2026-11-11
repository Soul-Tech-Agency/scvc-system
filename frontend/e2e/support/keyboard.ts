import { expect, type Locator, type Page } from "@playwright/test";

export async function tabTo(page: Page, target: Locator, maxStops = 80): Promise<void> {
  for (let stop = 0; stop < maxStops; stop += 1) {
    const focused = await target.evaluate((element) => element === document.activeElement).catch(() => false);
    if (focused) return;
    await page.keyboard.press("Tab");
  }
  await expect(target).toBeFocused();
}

export async function pressTo(page: Page, key: string, target: Locator): Promise<void> {
  await expect(async () => {
    await page.keyboard.press(key);
    await expect(target).toBeFocused({ timeout: 500 });
  }).toPass({ timeout: 5_000 });
}

// What a keyboard user does first on every page: use the skip link, so the Tab walk starts at the
// content instead of crossing the whole sidebar (~65 stops), which times out when the machine is busy.
// Hydration is not enough: the shell can still be the "Carregando…" fallback, where a Tab goes nowhere.
export async function skipToContent(page: Page): Promise<void> {
  const skip = page.getByRole("link", { name: "Ir para o conteúdo" });
  // The shell mounts only after the route and its queries load, which is slow when the machine is busy.
  await expect(skip).toBeAttached({ timeout: 15_000 });
  await page.keyboard.press("Tab");
  await expect(skip).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/#conteudo$/);
}

// A form page (StepForm and the account forms) moves the focus to its first control once it has mounted,
// so a first Tab no longer reaches the skip link: it goes on from that control. Wait for that hand-off
// instead of tabbing from the body, which would race it (or walk the whole sidebar when it loses).
export async function startInForm(page: Page): Promise<void> {
  await expect(page.getByRole("link", { name: "Ir para o conteúdo" })).toBeAttached({ timeout: 15_000 });
  await expect(page.locator("main :focus")).toHaveCount(1, { timeout: 15_000 });
}
