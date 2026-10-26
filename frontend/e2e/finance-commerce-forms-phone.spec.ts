import { expect, test, type Page } from "@playwright/test";

import { nextNumberReads, walkToPayment } from "./finance-brokerage-world";
import { LONG, SHORT, id, onPhone, open } from "./finance-commerce-world";

async function obscuredStops(page: Page, stops: number): Promise<string[]> {
  const problems: string[] = [];
  for (let stop = 0; stop < stops; stop += 1) {
    await page.keyboard.press("Tab");
    const problem = await page.evaluate(() => {
      const active = document.activeElement;
      const bar = document.querySelector<HTMLElement>("[data-slot='form-actions']");
      if (!(active instanceof HTMLElement) || !bar || active === document.body) return null;
      if (bar.contains(active)) return null;
      const rect = active.getBoundingClientRect();
      const barRect = bar.getBoundingClientRect();
      if (rect.width === 0 || rect.height === 0) return null;
      const hidden = rect.top >= barRect.top - 0.5 && rect.bottom <= barRect.bottom + 0.5;
      if (!hidden) return null;
      const name = active.getAttribute("aria-label") || active.textContent?.trim().slice(0, 30) || active.id || active.tagName;
      return `${active.tagName.toLowerCase()} "${name}" is under the sticky bar (top ${Math.round(rect.top)}, bar ${Math.round(barRect.top)})`;
    });
    if (problem) problems.push(problem);
  }
  return problems;
}

const FORMS: ReadonlyArray<readonly [string, string]> = [
  ["the new contract", "/comercial/contratos/novo?tipo=sale"],
  ["the edit of a contract", `/comercial/contratos/${id(6)}/editar`],
  ["the new purchase", "/comercial/compras/nova"],
];

test.describe("The forms of the comercial on a phone", () => {
  for (const [name, path] of FORMS) {
    test(`never hides a focused control of ${name} under the sticky bar`, async ({ page }) => {
      test.skip(!onPhone(page), "the bar is sticky only on phones");
      await open(page, path, SHORT);
      await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
      expect(await obscuredStops(page, 45)).toEqual([]);
    });
  }

  test("keeps the sentence of the payment above the sticky bar once scrolled to the end", async ({ page }) => {
    test.skip(!onPhone(page), "the bar is sticky only on phones");
    const { world } = await open(page, "/comercial/contratos/novo?tipo=sale", LONG, nextNumberReads);
    await walkToPayment(page, world.harvest.name);
    await page.getByRole("radio", { name: "Por fixação" }).check();
    await page.getByRole("textbox", { name: "Dias" }).fill("10");
    await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
    const sentence = page.getByText("Cada fixação gera uma cobrança, 10 dias depois dela.").first();
    await expect(sentence).toBeVisible();
    const covered = await page.evaluate(() => {
      const bar = document.querySelector<HTMLElement>("[data-slot='step-actions']");
      const alerts = Array.from(document.querySelectorAll<HTMLElement>("[role='status']")).filter((node) =>
        node.textContent?.includes("Cada fixação gera uma cobrança"),
      );
      const target = alerts.find((node) => node.getBoundingClientRect().height > 2) ?? alerts[0];
      if (!bar || !target) return "no bar or sentence";
      const barTop = bar.getBoundingClientRect().top;
      const bottom = target.getBoundingClientRect().bottom;
      return bottom <= barTop + 0.5 ? "" : `sentence bottom ${Math.round(bottom)} is under the bar top ${Math.round(barTop)}`;
    });
    expect(covered).toBe("");
  });

  test("keeps the summary of the purchase above the sticky bar once scrolled to the end", async ({ page }) => {
    test.skip(!onPhone(page), "the bar is sticky only on phones");
    await open(page, "/comercial/compras/nova", SHORT);
    await expect(page.getByRole("heading", { level: 2, name: "Resumo" })).toBeVisible();
    await page.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
    const covered = await page.evaluate(() => {
      const bar = document.querySelector<HTMLElement>("[data-slot='form-actions']");
      const summary = Array.from(document.querySelectorAll<HTMLElement>("h2")).find((node) => node.textContent === "Resumo");
      const section = summary?.closest("section");
      if (!bar || !section) return "no bar or summary";
      const barTop = bar.getBoundingClientRect().top;
      const bottom = section.getBoundingClientRect().bottom;
      return bottom <= barTop + 0.5 ? "" : `summary bottom ${Math.round(bottom)} is under the bar top ${Math.round(barTop)}`;
    });
    expect(covered).toBe("");
  });
});
