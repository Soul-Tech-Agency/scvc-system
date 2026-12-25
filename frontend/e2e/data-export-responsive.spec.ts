import { expect, test, type Page } from "@playwright/test";

import { aBuildingExport, aReadyExport, anExpiredExport } from "@/features/data_export/test/factories";

import { exportsPage, openExports, reply } from "./data-export-mock";
import { aCompany } from "@/test/factories";
import { wcagViolations } from "./support/axe";
import { horizontalOverflow, signedIn } from "./support/mock-api";

const LONG_WORD =
  "CooperativaAgroindustrialDosProdutoresRuraisDoValeDoRioGrandeDoSulCooperativaAgroindustrialLtda";
const LONG_NAME = "Cooperativa Agroindustrial dos Produtores Rurais do Vale do Rio Grande do Sul Ltda";

const crowded = exportsPage([
  aReadyExport({ id: "e-long-word", company_name: LONG_WORD, size_bytes: 5_368_709_120 }),
  aReadyExport({ id: "e-long-name", company_name: LONG_NAME, size_bytes: 1_048_576 * 999 }),
  aBuildingExport({ id: "e-building", company_name: LONG_WORD }),
  anExpiredExport({ id: "e-expired", company_name: LONG_NAME }),
]);

async function boxesOutsideTheScreen(page: Page, scope: "header" | "main" | "body" = "body"): Promise<string[]> {
  return page.evaluate((area) => {
    const limit = document.documentElement.clientWidth;
    return [...document.querySelectorAll(`${area} *`)]
      .filter((element) => {
        const box = element.getBoundingClientRect();
        const style = getComputedStyle(element);
        if (box.width <= 2 || box.height <= 2) return false;
        if (style.visibility === "hidden" || style.display === "none") return false;
        return box.right > limit + 0.5 || box.left < -0.5;
      })
      .map((element) => {
        const box = element.getBoundingClientRect();
        const text = (element.textContent ?? "").trim().slice(0, 40);
        return `${element.tagName.toLowerCase()} "${text}" from ${Math.round(box.left)} to ${Math.round(box.right)} of ${limit}`;
      });
  }, scope);
}

async function clippedTexts(page: Page): Promise<string[]> {
  return page.evaluate(() =>
    [...document.querySelectorAll("main *")]
      .filter((element) => {
        const style = getComputedStyle(element);
        const clips = ["hidden", "clip"].includes(style.overflowX) || ["hidden", "clip"].includes(style.overflowY);
        const box = element.getBoundingClientRect();
        if (!clips || box.width <= 2 || box.height <= 2) return false;
        return element.scrollWidth > element.clientWidth + 1 || element.scrollHeight > element.clientHeight + 1;
      })
      .map((element) => `${element.tagName.toLowerCase()} "${(element.textContent ?? "").trim().slice(0, 40)}"`),
  );
}

test.describe("company data exports, layout", () => {
  test("keeps long names and big sizes inside the screen, with nothing to scroll sideways", { tag: "@visual" }, async ({ page }) => {
    await openExports(page, { list: reply(crowded) });
    await expect(page.getByRole("link", { name: /^Baixar \.zip de Cooperativa/ })).toHaveCount(2);

    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await boxesOutsideTheScreen(page)).toEqual([]);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("reflows the content at 320 px without scrolling sideways, with the download still full width", { tag: "@visual" }, async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 640 });
    await openExports(page, { list: reply(crowded) });
    const list = page.getByRole("list", { name: "Arquivos de dados das companhias apagadas" });
    await expect(list.getByRole("listitem")).toHaveCount(4);

    expect(await boxesOutsideTheScreen(page, "main")).toEqual([]);
    const item = await list.getByRole("listitem").first().boundingBox();
    const link = await list.getByRole("link").first().boundingBox();
    expect(link?.height).toBeGreaterThanOrEqual(43.99);
    expect(link?.width ?? 0).toBeGreaterThan((item?.width ?? 0) - 36);
    expect(await wcagViolations(page)).toEqual([]);
  });

  for (const name of [
    "Cerealista Boa Safra",
    "Fazenda Santa Luzia do Rio Grande",
    "Cooperativa Agroindustrial dos Produtores Rurais do Vale do Rio Grande",
  ]) {
    test(`keeps the Bare header inside a 360 px screen for a company named "${name}" (${name.length} letters)`, async ({
      page,
    }) => {
      await page.setViewportSize({ width: 360, height: 800 });
      const account = signedIn({ companies: [aCompany({ id: "c1", name })] });
      await openExports(page, {
        handlers: { "GET /companies": account["GET /companies"], "GET /company": account["GET /company"] },
      });
      await expect(page.getByRole("link", { name: `Voltar para ${name}` })).toBeVisible();

      expect(await boxesOutsideTheScreen(page, "header")).toEqual([]);
      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
      await expect(page.getByRole("button", { name: "Lauro" })).toBeInViewport({ ratio: 1 });
    });
  }

  test("keeps the Bare header, with the way back to a company, inside a 320 px screen", async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 640 });
    await openExports(page);
    await expect(page.getByRole("link", { name: "Voltar para Cerealista Boa Safra" })).toBeVisible();

    expect(await boxesOutsideTheScreen(page, "header")).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("keeps the table inside its frame from 768 px and the download on one line", async ({ page }) => {
    const width = page.viewportSize()?.width ?? 1280;
    test.skip(width < 768, "the phone shows list items, not a table");
    await openExports(page, { list: reply(crowded) });
    const table = page.getByRole("table", { name: "Arquivos de dados das companhias apagadas" });
    await expect(table).toBeVisible();

    const frame = await table.evaluate((element) => {
      const wrapper = element.parentElement;
      const tableBox = element.getBoundingClientRect();
      const wrapperBox = wrapper?.getBoundingClientRect();
      return {
        tableRight: tableBox.right,
        wrapperRight: wrapperBox?.right ?? 0,
        scrollsSideways: (wrapper?.scrollWidth ?? 0) > (wrapper?.clientWidth ?? 0) + 1,
      };
    });
    expect(frame.tableRight).toBeLessThanOrEqual(frame.wrapperRight + 0.5);
    expect(frame.scrollsSideways).toBe(false);
    for (const link of await table.getByRole("link").all()) {
      const box = await link.boundingBox();
      expect(box?.height ?? 0).toBeLessThan(40);
      expect(box?.height ?? 0).toBeGreaterThanOrEqual(24);
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("keeps the text readable when the reader widens line, letter, and word spacing", async ({ page }) => {
    await openExports(page, { list: reply(crowded) });
    await expect(page.getByRole("link", { name: /^Baixar \.zip de Cooperativa/ })).toHaveCount(2);

    await page.addStyleTag({
      content:
        "* { line-height: 1.5 !important; letter-spacing: 0.12em !important; word-spacing: 0.16em !important; } p { margin-bottom: 2em !important; }",
    });

    expect(await clippedTexts(page)).toEqual([]);
    await expect(page.getByText("O arquivo foi apagado em 09/09/2026.").first()).toBeVisible();
    await expect(page.getByText("Montando o arquivo. Isso pode levar alguns minutos.")).toBeVisible();
    await expect(page.getByRole("link", { name: /^Baixar \.zip de Cooperativa/ }).first()).toBeVisible();
  });
});
