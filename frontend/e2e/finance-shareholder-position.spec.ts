import { expect, test, type Page } from "@playwright/test";

import type { ShareholderFarm } from "@/features/finance/api/shareholder-positions";
import { someSettings } from "@/features/finance/test/factories";
import {
  FARM_ID,
  JOAO,
  MARIA,
  PARTNER_ID,
  aFarm,
  aFarmChoice,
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

const DETAIL = `/parceiros/${PARTNER_ID}/posicao`;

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

test.describe("Posição do sócio on the partner's record", () => {
  test("has no horizontal scroll and no WCAG 2.2 AA violation", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    await open(page, DETAIL);
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    await page.mouse.move(0, 0);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("keeps the list of sócios at its address", async ({ page }) => {
    await open(page, "/financeiro/posicao-de-socios");
    await expect(page.getByRole("heading", { level: 1, name: "Posição dos sócios" })).toBeVisible();
  });

  test("is where the old address leads, with its tab", async ({ page }) => {
    await open(page, `/financeiro/posicao-de-socios/${PARTNER_ID}`);
    await expect(page).toHaveURL(new RegExp(`/parceiros/${PARTNER_ID}/posicao$`));
    await expect(
      page.getByRole("navigation", { name: "Páginas do parceiro" }).getByRole("link", { name: "Posição do sócio" }),
    ).toHaveAttribute("aria-current", "page");
  });
});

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
              set_by_name: "Lauro",
              set_at: new Date().toISOString(),
            },
          },
        };
      },
    });
    const opener = page.getByRole("button", { name: "Definir preço de referência do Milho" });
    await expect(opener).toBeVisible();
    await skipToContent(page);
    await tabTo(page, opener);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Preço de referência do Milho" });
    await expect(dialog.getByRole("textbox", { name: "Preço de referência" })).toBeFocused();
    await waitForAnimations(page);
    expect(await wcagViolations(page)).toEqual([]);
    await page.keyboard.type("6000");
    await expect(dialog.getByRole("status")).toContainText("Valor de referência: R$ 194.059,80");
    await page.keyboard.press("Enter");
    await expect(page.getByText("Preço de referência salvo.")).toBeVisible();
    await expect(dialog).toHaveCount(0);
    expect(body).toMatchObject({ partner_id: PARTNER_ID, price_per_sack: 6000 });
    await expect(opener).toBeFocused();
  });

  test("a price whose answer was lost is saved once, and another only when asked", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    const saved = new Set<string>();
    await open(page, DETAIL, {
      "POST /shareholder-reference-prices": (request) => {
        const key = request.headers()["idempotency-key"] ?? "";
        const status = saved.has(key) ? 200 : 201;
        saved.add(key);
        return {
          status,
          body: {
            data: {
              id: "r1",
              partner_id: PARTNER_ID,
              product_id: aGrainLine().product_id,
              price_per_sack: 6000,
              set_by_name: "Lauro",
              set_at: "2026-12-11T15:00:00Z",
            },
          },
        };
      },
    });
    await page.route(
      (url) => url.pathname.endsWith("/shareholder-reference-prices"),
      async (route) => {
        saved.add(route.request().headers()["idempotency-key"] ?? "");
        await route.abort("connectionreset");
      },
      { times: 1 },
    );
    const dialog = page.getByRole("dialog", { name: "Preço de referência do Milho" });
    const alert = dialog.getByRole("alert");
    const send = async () => {
      await page.getByRole("button", { name: "Definir preço de referência do Milho" }).click();
      await dialog.getByRole("textbox", { name: "Preço de referência" }).fill("60,00");
      await dialog.getByRole("button", { name: "Salvar preço" }).click();
    };
    await send();
    await expect(alert.filter({ hasText: /^Não recebemos a resposta do servidor\./ })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);

    await page.reload();
    await waitForHydration(page);
    await send();
    await expect(alert.filter({ hasText: "Este registro já tinha sido salvo. Nada foi duplicado." })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(saved.size).toBe(1);

    await dialog.getByRole("button", { name: "Registrar outro" }).click();
    await expect(page.getByText("Preço de referência salvo.")).toBeVisible();
    await expect(dialog).toHaveCount(0);
    expect(saved.size).toBe(2);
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

test.describe("The sócio of each farm", () => {
  test("is chosen by an owner with the keyboard, moves the farm to that position, and goes back to the CPF", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    let choice: ShareholderFarm["choice"] = null;
    const bodies: unknown[] = [];
    await open(page, "/financeiro/configuracoes#fazendas-dos-socios", {
      "GET /finance/settings": () => ({ status: 200, body: { data: someSettings({ shareholders: [JOAO, MARIA] }) } }),
      "GET /shareholder-farms": () => ({ status: 200, body: { data: [aFarm({ choice })] } }),
      "PUT /shareholder-farms": (request) => {
        const body = request.postDataJSON() as { partner_id: string | null };
        bodies.push(body);
        choice = body.partner_id ? aFarmChoice() : null;
        return { status: 200, body: { data: aFarm({ choice }) } };
      },
      "GET /shareholder-positions/*": (_request, [partnerId]) => ({
        status: 200,
        body: {
          data: aPosition({
            ...(partnerId === MARIA.partner_id ? MARIA : JOAO),
            farm_debts:
              partnerId === (choice ?? JOAO).partner_id
                ? [{ farm_name: "Fazenda Exemplo", open_amount: 1250000 }]
                : [],
          }),
        },
      }),
    });
    const heading = page.getByRole("heading", { level: 2, name: "Fazendas dos sócios" });
    const opener = page.getByRole("button", { name: "Escolher sócio de Fazenda Exemplo" });
    const dialog = page.getByRole("dialog", { name: "De quem é esta fazenda?" });
    const farms = page.getByRole("region", { name: "Fazendas do sócio (fora do total)" });
    await expect(heading).toBeFocused();
    await expect(page.getByText("De João, pelo CPF.")).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);

    await page.keyboard.press("Tab");
    await expect(opener).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(dialog.getByRole("combobox", { name: "Sócio" })).toBeFocused();
    await waitForAnimations(page);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("option", { name: "Pelo CPF (João)" })).toBeFocused();
    await page.keyboard.press("End");
    await expect(page.getByRole("option", { name: "Maria" })).toBeFocused();
    await page.keyboard.press("Enter");
    await dialog.getByRole("button", { name: "Salvar" }).press("Enter");
    await expect(dialog).toHaveCount(0);
    await expect(opener).toBeFocused();
    await expect(page.getByText("De Maria. Escolha de Ana em 30/12/2026.")).toBeVisible();
    await expect(page.getByText("Pelo CPF seria de João.")).toBeVisible();

    await page.goto(`/parceiros/${JOAO.partner_id}/posicao`);
    await expect(page.getByRole("region", { name: "Saldo após o encontro" })).toBeVisible();
    await expect(farms).toHaveCount(0);
    await page.goto(`/parceiros/${MARIA.partner_id}/posicao`);
    await expect(farms).toContainText("Fazenda Exemplo deve à Cerealista");
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);

    await farms.getByRole("link", { name: "Escolher o sócio de cada fazenda" }).click();
    await expect(heading).toBeFocused();
    await opener.click();
    await dialog.getByRole("combobox", { name: "Sócio" }).click();
    await page.getByRole("option", { name: "Pelo CPF (João)" }).click();
    await dialog.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("De João, pelo CPF.")).toBeVisible();
    expect(bodies).toEqual([
      { farm_company_id: FARM_ID, partner_id: MARIA.partner_id, current_partner_id: null },
      { farm_company_id: FARM_ID, partner_id: null, current_partner_id: MARIA.partner_id },
    ]);
  });
});

test.describe("Posição do sócio on a farm", () => {
  test("says the area does not exist and calls no sócio route", async ({ page }) => {
    await storeActiveCompany(page, "c2");
    const calls = await mockApi(page, {
      ...signedIn({ companies: [aCompany({ id: "c2", kind: "farm", name: "Fazenda Santa Luzia" })] }),
    });
    await page.goto(DETAIL);
    await waitForHydration(page);
    await expect(page.getByText("Esta área não existe para a sua companhia")).toBeVisible();
    expect(calls.filter((call) => call.includes("shareholder"))).toEqual([]);
  });
});
