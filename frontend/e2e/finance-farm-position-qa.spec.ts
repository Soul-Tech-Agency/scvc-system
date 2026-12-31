import { expect, test, type Page } from "@playwright/test";

import type { components } from "@/lib/api/schema";
import { aCompany, aHarvest, errorBody, pageOf } from "@/test/factories";
import { aContract, sacks } from "@/features/finance/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

type Report = components["schemas"]["HarvestComparisonData"];
type BalanceLine = components["schemas"]["GrainMerchantBalanceData"];

const HARVEST = "01960000-0000-7000-8000-0000000000f1";

function farmWith(...permissions: string[]) {
  return aCompany({
    id: "fp-farm",
    name: "Fazenda Santa Luzia",
    kind: "farm",
    document: "52998224725",
    membership: { member_id: "m-fp", role: "restricted", permissions, effective_permissions: permissions },
  });
}

function aRow(planting: string, hundredths: number): Report["rows"][number] {
  return {
    field_id: `f-${planting}`,
    field_name: "Talhão A",
    planting_id: planting,
    property_name: "Paraúna",
    cost_per_alqueire_mineiro: null,
    cost_per_alqueire_paulista: null,
    cost_per_hectare: null,
    cost_per_sack: null,
    final_grams: 0,
    net_grams: 0,
    planted_area_m2: 1_000_000,
    sacks: hundredths,
    sacks_per_alqueire_mineiro: null,
    sacks_per_alqueire_paulista: null,
    sacks_per_hectare: null,
    total: 0,
  };
}

function report(rows: Report["rows"]): Report {
  return {
    crop: "soybean",
    harvest_id: HARVEST,
    harvest_name: "Soja 2025/26",
    interest_total: 0,
    rows,
    season: null,
    applications_total: 0,
    general_expenses: 0,
    payroll_hidden: false,
    used_outside_fields: 0,
    totals: { ...aRow("t", 0) },
  } as Report;
}

const AC9_REPORT = report([aRow("p1", 700_000), aRow("p2", 500_000)]);
const AC9_CONTRACTS = [
  aContract({ id: "c4", kind: "sale", number: "004/2026", partner_name: "Empresa B", quantity: sacks(5000), pricing: "fixed", fixed: 0 }),
  aContract({ id: "c5", kind: "sale", number: "005/2026", partner_name: "Empresa C", quantity: sacks(3000), pricing: "to_be_fixed", fixed: sacks(1000) }),
];
const DELIVERED_CONTRACTS = [
  aContract({ id: "c4", kind: "sale", number: "004/2026", partner_name: "Empresa B", quantity: sacks(5000), delivered: sacks(2000) }),
  aContract({ id: "c5", kind: "sale", number: "005/2026", partner_name: "Empresa C", quantity: sacks(3000), delivered: sacks(2500), status: "closed", closed_at: "2026-04-02T13:00:00Z" }),
];
const LONG_NAME = "Cooperativa Agropecuária dos Produtores Rurais de Marília e Região Ltda";

function handlers(
  company: ReturnType<typeof farmWith>,
  { rep = AC9_REPORT, contracts = AC9_CONTRACTS, extra = {} }: { rep?: Report; contracts?: typeof AC9_CONTRACTS; extra?: Handlers } = {},
): Handlers {
  return {
    ...signedIn({ companies: [company] }),
    "GET /harvests": () => ({ status: 200, body: pageOf([aHarvest()]) }),
    "GET /farming/reports/harvest": () => ({ status: 200, body: { data: rep } }),
    "GET /contracts": () => ({
      status: 200,
      body: { data: contracts, meta: { page: 1, per_page: 100, total: contracts.length } },
    }),
    ...extra,
  };
}

async function open(page: Page, company: ReturnType<typeof farmWith>, h: Handlers, path = `/comercial/posicao-da-safra?safra=${HARVEST}`) {
  await storeActiveCompany(page, company.id);
  const calls = await mockApi(page, h);
  await page.goto(path);
  await waitForHydration(page);
  return calls;
}

