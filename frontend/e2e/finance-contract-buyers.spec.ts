import { expect, test, type Page } from "@playwright/test";

import { BUYER_ID, HARVEST_ID, SALE_CONTRACT_ID, SOY_ID, aSaleContract } from "@/features/finance/test/factories";
import { aHarvest, aPartner, aProduct, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const FILIAL_ID = "01960000-0000-7000-8000-0000000000c1";
const OUTRO_ID = "01960000-0000-7000-8000-0000000000c2";
const partners = [
  aPartner({ id: BUYER_ID, name: "Empresa B", document: "12345678000195" }),
  aPartner({ id: FILIAL_ID, name: "Empresa B Filial 2", document: "12345678000276" }),
  aPartner({ id: OUTRO_ID, name: "Outro Grupo Ltda", document: "98765432000110" }),
];
const sale = aSaleContract({
  number: "004/2026",
  pricing: "fixed",
  price_per_sack: 6_000,
  additional_buyers_count: 2,
  buyers: [
    { partner_id: BUYER_ID, name: "Empresa B", document: "12345678000195", principal: true },
    { partner_id: FILIAL_ID, name: "Empresa B Filial 2", document: "12345678000276", principal: false },
    { partner_id: OUTRO_ID, name: "Outro Grupo Ltda", document: "98765432000110", principal: false },
  ],
});
const product = aProduct({ id: SOY_ID, name: "Soja" });
const harvest = aHarvest({ id: HARVEST_ID, name: "Soja 2025/26" });

async function open(page: Page, path: string, sent: unknown[] = []) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /contracts": () => ({ status: 200, body: pageOf([sale], 20) }),
    "GET /contracts/*": () => ({ status: 200, body: { data: sale } }),
    "PATCH /contracts/*": (request: { postDataJSON: () => unknown }) => {
      sent.push(request.postDataJSON());
      return { status: 200, body: { data: sale } };
    },
    "GET /finance/reports/contracts-totals": () => ({ status: 200, body: { company_kind: "grain_merchant", groups: [] } }),
    "GET /fixations": () => ({ status: 200, body: pageOf([]) }),
    "GET /contract-links": () => ({ status: 200, body: pageOf([]) }),
    "GET /purchases": () => ({ status: 200, body: pageOf([]) }),
    "GET /sales": () => ({ status: 200, body: pageOf([]) }),
    "GET /partners": () => ({ status: 200, body: pageOf(partners) }),
    "GET /partners/*": () => ({ status: 200, body: { data: partners[0] } }),
    "GET /products": () => ({ status: 200, body: pageOf([product]) }),
    "GET /products/*": () => ({ status: 200, body: { data: product } }),
    "GET /harvests": () => ({ status: 200, body: pageOf([harvest]) }),
    "GET /harvests/*": () => ({ status: 200, body: { data: harvest } }),
  });
  await page.goto(path);
  await waitForHydration(page);
}

test.describe("Contract with several buyers", () => {
  test("the list shows +N, without a sideways scroll, accessible", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/comercial/contratos");
    await expect(page.getByText("+2", { exact: true }).filter({ visible: true })).toBeVisible();
    await expect(page.getByText("e mais 2 compradores")).toBeAttached();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("the page lists the other buyers and the dialog changes them", { tag: "@visual" }, async ({ page }) => {
    const sent: unknown[] = [];
    await open(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, sent);
    await expect(page.getByText("Raiz do CNPJ diferente do comprador principal.")).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByRole("button", { name: "Mudar os compradores" }).click();
    const dialog = page.getByRole("dialog", { name: "Compradores do contrato" });
    await expect(dialog).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Remover Outro Grupo Ltda" }).click();
    await dialog.getByRole("button", { name: "Salvar" }).click();
    await expect(dialog).toBeHidden();
    expect(sent).toEqual([{ additional_buyer_ids: [FILIAL_ID] }]);
  });

  test("the contract form shows the group open with its buyers", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/comercial/contratos/${SALE_CONTRACT_ID}/editar`);
    await expect(page.getByRole("combobox", { name: "Adicionar comprador" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Remover Outro Grupo Ltda" })).toBeVisible();
    await expect(page.getByText("2 de 9 outros compradores.")).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });
});
