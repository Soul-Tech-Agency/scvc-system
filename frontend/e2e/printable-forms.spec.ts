import { expect, test, type Page } from "@playwright/test";

import { CONTRACT_ID as PURCHASE_CONTRACT_ID, aContract, aContractByValue } from "@/features/finance/test/factories";
import {
  CATALOG,
  CONTRACT_ID,
  ISSUED_ID,
  LIMITS,
  SVG_PAGE,
  TEMPLATE_ID,
  aPublishedTemplate,
  aSummary,
  aTemplate,
  anIssuedForm,
  anIssuedRow,
} from "@/features/printable_forms/test/factories";
import { aCompany, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const merchant = aCompany({ id: "g1", name: "Cerealista Dona", kind: "grain_merchant" });

const issuedWire = { ...anIssuedForm(), issued_by: "01960000-0000-7000-8000-0000000000a1", document_values: anIssuedForm().document_values };
const rowWire = { ...anIssuedRow(), issued_by: "01960000-0000-7000-8000-0000000000a1", page_count: 3 };

function forms(): Handlers {
  return {
    ...signedIn({ companies: [merchant] }),
    "GET /printable-forms/limits": () => ({ status: 200, body: { data: LIMITS } }),
    "GET /printable-forms/document-catalog": () => ({ status: 200, body: { data: CATALOG } }),
    "GET /printable-forms/templates": () => ({ status: 200, body: pageOf([aSummary({ has_draft: true, published_version: 1 })], 20) }),
    "GET /printable-forms/templates/*": (_, [id]) => ({
      status: 200,
      body: { data: id === TEMPLATE_ID ? aTemplate({ published_version: 1, published: aPublishedTemplate().published }) : aPublishedTemplate() },
    }),
    "GET /printable-forms/templates/*/contracts": () => ({ status: 200, body: pageOf([], 20) }),
    "POST /printable-forms/templates/document-preview": () => ({
      status: 200,
      body: { data: { pages: [SVG_PAGE], page_count: 1, too_long: false, details: [] } },
    }),
    "PUT /printable-forms/templates/*/draft": () => ({ status: 200, body: { data: aTemplate() } }),
    "POST /printable-forms/templates/*/issue-preview": () => ({
      status: 200,
      body: {
        data: { template_version: 1, pages: [SVG_PAGE], page_count: 1, too_long: false, record_label: "Contrato 004/2026 · João da Silva", missing: [], invalid: [] },
      },
    }),
    "GET /printable-forms/issued": () => ({ status: 200, body: pageOf([rowWire], 20) }),
    "GET /printable-forms/issued/*": () => ({ status: 200, body: { data: issuedWire } }),
  };
}

async function enter(page: Page, path: string, extra: Handlers = {}) {
  await storeActiveCompany(page, merchant.id);
  await mockApi(page, { ...forms(), ...extra });
  await page.goto(path);
  await waitForHydration(page);
}

const screens: { path: string; heading: string }[] = [
  { path: "/formularios/modelos", heading: "Modelos" },
  { path: `/formularios/modelos/${TEMPLATE_ID}/editar`, heading: "Contrato de compra de grãos" },
  { path: `/formularios/modelos/${TEMPLATE_ID}/emitir?contrato=${CONTRACT_ID}`, heading: "Contrato de compra de grãos" },
  { path: "/formularios/emitidos", heading: "Formulários emitidos" },
  { path: `/formularios/emitidos/${ISSUED_ID}`, heading: "Contrato de compra de grãos · Nº 0001" },
];

test.describe("Printable forms screens", () => {
  for (const screen of screens) {
    test(`renders ${screen.path} without axe violations`, { tag: "@visual" }, async ({ page }) => {
      await enter(page, screen.path);
      await expect(page.getByRole("heading", { level: 1, name: screen.heading })).toBeVisible();
      expect(await wcagViolations(page)).toEqual([]);
    });

    test(`fits ${screen.path} at 360 px`, async ({ page }) => {
      await page.setViewportSize({ width: 360, height: 780 });
      await enter(page, screen.path);
      await expect(page.getByRole("heading", { level: 1, name: screen.heading })).toBeVisible();
      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    });
  }

  const purchase = aContract({ number: "004/2026" });
  const contractPage: Handlers = {
    "GET /contracts/*": () => ({ status: 200, body: { data: purchase } }),
    "GET /fixations": () => ({ status: 200, body: pageOf([]) }),
    "GET /contract-links": () => ({ status: 200, body: pageOf([]) }),
    "GET /purchases": () => ({ status: 200, body: pageOf([]) }),
    "GET /sales": () => ({ status: 200, body: pageOf([]) }),
  };
  const purchaseTemplates = (list: ReturnType<typeof aSummary>[]): Handlers => ({
    "GET /printable-forms/templates": (request) => {
      const query = new URL(request.url()).searchParams;
      const usable = query.get("data_source") === "purchase_contract" && query.get("usable") === "true";
      return { status: 200, body: pageOf(usable ? list : [], 100) };
    },
  });
  const issueUrl = new RegExp(`/formularios/modelos/${TEMPLATE_ID}/emitir\\?contrato=${PURCHASE_CONTRACT_ID}$`);

  test("Imprimir contrato opens the issue screen with the contract", async ({ page }) => {
    await enter(page, `/comercial/contratos/${PURCHASE_CONTRACT_ID}`, {
      ...contractPage,
      ...purchaseTemplates([aSummary({ published_version: 1 })]),
    });
    const preview = page.waitForRequest((request) => request.url().endsWith(`/templates/${TEMPLATE_ID}/issue-preview`));
    await page.getByRole("button", { name: "Imprimir contrato" }).click();
    await expect(page).toHaveURL(issueUrl);
    await expect(page.getByRole("heading", { level: 1, name: "Contrato de compra de grãos" })).toBeVisible();
    expect((await preview).postDataJSON()).toMatchObject({ record_id: PURCHASE_CONTRACT_ID });
  });

  test("Imprimir contrato asks which template when there are two", { tag: "@visual" }, async ({ page }) => {
    const other = aSummary({ id: "01960000-0000-7000-8000-0000000000f2", name: "Recibo de entrega", published_version: 2 });
    await enter(page, `/comercial/contratos/${PURCHASE_CONTRACT_ID}`, {
      ...contractPage,
      ...purchaseTemplates([aSummary({ published_version: 1 }), other]),
    });
    await page.getByRole("button", { name: "Imprimir contrato" }).click();
    const dialog = page.getByRole("dialog", { name: "Qual modelo?" });
    await expect(dialog.getByRole("link", { name: "Recibo de entrega, versão 2" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("link", { name: "Contrato de compra de grãos, versão 1" }).click();
    await expect(page).toHaveURL(issueUrl);
  });

  test("warns above Emitir when the contract is by value", { tag: "@visual" }, async ({ page }) => {
    await enter(page, `/formularios/modelos/${TEMPLATE_ID}/emitir?contrato=${CONTRACT_ID}`, {
      "GET /printable-forms/templates/*": () => ({ status: 200, body: { data: aPublishedTemplate({ uses_quantity: true }) } }),
      "GET /contracts/*": () => ({ status: 200, body: { data: aContractByValue({ id: CONTRACT_ID }) } }),
    });
    await expect(page.getByText("Este contrato é por valor. A quantidade de sacas vai sair como «—».")).toBeInViewport();
    await expect(page.getByRole("button", { name: "Emitir" })).toBeEnabled();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("lists Modelos and Formulários emitidos under Fichas e formulários", async ({ page }) => {
    await enter(page, "/formularios/emitidos");
    if ((page.viewportSize()?.width ?? 1280) < 768) {
      await page.getByRole("button", { name: "Abrir ou fechar o menu" }).click();
    }
    const menu = page.getByRole("navigation", { name: "Menu principal" });
    await expect(menu.getByRole("link", { name: "Modelos" })).toHaveAttribute("href", "/formularios/modelos");
    await expect(menu.getByRole("link", { name: "Formulários emitidos" })).toHaveAttribute("aria-current", "page");
  });
});
