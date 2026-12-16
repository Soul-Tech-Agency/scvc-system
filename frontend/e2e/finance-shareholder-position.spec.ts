import { expect, test, type Page } from "@playwright/test";

import {
  PARTNER_ID,
  aGrainLine,
  aPosition,
  aSummary,
} from "@/features/finance/test/shareholder";
import { aCompany, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { skipToContent, tabTo } from "./support/keyboard";
import {
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const DETAIL = `/financeiro/posicao-de-socios/${PARTNER_ID}`;

function position() {
  const base = aPosition();
  return aPosition({
    shareholder_owes: {
      ...base.shareholder_owes,
      grain_debts: {
        total_value: 0,
        truncated: false,
        items: [aGrainLine({ reference_price: null, reference_value: null })],
      },
    },
    net: { amount: 11000000, grain_value_missing: true },
  });
}

async function open(page: Page, path: string, extra: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  const calls = await mockApi(page, {
    ...signedIn({ companies: [owner, aCompany({ id: "c2", kind: "farm", name: "Fazenda Santa Luzia" })] }),
    "GET /shareholder-positions": () => ({ status: 200, body: { data: [aSummary()] } }),
    [`GET /shareholder-positions/*`]: () => ({ status: 200, body: { data: position() } }),
    "GET /permissions": () => ({ status: 200, body: { data: [], implied: {}, not_configured: [] } }),
    "GET /titles": () => ({ status: 200, body: pageOf([], 20) }),
    ...extra,
  });
  await page.goto(path);
  await waitForHydration(page);
  return calls;
}

for (const path of ["/financeiro/posicao-de-socios", DETAIL]) {
  test.describe(`Posição dos sócios at ${path.split("/").length > 3 ? "the detail" : "the list"}`, () => {
    test("has no horizontal scroll and no WCAG 2.2 AA violation", { tag: "@visual" }, async ({ page }) => {
      test.slow();
      await open(page, path);
      await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
      await page.mouse.move(0, 0);
      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
      expect(await wcagViolations(page)).toEqual([]);
    });
  });
}

test.describe("Posição do sócio with the keyboard only", () => {
  test("opens the price dialog, saves with Enter and gives the focus back", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    let body: unknown = null;
    await open(page, DETAIL, {
      "POST /shareholder-reference-prices": (request) => {
        body = request.postDataJSON();
        return {
          status: 201,
          body: {
            data: {
              id: "r1",
              partner_id: PARTNER_ID,
              product_id: aGrainLine().product_id,
              price_per_sack: 6000,
              set_by_name: "Luan",
              set_at: new Date().toISOString(),
            },
          },
        };
      },
    });
    const opener = page.getByRole("button", { name: "Definir preço de referência do Milho safrinha 2026" });
    await expect(opener).toBeVisible();
    await skipToContent(page);
    await tabTo(page, opener);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Preço de referência do Milho" });
    await expect(dialog.getByRole("textbox", { name: "Preço de referência" })).toBeFocused();
    await waitForAnimations(page);
    expect(await wcagViolations(page)).toEqual([]);
    await page.keyboard.type("6000");
    await expect(dialog.getByRole("status")).toContainText("Valor de referência: R$ 180.379,80");
    await page.keyboard.press("Enter");
    await expect(page.getByText("Preço de referência salvo.")).toBeVisible();
    await expect(dialog).toHaveCount(0);
    expect(body).toMatchObject({ partner_id: PARTNER_ID, price_per_sack: 6000 });
    await expect(opener).toBeFocused();
  });

  test("keeps the focus inside the unmark dialog and gives it back on Esc", async ({ page }) => {
    test.slow();
    await open(page, DETAIL);
    const opener = page.getByRole("button", { name: "Desmarcar Energia fazenda" });
    await skipToContent(page);
    await tabTo(page, opener);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Desmarcar a conta?" });
    await expect(dialog.getByRole("textbox", { name: "Motivo" })).toBeFocused();
    for (let stop = 0; stop < 8; stop += 1) {
      await page.keyboard.press("Tab");
      expect(await page.evaluate(() => document.activeElement?.closest("[role='dialog']") !== null)).toBe(true);
    }
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(opener).toBeFocused();
  });
});

test.describe("Posição dos sócios on a farm", () => {
  test("says the area does not exist and calls no sócio route", async ({ page }) => {
    await storeActiveCompany(page, "c2");
    const calls = await mockApi(page, {
      ...signedIn({ companies: [aCompany({ id: "c2", kind: "farm", name: "Fazenda Santa Luzia" })] }),
    });
    await page.goto("/financeiro/posicao-de-socios");
    await waitForHydration(page);
    await expect(page.getByText("Esta área não existe para a sua companhia")).toBeVisible();
    expect(calls.filter((call) => call.includes("shareholder"))).toEqual([]);
  });
});
