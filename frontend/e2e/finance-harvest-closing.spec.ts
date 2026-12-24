import { expect, test, type Locator, type Page } from "@playwright/test";

import {
  aHarvestPosition,
  aProductPosition,
  POSITION_HARVEST_ID,
} from "@/features/finance/test/employee-payments";
import { aClosing, aPreview, aPreviewProduct, CLOSING_ID, TICKET_1202 } from "@/features/finance/test/harvest-closings";
import { aHarvest, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const SACK = 60_000;
const harvest = aHarvest({ id: POSITION_HARVEST_ID, name: "Soja 2025/26" });

const capacity = {
  accounts: [{ account_id: "01960000-0000-7000-8000-0000000003b1", account_name: "Banco do Brasil", balance: 35_000_000 }],
  cash: 35_000_000,
  receivable_titles: 6_000_000,
  contracts_to_deliver: 24_200_000,
  receivable: 30_200_000,
  producer_payable_titles: 0,
  pending_purchases_value: 0,
  producer_payables: 0,
  third_party: [],
  capacity: 65_200_000,
  per_product: [{ product_id: "p1", product_name: "Soja", price_per_sack: 12_000, quantity: 326_000_000 }],
  no_cash: false,
  missing_board_prices: [{ product_id: "p2", product_name: "Milho" }],
  shareholders: [{ partner_id: "s1", partner_name: "Marco Antonio Martins Ramos" }],
  terms: {
    buyer_days: 2,
    buyer_pays_on: "2026-10-20",
    producer_days: 3,
    producer_paid_on: "2026-10-21",
    slack_days: 1,
    risk: false,
  },
};

const withOwners = aProductPosition({
  bought_unpriced: 300 * SACK,
  owners: [
    { group: "house", owner_id: null, owner_name: null, quantity: 1_000 * SACK },
    { group: "third_party", owner_id: "j1", owner_name: "João da Silva", quantity: 800 * SACK },
  ],
  house_total: 1_000 * SACK,
  third_party_total: 800 * SACK,
  silo_total: 1_800 * SACK,
});

const reopened = aClosing({
  status: "reopened",
  reopened_at: "2026-05-12T12:00:00Z",
  reopened_by_name: "Ana Souza",
  reopen_reason: "Compra registrada depois",
});
const inForce = aClosing({ id: "c2", closed_at: "2026-05-20T12:00:00Z" });

function finance(extra: Handlers = {}): Handlers {
  return {
    ...extra,
    ...signedIn(),
    "GET /harvests": () => ({ status: 200, body: pageOf([harvest], 100) }),
    "GET /harvests/*": () => ({ status: 200, body: { data: harvest } }),
    "GET /finance/reports/receiving-capacity": () => ({ status: 200, body: { data: capacity } }),
    "GET /finance/reports/harvest-position": () => ({
      status: 200,
      body: { data: aHarvestPosition({ products: [withOwners] }) },
    }),
  };
}

async function open(page: Page, path: string, handlers: Handlers) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, handlers);
  await page.goto(path);
  await waitForHydration(page);
}

async function expectAccessible(page: Page) {
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

async function expectTouchTarget(page: Page, target: Locator) {
  await expect(target).toBeVisible();
  if ((page.viewportSize()?.width ?? 1280) > 360) return;
  const box = await target.boundingBox();
  expect(box?.height ?? 0).toBeGreaterThanOrEqual(43.99);
}

test.describe("Capacidade de recebimento", () => {
  test("is accessible and gives its links a 44 px target on a phone", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/comercial/capacidade-de-recebimento", finance());

    await expectTouchTarget(page, page.getByRole("link", { name: "Caixa", exact: true }));
    await expectTouchTarget(page, page.getByRole("link", { name: "Lançar lousa" }));
    await expectTouchTarget(page, page.getByRole("link", { name: "Mudar os sócios" }));
    await expectAccessible(page);
  });
});

test.describe("Posição da safra", () => {
  test("links the owners, the unpriced purchases and the closing history with 44 px targets on a phone", { tag: "@visual" }, async ({
    page,
  }) => {
    await open(
      page,
      "/comercial/posicao-da-safra",
      finance({ "GET /harvest-closings": () => ({ status: 200, body: pageOf([aClosing({ status: "reopened" })]) }) }),
    );

    await expect(page.getByText("Esta safra já foi fechada e reaberta antes.")).toBeVisible();
    await expectTouchTarget(page, page.getByRole("link", { name: "Mudar os sócios" }));
    await expectTouchTarget(page, page.getByRole("link", { name: "Ver compras sem preço" }));
    await expectTouchTarget(page, page.getByRole("link", { name: "Ver o histórico de fechamentos" }));
    await expect(page.getByRole("link", { name: "Fechar safra" })).toHaveAttribute(
      "href",
      `/comercial/fechamentos-de-safra/novo?safra=${POSITION_HARVEST_ID}`,
    );
    await expectAccessible(page);
  });
});

