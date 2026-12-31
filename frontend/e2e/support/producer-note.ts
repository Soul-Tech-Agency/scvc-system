import type { Page } from "@playwright/test";

export async function answerNote(page: Page, answer = "Sim, a nota já está aqui"): Promise<void> {
  await page.getByRole("radio", { name: answer }).check();
}
