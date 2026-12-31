import { expect, test, type Page } from "@playwright/test";

import {
  ACCEPTED,
  EXCLUDED,
  ONLY,
  PAGES,
  REFUSED,
  company,
  recordPage,
  records,
  watch,
  type Kind,
} from "./support/every-page";
import { waitForHydration } from "./support/hydration";
import { BACKEND_LOG } from "./support/real-backend";
import { picture } from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");
test.describe.configure({ retries: 0 });

const PICTURED = new Set([
  "/balanca/tickets/recusados",
  "/balanca/tickets/[id]/desfazer",
  "/comercial/vendas/[id]/dividir",
  "/comercial/vendas/retiradas",
  "/estoque/residuo-da-limpeza",
  "/estoque/safras/saidas-antigas",
  "/estoque/saidas-na-cerealista",
  "/financeiro/encontros-de-contas",
  "/financeiro/pagamentos-a-funcionarios/salarios",
  "/financeiro/previsao",
  "/fiscal/notas/inutilizacoes",
  "/folha/conciliacao",
  "/folha/configuracoes/setores",
  "/folha/rateio",
  "/folha/relatorios/centros-de-custo",
  "/lavoura/maquinas",
  "/parceiros/[id]/posicao",
  "/financeiro/impostos-retidos",
]);

const WIDTHS = [1280, 390];

async function resize(page: Page, width: number): Promise<void> {
  await page.setViewportSize({ width, height: 844 });
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  // The phone's menu asks the server again when it mounts, and has no items until the answer.
  const bar = page.locator('[data-slot="bottom-bar"]').filter({ visible: true });
  if ((await bar.count()) > 0) {
    await expect(bar.getByRole("listitem"), "bottom menu without items").not.toHaveCount(0);
  }
}

function measure(page: Page, width: number): Promise<string[]> {
  return page.evaluate((width) => {
    const found: string[] = [];
    const shown = (element: Element) =>
      element.checkVisibility({ visibilityProperty: true }) && !element.closest('[aria-hidden="true"], .sr-only');
    for (const alert of document.querySelectorAll('[data-slot="alert"]')) {
      const text = alert.textContent?.trim() ?? "";
      const wide = alert.getBoundingClientRect().width;
      if (shown(alert) && text && wide < 160) {
        found.push(`at ${width} px, a notice ${Math.round(wide)} px wide: "${text.slice(0, 60)}"`);
      }
    }
    for (const input of document.querySelectorAll("input")) {
      if (!["text", "search", "tel", "email", "url", "number"].includes(input.type)) continue;
      if (!input.value || !shown(input) || getComputedStyle(input).textOverflow === "ellipsis") continue;
      if (input.scrollWidth > input.clientWidth) {
        const name = input.labels?.[0]?.textContent ?? input.getAttribute("aria-label") ?? input.name;
        found.push(`at ${width} px, the field "${name}" cuts "${input.value}"`);
      }
    }
    const root = document.documentElement;
    if (width === 390 && root.scrollWidth > root.clientWidth) {
      found.push(`at 390 px, the page is ${root.scrollWidth} px wide`);
    }
    return found;
  }, width);
}

async function visit(page: Page, seen: string[], route: string, path: string, refused: boolean): Promise<string[]> {
  const found: string[] = [];
  seen.length = 0;
  try {
    await page.goto(path, { timeout: 20_000 });
    await waitForHydration(page);
    const heading = page.getByRole("heading", { level: 1 }).first();
    await heading.waitFor({ timeout: 15_000 });
    // A page that keeps asking the server never goes idle.
    await page.waitForLoadState("networkidle", { timeout: 5_000 }).catch(() => undefined);
    // A page that redirects stays hidden in the document, with its skeleton.
    await expect(page.locator('main [aria-busy="true"]').filter({ visible: true }), "still loading").toHaveCount(0);
    const title = (await heading.innerText()).trim();
    if (refused && title !== REFUSED) found.push(`expected the refusal of the company's kind, got "${title}"`);
    if (!refused && (title === REFUSED || /não encontrad|Não foi possível|Sem permissão/i.test(title))) {
      found.push(`heading "${title}"`);
    }
    const failed = page.getByText(/Não foi possível carregar/).filter({ visible: true });
    const retry = page.getByRole("button", { name: "Tentar de novo" });
    if ((await failed.count()) + (await retry.count()) > 0) {
      found.push(`error block: ${(await page.getByRole("main").innerText()).replace(/\s+/g, " ").slice(0, 200)}`);
    }
    const size = page.viewportSize()!;
    const layout: string[] = [];
    for (const width of WIDTHS) {
      await resize(page, width);
      layout.push(...(await measure(page, width)));
    }
    found.push(...layout);
    if ((PICTURED.has(route) && !refused) || layout.length > 0) {
      const name = `volta-${route.slice(1).replace(/\//g, "-").replace(/[[\]]/g, "")}`;
      for (const width of WIDTHS) {
        await resize(page, width);
        await picture(page, `${name}-${width}`);
      }
    }
    await page.setViewportSize(size);
  } catch (error) {
    found.push(String(error).split("\n").slice(0, 3).join(" "));
  }
  return [...found, ...seen]
    .map((problem) => `${path}: ${problem}`)
    .filter((problem) => !ACCEPTED[route]?.some((accepted) => accepted.test(problem)));
}

for (const kind of ["grain_merchant", "farm"] as const) {
  const other: Kind = kind === "farm" ? "grain_merchant" : "farm";
  const fixed = PAGES.filter((route) => !route.includes("[") && !(route in EXCLUDED));

  for (const half of [0, 1]) {
    test(`every fixed page opens for a ${kind}, half ${half + 1}`, async ({ page }) => {
      test.setTimeout(900_000);
      await company(page, kind);
      const seen = watch(page);
      const problems: string[] = [];
      for (const route of fixed.filter((_, index) => index % 2 === half)) {
        problems.push(...(await visit(page, seen, route, route, ONLY[other].test(route))));
      }
      expect(problems).toEqual([]);
    });
  }

  test(`every record page opens for a ${kind}`, async ({ page, browser }) => {
    test.setTimeout(900_000);
    const world = await company(page, kind);
    const problems: string[] = [];
    const ids = await records(world, browser, kind, problems);
    const seen = watch(page);
    for (const route of PAGES.filter((each) => each.includes("[") && !(each in EXCLUDED))) {
      const refused = ONLY[other].test(route);
      const { record, path } = recordPage(route, ids, refused);
      if (!refused && !record) problems.push(`${route}: a new page with no record in this tour`);
      if (!path) continue;
      problems.push(...(await visit(page, seen, route, path, refused)));
    }
    expect(problems).toEqual([]);
  });
}