test.describe("Posição da safra em 360 px", () => {
  test.use({ viewport: { width: 360, height: 800 } });

  test("keeps explicit table roles on the stacked tables, for Safari and VoiceOver", async ({ page }) => {
    await open(page, "/comercial/posicao-da-safra", finance());

    const owners = page.getByRole("table", { name: /De quem é o grão de/ });
    await expect(owners).toBeVisible();
    await expect(owners.getByRole("rowheader", { name: "Da casa", exact: true })).toBeVisible();
    await expect(owners.getByRole("rowheader", { name: "Total no silo", exact: true })).toBeVisible();
    await expect(owners.getByRole("cell").first()).toBeVisible();

    const bare = await page.evaluate(() => {
      const tables = [...document.querySelectorAll("main table")];
      const missing = (selector: string, role: string) =>
        tables.flatMap((table) => [...table.querySelectorAll(selector)]).filter((el) => el.getAttribute("role") !== role).length;
      return {
        tables: tables.length,
        table: tables.filter((table) => table.getAttribute("role") !== "table").length,
        rows: missing("tr", "row"),
        cells: missing("td", "cell"),
        groups: missing("tbody, thead", "rowgroup"),
        heads: tables.flatMap((table) => [...table.querySelectorAll("th")]).filter((th) => !th.getAttribute("role")).length,
      };
    });
    expect(bare.tables).toBeGreaterThan(0);
    expect(bare).toMatchObject({ table: 0, rows: 0, cells: 0, groups: 0, heads: 0 });
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});

test.describe("Fechamento a partir de Estoque > Safras", () => {
  test("closes a harvest from the list, finds the closing there and in the harvest, and reopens it", async ({ page }) => {
    let current: ReturnType<typeof aClosing> | null = null;
    await open(
      page,
      "/estoque/safras",
      finance({
        "GET /harvest-closings/preview": () => ({ status: 200, body: { data: aPreview() } }),
        "GET /harvest-closings/*": () => ({ status: 200, body: { data: current ?? aClosing() } }),
        "GET /harvest-closings": (request) => {
          const status = new URL(request.url()).searchParams.get("status");
          const rows = current && (status === null || status === current.status) ? [current] : [];
          return { status: 200, body: pageOf(rows) };
        },
        "POST /harvest-closings/*/reopen": () => {
          current = reopened;
          return { status: 200, body: { data: current } };
        },
        "POST /harvest-closings": () => {
          current = aClosing();
          return { status: 201, body: { data: current } };
        },
      }),
    );

    await page.getByRole("button", { name: "Ações de Soja 2025/26" }).click();
    await page.getByRole("menuitem", { name: "Fechar safra" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Fechar safra Soja 2025/26" })).toBeVisible();
    await page.getByRole("button", { name: "Fechar safra" }).click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Fechar safra" }).click();
    await expect(page).toHaveURL(new RegExp(`/comercial/fechamentos-de-safra/${CLOSING_ID}$`));

    await page.getByRole("link", { name: "Soja 2025/26" }).filter({ visible: true }).click();
    await expect(page).toHaveURL(new RegExp(`/estoque/safras/${POSITION_HARVEST_ID}$`));
    await expect(page.getByText(/^Safra fechada em /)).toBeVisible();
    await expect(page.getByRole("link", { name: "Fechar safra" })).toHaveCount(0);
    await expectAccessible(page);

    await page.goto("/estoque/safras");
    await waitForHydration(page);
    await page.getByRole("button", { name: "Ações de Soja 2025/26" }).click();
    await page.getByRole("menuitem", { name: "Ver o fechamento" }).click();
    await page.getByRole("button", { name: "Mais ações do fechamento" }).click();
    await page.getByRole("menuitem", { name: "Reabrir safra" }).click();
    const dialog = page.getByRole("dialog", { name: "Reabrir a safra Soja 2025/26?" });
    await dialog.getByRole("textbox", { name: "Motivo da reabertura" }).fill("Compra registrada depois");
    await dialog.getByRole("button", { name: "Reabrir safra" }).click();
    await expect(page.getByText("Este fechamento foi reaberto")).toBeVisible();

    await page.getByRole("link", { name: "Soja 2025/26" }).filter({ visible: true }).click();
    await expect(page.getByText("Esta safra já foi fechada e reaberta antes.")).toBeVisible();
    await expectTouchTarget(page, page.getByRole("link", { name: "Ver o histórico de fechamentos" }));
    await expectTouchTarget(page, page.getByRole("link", { name: "Fechar safra" }));
    await expectAccessible(page);
  });
});

test.describe("Fechar safra", () => {
  test("leaves a load out, confirms, and closes the harvest", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await open(
      page,
      `/comercial/fechamentos-de-safra/novo?safra=${POSITION_HARVEST_ID}`,
      finance({
        "GET /harvest-closings/preview": () => ({ status: 200, body: { data: aPreview() } }),
        "GET /harvest-closings/*": () => ({ status: 200, body: { data: aClosing() } }),
        "GET /harvest-closings": () => ({ status: 200, body: pageOf([]) }),
        "POST /harvest-closings": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: aClosing() } };
        },
      }),
    );

    await expect(page.getByRole("heading", { level: 1, name: "Fechar safra Soja 2025/26" })).toBeVisible();
    await expectAccessible(page);
    await page.getByRole("checkbox", { name: "Incluir o ticket 1202" }).click();
    await page.getByRole("button", { name: "Fechar safra" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Fechar a safra Soja 2025/26?" });
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Fechar safra" }).click();

    await expect(page).toHaveURL(new RegExp(`/comercial/fechamentos-de-safra/${CLOSING_ID}$`));
    await expect(page.getByText("Safra fechada.")).toBeVisible();
    expect(body).toMatchObject({ harvest_id: POSITION_HARVEST_ID, products: [{ excluded_ticket_ids: [TICKET_1202] }] });
  });

  test("gives the unpriced link a 44 px target on a phone", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      `/comercial/fechamentos-de-safra/novo?safra=${POSITION_HARVEST_ID}`,
      finance({
        "GET /harvest-closings/preview": () => ({
          status: 200,
          body: { data: aPreview({ partial: true, products: [aPreviewProduct({ sold_unpriced: 50 * SACK })] }) },
        }),
        "GET /harvest-closings": () => ({ status: 200, body: pageOf([]) }),
      }),
    );

    await expectTouchTarget(page, page.getByRole("link", { name: /Ver vendas sem preço/ }).first());
    await expectAccessible(page);
  });
});