async function expectAccessibleAndInside(page: Page) {
  await page.mouse.move(0, 0);
  const overflow = await horizontalOverflow(page);
  expect(overflow, "horizontal overflow in px").toBeLessThanOrEqual(0);
  expect(await wcagViolations(page)).toEqual([]);
}

const ALL = ["field_cost:read", "contract:read", "harvest:read"];

test.describe("Posição da safra da fazenda (#58 slice 2)", () => {
  test("shows produced, sold, fixed and to sell, and the safra's contracts, with no merchant content (AC-9)", { tag: "@visual" }, async ({ page }) => {
    const company = farmWith(...ALL);
    await open(page, company, handlers(company));
    await expect(page.getByRole("heading", { level: 1, name: "Posição da safra" })).toBeVisible();
    const figure = (name: string) => page.getByRole("group", { name, exact: true });
    await expect(figure("Produzido")).toContainText(/12\.000,00\s*sc/);
    await expect(figure("Vendido em contrato")).toContainText(/8\.000,00\s*sc/);
    await expect(figure("Vendido em contrato")).toContainText("2 contratos");
    await expect(figure("Fixado")).toContainText(/6\.000,00\s*sc/);
    await expect(figure("A vender")).toContainText(/4\.000,00\s*sc/);
    await expect(page.getByText(/Vendido acima do produzido/)).toHaveCount(0);
    for (const merchantOnly of ["Fechar safra", "Sobra técnica", "Margem", "Preço médio"]) {
      await expect(page.getByText(merchantOnly)).toHaveCount(0);
    }
    await expect(page.getByRole("link", { name: "Ver contratos" })).toHaveAttribute("href", new RegExp(`/comercial/contratos\\?safra=${HARVEST}`));
    await expectAccessibleAndInside(page);
  });

  for (const width of [null, 1024, 1440]) {
    test(`tells delivered from to deliver, with the closed rest apart, at ${width ?? "the project's"} width (#114)`, { tag: "@visual" }, async ({ page }, testInfo) => {
      test.skip(width !== null && !testInfo.project.name.startsWith("desktop"), "Extra desktop widths only");
      if (width !== null) await page.setViewportSize({ width, height: 900 });
      const company = farmWith(...ALL);
      await open(page, company, handlers(company, { contracts: DELIVERED_CONTRACTS }));
      const figure = (name: string) => page.getByRole("group", { name, exact: true });
      await expect(figure("Entregue")).toContainText(/4\.500,00\s*sc/);
      await expect(figure("A entregar")).toContainText(/3\.000,00\s*sc/);
      await expect(figure("Vendido em contrato")).toContainText(/8\.000,00\s*sc/);
      await expect(figure("A vender")).toContainText(/4\.000,00\s*sc/);
      await expect(page.getByText("Encerrado sem entregar: 500,00 sacas")).toBeVisible();
      await expect(page.getByText(/^Cargas que saíram direto da cerealista/)).toBeVisible();
      const wide = (page.viewportSize()?.width ?? 1280) >= 1024;
      const contracts = page.getByRole(wide ? "table" : "list", { name: "Contratos de venda desta safra" });
      const closed = contracts.getByRole(wide ? "row" : "listitem").filter({ hasText: "005/2026" });
      await expect(closed).toContainText("Encerrado");
      await expect(closed).toContainText(/2\.500,00\s*sc/);
      await expect(closed).toContainText("—");
      await expectAccessibleAndInside(page);
    });
  }

  test("shows the excess above the table and zero to sell (AC-10)", { tag: "@visual" }, async ({ page }) => {
    const company = farmWith(...ALL);
    await open(page, company, handlers(company, { rep: report([aRow("p1", 300_000)]) }));
    await expect(page.getByRole("group", { name: "A vender", exact: true })).toContainText(/0,00\s*sc|0\s*sc/);
    const alert = page.getByRole("status").filter({ hasText: "Vendido acima do produzido: 5.000,00 sacas" });
    await expect(alert).toBeVisible();
    const alertBox = await alert.boundingBox();
    const tableBox = await page.getByRole("table", { name: "Contratos de venda desta safra" }).or(page.getByRole("list", { name: "Contratos de venda desta safra" })).and(page.locator(":visible")).boundingBox();
    expect(alertBox && tableBox && alertBox.y < tableBox.y, "the alert sits above the table").toBe(true);
    await expectAccessibleAndInside(page);
  });

  test("keeps contracts and says the production is unavailable without field_cost:read (AC-11)", { tag: "@visual" }, async ({ page }) => {
    const company = farmWith("contract:read", "harvest:read");
    await open(page, company, handlers(company));
    await expect(page.getByRole("group", { name: "Produzido", exact: true })).toContainText("Você não tem permissão para ver a produção.");
    await expect(page.getByRole("group", { name: "A vender", exact: true })).toHaveCount(0);
    await expect(page.getByRole("group", { name: "Vendido em contrato", exact: true })).toContainText(/8\.000,00\s*sc/);
    await expect(page.getByRole("link", { name: "Empresa B" })).toBeVisible();
    await expectAccessibleAndInside(page);
  });

  test("keeps the production and says the contracts are unavailable without contract:read (AC-11)", { tag: "@visual" }, async ({ page }) => {
    const company = farmWith("field_cost:read", "harvest:read");
    await open(page, company, handlers(company));
    await expect(page.getByRole("group", { name: "Vendido em contrato", exact: true })).toContainText("Você não tem permissão para ver os contratos.");
    await expect(page.getByRole("group", { name: "Produzido", exact: true })).toContainText(/12\.000,00\s*sc/);
    await expect(page.getByRole("group", { name: "A vender", exact: true })).toHaveCount(0);
    await expect(page.getByRole("table", { name: "Contratos de venda desta safra" })).toHaveCount(0);
    await expectAccessibleAndInside(page);
  });

  test("says there is no permission to see the safras, with no endless skeleton (without harvest:read, no ?safra)", { tag: "@visual" }, async ({ page }) => {
    const company = farmWith("field_cost:read", "contract:read");
    await open(page, company, handlers(company), "/comercial/posicao-da-safra");
    await expect(page.getByText("Você não tem permissão para ver as safras.")).toBeVisible();
    await expectAccessibleAndInside(page);
  });

  test("hides the menu entry and forbids the address with neither permission (AC-11)", async ({ page }) => {
    const company = farmWith("harvest:read", "partner:read");
    await open(page, company, handlers(company));
    if ((page.viewportSize()?.width ?? 1280) < 768) {
      await page.getByRole("button", { name: "Abrir ou fechar o menu" }).click();
    }
    await expect(page.getByRole("navigation", { name: "Menu principal" })).toBeVisible();
    await expect(page.getByRole("navigation", { name: "Menu principal" }).getByRole("link", { name: "Posição da safra" })).toHaveCount(0);
    await expect(page.getByRole("heading", { level: 1, name: "Posição da safra" })).toHaveCount(0);
  });

  test("shows the menu entry with only one of the two permissions (AC-11)", async ({ page }) => {
    const company = farmWith("contract:read");
    await open(page, company, handlers(company));
    if ((page.viewportSize()?.width ?? 1280) < 768) {
      await page.getByRole("button", { name: "Abrir ou fechar o menu" }).click();
    }
    await expect(page.getByRole("navigation", { name: "Menu principal" }).getByRole("link", { name: "Posição da safra" })).toBeVisible();
  });

  test("fails one block, keeps the other, and retries only the failed one", async ({ page }) => {
    const company = farmWith(...ALL);
    let reportCalls = 0;
    await open(
      page,
      company,
      handlers(company, {
        extra: {
          "GET /farming/reports/harvest": () => {
            reportCalls += 1;
            return reportCalls === 1
              ? { status: 409, body: errorBody("conflict", "Não foi possível agora.") }
              : { status: 200, body: { data: AC9_REPORT } };
          },
        },
      }),
    );
    await expect(page.getByText("Não foi possível carregar a produção.")).toBeVisible();
    await expect(page.getByRole("group", { name: "Vendido em contrato", exact: true })).toContainText(/8\.000,00\s*sc/);
    await page.getByRole("button", { name: "Tentar de novo" }).click();
    await expect(page.getByRole("group", { name: "Produzido", exact: true })).toContainText(/12\.000,00\s*sc/);
    await expect(page.getByText("Não foi possível carregar a produção.")).toHaveCount(0);
  });

  test("shows the empty state when the safra has no sale contract", { tag: "@visual" }, async ({ page }) => {
    const company = farmWith(...ALL, "contract:create");
    await open(page, company, handlers(company, { contracts: [] }));
    await expect(page.getByText("Nenhum contrato de venda nesta safra.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Novo contrato" })).toHaveAttribute("href", /\/comercial\/contratos\/novo/);
    await expect(page.getByRole("group", { name: "A vender", exact: true })).toContainText(/12\.000,00\s*sc/);
    await expectAccessibleAndInside(page);
  });

  test("keeps long buyer names and an unnumbered contract inside the screen", { tag: "@visual" }, async ({ page }) => {
    const company = farmWith(...ALL);
    const contracts = [
      aContract({ id: "c7", kind: "sale", number: null, partner_name: LONG_NAME, quantity: sacks(1234.56), pricing: "fixed", fixed: 0 }),
      aContract({ id: "c8", kind: "sale", number: "008/2026", partner_name: null, quantity: sacks(10), pricing: "to_be_fixed", fixed: 0 }),
    ];
    await open(page, company, handlers(company, { contracts }));
    await expect(page.getByText("sem número").filter({ visible: true }).first()).toBeVisible();
    await expect(page.getByText("Parceiro removido").filter({ visible: true }).first()).toBeVisible();
    await expectAccessibleAndInside(page);
  });

  for (const { width, sidebar } of [
    { width: 1024, sidebar: { state: "expanded", px: "256px" } },
    { width: 768, sidebar: { state: "collapsed", px: "48px" } },
    { width: 360, sidebar: null },
  ]) {
    test(`shows a long buyer name and 1.000.000 sc whole at ${width} px (#114)`, async ({ page }, testInfo) => {
      test.skip(testInfo.project.name !== "desktop", "Sets its own widths");
      await page.setViewportSize({ width, height: 900 });
      const company = farmWith(...ALL);
      const million = sacks(1_000_000);
      const contracts = [
        aContract({ id: "c4", kind: "sale", number: "004/2026", partner_name: LONG_NAME, quantity: million }),
        aContract({ id: "c5", kind: "sale", number: "005/2026", partner_name: LONG_NAME, quantity: million, delivered: sacks(400_000), pricing: "to_be_fixed", fixed: million, status: "closed", closed_at: "2026-04-02T13:00:00Z" }),
      ];
      await open(page, company, handlers(company, { rep: report([aRow("p1", 300_000_000)]), contracts }));
      if (sidebar) {
        await expect(page.locator(`[data-slot="sidebar"][data-state="${sidebar.state}"]`)).toHaveCount(1);
        await expect(page.locator('[data-slot="sidebar-gap"]')).toHaveCSS("width", sidebar.px);
      }
      await expect(page.getByRole("group", { name: "A vender", exact: true })).toContainText(/1\.000\.000,00\s*sc/);
      await expect(page.getByText("Encerrado sem entregar: 600.000,00 sacas")).toBeVisible();
      const shown = page.getByRole(width >= 1024 ? "table" : "list", { name: "Contratos de venda desta safra" });
      await expect(shown).toBeVisible();
      await expect(shown.getByRole("link", { name: LONG_NAME, exact: true })).toHaveCount(2);
      expect(await horizontalOverflow(page), "horizontal overflow in px").toBeLessThanOrEqual(0);

      const seen = await page.getByRole("main").evaluate((main) => {
        const visible = [...main.querySelectorAll<HTMLElement>("*")].filter(
          (element) => element.getClientRects().length > 0 && element.getBoundingClientRect().width > 1,
        );
        const textOf = (element: Element) => (element.textContent ?? "").replace(/\s+/g, " ").trim();
        const isCut = (element: HTMLElement) => {
          const style = getComputedStyle(element);
          const tooWide = style.overflowX !== "visible" && element.scrollWidth > element.clientWidth + 1;
          const tooTall = style.overflowY !== "visible" && element.scrollHeight > element.clientHeight + 1;
          if (element.clientWidth <= 1 || !(tooWide || tooTall)) return false;
          const named = element.closest("[title], [aria-label]");
          const full = `${named?.getAttribute("title") ?? ""} ${named?.getAttribute("aria-label") ?? ""}`;
          return !full.includes(textOf(element));
        };
        const leaves = (element: Element, box: Element | null) => {
          const inner = element.getBoundingClientRect();
          const outer = box?.getBoundingClientRect();
          return !outer || inner.left < outer.left - 1 || inner.right > outer.right + 1;
        };
        const isBroken = (element: Element) => {
          const range = document.createRange();
          range.selectNodeContents(element);
          const rects = [...range.getClientRects()];
          const tops = rects.map((rect) => rect.top);
          return Math.max(...tops) - Math.min(...tops) > (rects[0]?.height ?? 0) / 2;
        };
        const numbers = visible.filter((element) => element.matches("span.tabular-nums") && /^[\d.,]+ sc$/.test(textOf(element)));
        const buyers = visible.filter((element) => element.matches("table a, ul a"));
        const blocks = visible.filter((element) => element.matches("table, ul"));
        return {
          numbers: numbers.length,
          cut: visible.filter(isCut).map(textOf),
          broken: numbers.filter(isBroken).map(textOf),
          outside: [
            ...[...numbers, ...buyers].filter((element) => leaves(element, element.closest('td, li, [role="group"]'))),
            ...blocks.filter((element) => leaves(element, element.closest("section"))),
          ].map(textOf),
        };
      });
      expect(seen.numbers, "six cards and seven contract quantities").toBeGreaterThanOrEqual(13);
      expect({ cut: seen.cut, broken: seen.broken, outside: seen.outside }).toEqual({ cut: [], broken: [], outside: [] });
    });
  }

  test("shows the balance at each linked cerealista inside the screen, in the light and dark themes (#61)", { tag: "@visual" }, async ({ page }) => {
    const company = farmWith(...ALL, "stock_balance:read");
    const harvest = (name: string, quantity: number) => ({ name, starts_on: "2025-09-01", ends_on: "2026-08-31", quantity });
    const lines: BalanceLine[] = [
      {
        link_id: "l1",
        grain_merchant: { id: "g1", name: LONG_NAME },
        status: "ok",
        quantity: sacks(1_000_000),
        harvests: [harvest("Soja 25/26", sacks(600_000)), harvest("Soja 25/26 tardia", sacks(400_000))],
      },
      {
        link_id: "l2",
        grain_merchant: { id: "g2", name: "Armazém Dois" },
        status: "ok",
        quantity: sacks(-120),
        harvests: [harvest("Soja 25/26", sacks(-120))],
      },
      { link_id: "l3", grain_merchant: { id: "g3", name: "Armazém Três" }, status: "forbidden", quantity: null, harvests: [] },
    ];
    await open(
      page,
      company,
      handlers(company, {
        extra: {
          "GET /stock-balances/at-grain-merchants": () => ({ status: 200, body: { data: { lines, quantity: sacks(999_880) } } }),
        },
      }),
    );
    const block = page.getByRole("region", { name: "Saldo na cerealista" });
    await expect(block).toContainText(LONG_NAME);
    await expect(block).toContainText(/1\.000\.000,00\s*sc/);
    await expect(block).toContainText("Saldo abaixo de zero");
    await expect(block).toContainText("Total parcial");
    for (const colorScheme of ["light", "dark"] as const) {
      await page.emulateMedia({ colorScheme });
      await expectAccessibleAndInside(page);
    }
  });

  test("can be driven from the keyboard: refresh then the contracts link", async ({ page }) => {
    const company = farmWith(...ALL);
    await open(page, company, handlers(company));
    const refresh = page.getByRole("button", { name: "Atualizar" });
    await refresh.focus();
    await expect(refresh).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("status").filter({ hasText: "Posição da safra atualizada." })).toBeAttached();
    const link = page.getByRole("link", { name: "Ver contratos" });
    await link.focus();
    await expect(link).toBeFocused();
  });
});
