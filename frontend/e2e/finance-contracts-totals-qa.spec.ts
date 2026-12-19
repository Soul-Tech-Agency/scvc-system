import { expect, test, type Page } from "@playwright/test";

import {
  aFigure,
  aSide,
  aTotalsGroup,
  aTotalsProduct,
} from "@/features/finance/test/contracts-totals";
import { HARVEST_ID, aContract } from "@/features/finance/test/factories";
import { aHarvest, aProduct, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { farm, horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";
import { openTotals } from "./support/totals";

const SACK = 60_000;
const product = aProduct({ name: "Soja" });
const harvest = aHarvest({ id: HARVEST_ID, name: "Soja 2025/26" });
const farmOwner = { ...farm, membership: owner.membership };

type Answer = { status?: number; kind?: string; groups?: ReturnType<typeof aTotalsGroup>[] };
let queries: URLSearchParams[] = [];

async function open(page: Page, path: string, answer: (query: URLSearchParams) => Answer, company = owner) {
  queries = [];
  await storeActiveCompany(page, company.id);
  await mockApi(page, {
    ...signedIn({ companies: [owner, farmOwner] }),
    "GET /products": () => ({ status: 200, body: pageOf([product]) }),
    "GET /products/*": () => ({ status: 200, body: { data: product } }),
    "GET /harvests": () => ({ status: 200, body: pageOf([harvest]) }),
    "GET /harvests/*": () => ({ status: 200, body: { data: harvest } }),
    "GET /contracts": (request) => {
      const query = new URL(request.url()).searchParams;
      return { status: 200, body: pageOf(query.get("per_page") === "1" ? [] : [aContract({ number: "004/2026" })], 20) };
    },
    "GET /finance/reports/contracts-totals": (request) => {
      const query = new URL(request.url()).searchParams;
      queries.push(query);
      const result = answer(query);
      if (result.status && result.status !== 200) {
        return {
          status: result.status,
          body: { error: { code: "internal", message: "Falhou no servidor.", field: null } },
        };
      }
      return {
        status: 200,
        body: { company_kind: result.kind ?? "grain_merchant", groups: result.groups ?? [aTotalsGroup()] },
      };
    },
  });
  await page.goto(path);
  await openTotals(page);
  await waitForHydration(page);
}

const isPhone = (page: Page) => (page.viewportSize()?.width ?? 1280) < 768;

async function clean(page: Page) {
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  await waitForAnimations(page);
  expect(await wcagViolations(page)).toEqual([]);
}

const byStatus = (query: URLSearchParams): Answer => {
  const status = query.get("status");
  const base = aTotalsProduct();
  if (status === "open") {
    return { groups: [aTotalsGroup({ products: [{ ...base, closed: { sale: null, purchase: null } }] })] };
  }
  if (status === "closed") {
    return {
      groups: [
        aTotalsGroup({
          products: [
            {
              ...base,
              open: { sale: null, purchase: null },
              situation: null,
              situation_unavailable: "closed_only",
            },
          ],
        }),
      ],
    };
  }
  return { groups: [aTotalsGroup()] };
};

test.describe("Contracts totals (QA)", () => {
  test("AC-17: Abertos has the sections line and no Encerrados; Todos shows Encerrados and no line", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/comercial/contratos", byStatus);
    const block = page.getByRole("region", { name: "Soja, Soja 2025/26" });
    await expect(block.getByText(/Os contratos encerrados aparecem em/)).toBeVisible();
    await expect(block.getByRole("heading", { name: "Encerrados" })).toHaveCount(0);
    await clean(page);

    await page.goto("/comercial/contratos?situacao=todos");
    await openTotals(page);
    await waitForHydration(page);
    await expect(block.getByRole("heading", { name: "Encerrados" })).toBeVisible();
    await expect(block.getByText(/Os contratos encerrados aparecem em/)).toHaveCount(0);
    await expect(block.getByText("R$ 91.200,00")).toBeVisible();
  });

  test("AC-17: Encerrados draws only the closed lines, no table and no situation, with its note", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/comercial/contratos?situacao=closed", byStatus);
    const block = page.getByRole("region", { name: "Soja, Soja 2025/26" });
    await expect(block.getByRole("heading", { name: "Encerrados" })).toBeVisible();
    await expect(block.getByText("Situação indisponível: o filtro mostra só contratos encerrados.")).toBeVisible();
    await expect(block.getByRole("table")).toHaveCount(0);
    await expect(block.getByText(/Mais venda|Mais compra/)).toHaveCount(0);
    expect(queries.at(-1)?.get("status")).toBe("closed");
    await clean(page);
  });

  test("AC-8: Tipo = Venda sends kind=sale, draws the Venda row only and the kind note", { tag: "@visual" }, async ({ page }) => {
    const sale = aSide(aFigure(4500, 490_800_00, 400), aFigure(3000, 310_800_00, 400));
    await open(page, "/comercial/contratos?tipo=sale", () => ({
      groups: [
        aTotalsGroup({
          products: [
            aTotalsProduct({
              open: { sale, purchase: null },
              closed: { sale: aFigure(0, 0), purchase: null },
              situation: null,
              situation_unavailable: "kind_filter",
            }),
          ],
        }),
      ],
    }));
    const block = page.getByRole("region", { name: "Soja, Soja 2025/26" });
    await expect(block.getByText("Situação indisponível com o filtro de tipo")).toBeVisible();
    await expect(block.getByText(/Mais venda|Mais compra/)).toHaveCount(0);
    expect(queries.at(-1)?.get("kind")).toBe("sale");
    expect(queries.at(-1)?.get("page")).toBeNull();
    await clean(page);
  });

  test("AC-14: farm draws the sale side only, with the farm wording, no purchase and no situation", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      "/comercial/contratos",
      () => ({
        kind: "farm",
        groups: [
          aTotalsGroup({
            products: [
              aTotalsProduct({
                open: { sale: aSide(aFigure(4500, 490_800_00, 400), aFigure(3000, 310_800_00, 400)), purchase: null },
                closed: { sale: aFigure(0, 0), purchase: null },
                situation: null,
                situation_unavailable: "farm",
              }),
            ],
          }),
        ],
      }),
      farmOwner,
    );
    const panel = page.getByRole("region", { name: "Totais dos contratos" });
    await expect(panel.getByText("Soma dos contratos de venda do filtro. A posição da safra mostra o que falta vender.")).toBeVisible();
    await expect(panel.getByText(/Compra|Mais venda|Mais compra|Situação indisponível/)).toHaveCount(0);
    expect(queries.at(-1)?.get("kind")).toBe("sale");
    await clean(page);
  });

  test("AC-5: a value the server could not fit reads 'Valor muito grande'", { tag: "@visual" }, async ({ page }) => {
    const base = aTotalsProduct();
    await open(page, "/comercial/contratos", () => ({
      groups: [
        aTotalsGroup({
          products: [
            {
              ...base,
              open: {
                sale: aSide({ ...aFigure(4500, null, 0) }, aFigure(3000, 1, 0)),
                purchase: aSide(aFigure(3500, 1, 0), aFigure(2500, 1, 0)),
              },
            },
          ],
        }),
      ],
    }));
    const block = page.getByRole("region", { name: "Soja, Soja 2025/26" });
    await expect(block.getByText("Valor muito grande").filter({ visible: true }).first()).toBeVisible();
    await clean(page);
  });

  test("AC-13: no contract in the filter is never an error", async ({ page }) => {
    await open(page, "/comercial/contratos?numero=zzz", () => ({ groups: [] }));
    await expect(page.getByRole("heading", { level: 2, name: "Totais dos contratos" })).toBeVisible();
    await expect(page.getByText("Nenhum contrato", { exact: true })).toBeVisible();
    await expect(page.getByText("Venda 0,00 sc · Compra 0,00 sc")).toBeVisible();
    await expect(page.getByRole("region", { name: "Totais dos contratos" }).getByRole("alert")).toHaveCount(0);
  });

  test("error inside the block, the list keeps working, retry recovers and focus stays on the button", { tag: "@visual" }, async ({ page }) => {
    let fail = true;
    await open(page, "/comercial/contratos", () => (fail ? { status: 500 } : {}));
    const retry = page.getByRole("button", { name: "Tentar de novo" });
    await expect(retry).toBeVisible();
    await expect(page.getByText("004/2026").first()).toBeVisible();
    await retry.focus();
    fail = false;
    await page.keyboard.press("Enter");
    const show = page.getByRole("button", { name: "Ver totais dos contratos" });
    await expect(show).toBeFocused();
    await show.click();
    await expect(page.getByRole("region", { name: "Soja, Soja 2025/26" })).toBeVisible();
    await clean(page);
  });

  test("keyboard: the older safra is reachable by Tab and toggles with Enter and Space", { tag: "@visual" }, async ({ page }) => {
    const older = aTotalsGroup({
      harvest_id: "00000000-0000-4000-8000-0000000000b2",
      harvest_name: "Milho 2024/25",
      products: [aTotalsProduct({ product_name: "Milho" })],
    });
    await open(page, "/comercial/contratos", () => ({ groups: [aTotalsGroup(), older] }));
    const trigger = page.getByRole("button", { name: /Milho 2024\/25/ });
    await trigger.focus();
    await expect(trigger).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(trigger).toHaveAttribute("aria-expanded", "true");
    await expect(trigger).toBeFocused();
    await page.keyboard.press("Space");
    await expect(trigger).toHaveAttribute("aria-expanded", "false");
    await expect(trigger).toBeFocused();
    await clean(page);
  });

  test("home card: open only, skips zero products, 6-row cap, per-row links, axe", { tag: "@visual" }, async ({ page }) => {
    const names = ["Arroz", "Feijão", "Milho", "Soja", "Sorgo", "Trigo", "Cevada"];
    const products = names.map((name, index) =>
      aTotalsProduct({ product_id: `00000000-0000-4000-8000-00000000020${index}`, product_name: name }),
    );
    products.splice(
      2,
      0,
      aTotalsProduct({
        product_id: "00000000-0000-4000-8000-0000000003ff",
        product_name: "Zerado",
        open: { sale: aSide(aFigure(0, 0)), purchase: aSide(aFigure(0, 0)) },
      }),
    );
    await open(page, "/", () => ({ groups: [aTotalsGroup({ products })] }));
    const card = page.getByRole("region", { name: "Contratos: compra e venda" });
    await expect(card).toBeVisible();
    await expect(card.getByRole("listitem")).toHaveCount(6);
    await expect(card.getByText("Zerado")).toHaveCount(0);
    await expect(card.getByText("Mostrando as 6 safras e produtos mais recentes.")).toBeVisible();
    await expect(card.getByText(/R\$|parcial/)).toHaveCount(0);
    expect(queries.at(-1)?.get("status")).toBe("open");
    const links = card.getByRole("link", { name: /^Ver contratos de / });
    await expect(links).toHaveCount(6);
    await expect(links.first()).toHaveAttribute("href", /\/comercial\/contratos\?safra=[^&]+&produto=[^&]+/);
    await expect(card.getByRole("link", { name: "Ver todos os contratos" })).toHaveAttribute("href", "/comercial/contratos");
    if (isPhone(page)) {
      const box = await links.first().boundingBox();
      expect(box?.height ?? 0).toBeGreaterThanOrEqual(43.99);
    }
    await clean(page);
  });

  test("home card: nothing open says so, with the way to the list", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/", () => ({ groups: [] }));
    const card = page.getByRole("region", { name: "Contratos: compra e venda" });
    await expect(card.getByText("Nenhum contrato aberto.")).toBeVisible();
    await expect(card.getByRole("link", { name: "Ver contratos" })).toBeVisible();
    await clean(page);
  });

  test("home card: farm shows sale wording only", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      "/",
      () => ({
        kind: "farm",
        groups: [
          aTotalsGroup({
            products: [
              aTotalsProduct({
                open: { sale: aSide(aFigure(10, 1_000_00), aFigure(5, 500_00)), purchase: null },
                situation: null,
                situation_unavailable: "farm",
                closed: { sale: null, purchase: null },
              }),
            ],
          }),
        ],
      }),
      farmOwner,
    );
    const card = page.getByRole("region", { name: "Contratos de venda" });
    await expect(card.getByText("A entregar nas vendas")).toBeVisible();
    await expect(card.getByText(/A receber|Mais venda|Mais compra/)).toHaveCount(0);
    await clean(page);
  });

  test("a to-move unit check: sacks are shown with 2 places", async ({ page }) => {
    await open(page, "/comercial/contratos", () => ({
      groups: [
        aTotalsGroup({
          products: [
            aTotalsProduct({
              situation: {
                contracted: { direction: "sale_over", difference: 1000 * SACK },
                to_move: { direction: "sale_over", difference: 500 * SACK },
              },
            }),
          ],
        }),
      ],
    }));
    const block = page.getByRole("region", { name: "Soja, Soja 2025/26" });
    await expect(block.getByText("1.000,00 sc").filter({ visible: true }).first()).toBeVisible();
    await expect(block.getByText("faltam 500,00 sc").filter({ visible: true }).first()).toBeVisible();
  });
});