test.describe("Fechamento da safra", () => {
  test("lets the owner reopen the harvest with a reason", { tag: "@visual" }, async ({ page }) => {
    let current = aClosing();
    let body: unknown = null;
    await open(
      page,
      `/comercial/fechamentos-de-safra/${CLOSING_ID}`,
      finance({
        "POST /harvest-closings/*/reopen": (request) => {
          body = request.postDataJSON();
          current = reopened;
          return { status: 200, body: { data: current } };
        },
        "GET /harvest-closings/*": () => ({ status: 200, body: { data: current } }),
        "GET /harvest-closings": () => ({ status: 200, body: pageOf([current]) }),
      }),
    );

    await expectAccessible(page);
    await page.getByRole("button", { name: "Mais ações do fechamento" }).click();
    await page.getByRole("menuitem", { name: "Reabrir safra" }).click();
    const dialog = page.getByRole("dialog", { name: "Reabrir a safra Soja 2025/26?" });
    await expect(dialog.getByRole("textbox", { name: "Motivo da reabertura" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("textbox", { name: "Motivo da reabertura" }).fill("Compra registrada depois");
    await dialog.getByRole("button", { name: "Reabrir safra" }).click();

    await expect(dialog).toBeHidden();
    await expect(page.getByText("Safra reaberta.")).toBeVisible();
    await expect(page.getByText("Este fechamento foi reaberto")).toBeVisible();
    await expect(page.getByRole("link", { name: "Fechar safra de novo" })).toBeVisible();
    expect(body).toEqual({ reason: "Compra registrada depois" });
  });

  test("links the closing in force from a reopened one, with a 44 px target on a phone", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      `/comercial/fechamentos-de-safra/${CLOSING_ID}`,
      finance({
        "GET /harvest-closings/*": () => ({ status: 200, body: { data: reopened } }),
        "GET /harvest-closings": () => ({ status: 200, body: pageOf([inForce, reopened]) }),
      }),
    );

    await expect(page.getByText("Esta safra já tem outro fechamento em vigor.")).toBeVisible();
    await expectTouchTarget(page, page.getByRole("link", { name: "Ver o fechamento em vigor" }));
    await expectAccessible(page);
  });
});
