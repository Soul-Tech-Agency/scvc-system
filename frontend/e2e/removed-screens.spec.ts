import { expect, test } from "@playwright/test";

import { aCompany, aHarvest, pageOf } from "@/test/factories";
import { aClosing, CLOSING_ID } from "@/features/finance/test/harvest-closings";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const HARVEST_ID = "01960000-0000-7000-8000-0000000000f1";
const harvest = aHarvest({ id: HARVEST_ID, name: "Soja 2025/26" });

const REMOVED: ReadonlyArray<readonly [string, string]> = [
  ["/secagem", "/"],
  ["/secagem/turnos", "/"],
  [`/secagem/turnos/${HARVEST_ID}/editar`, "/"],
  ["/secagem/custo", "/"],
  ["/secagem/secadores", "/"],
  ["/secagem/silos", "/"],
  ["/comercial/capacidade-de-recebimento", "/painel"],
  ["/comercial/padroes-de-classificacao", "/comercial/contratos"],
  ["/comercial/padroes-de-classificacao/novo", "/comercial/contratos"],
  [`/comercial/padroes-de-classificacao/${HARVEST_ID}`, "/comercial/contratos"],
  ["/financeiro/resumo-por-categoria", "/financeiro/categorias"],
  ["/financeiro/relatorio-de-gastos?periodo=mes&mes=2026-10", "/financeiro/lancamentos"],
  ["/financeiro/relatorio-de-gastos/imprimir", "/financeiro/lancamentos"],
];

test.describe("Addresses of the removed screens", () => {
  for (const [from, to] of REMOVED) {
    test(`${from} leads to ${to}`, async ({ request }) => {
      const response = await request.get(from, { maxRedirects: 0 });

      expect(response.status()).toBe(307);
      expect(new URL(response.headers().location ?? "", "http://site").pathname).toBe(to);
    });
  }

  test("opens the harvest of an old Posição da safra link", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, {
      ...signedIn(),
      "GET /harvests": () => ({ status: 200, body: pageOf([harvest], 100) }),
      "GET /harvests/*": () => ({ status: 200, body: { data: harvest } }),
      "GET /harvest-closings": () => ({ status: 200, body: pageOf([]) }),
    });
    await page.goto(`/comercial/posicao-da-safra?safra=${HARVEST_ID}`);
    await waitForHydration(page);

    await expect(page.getByRole("heading", { level: 1, name: "Soja 2025/26" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Fechar safra" })).toBeVisible();
  });

  test("opens Safras from an old Posição da safra link with no harvest", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, {
      ...signedIn(),
      "GET /harvests": () => ({ status: 200, body: pageOf([harvest], 20) }),
      "GET /harvest-closings": () => ({ status: 200, body: pageOf([]) }),
    });
    await page.goto("/comercial/posicao-da-safra?safra=abc");
    await waitForHydration(page);

    await expect(page).toHaveURL(/\/estoque\/safras$/);
    await expect(page.getByRole("heading", { level: 1, name: /^Safras/ })).toBeVisible();
  });

  test("leads who reads only the reports to the closings", async ({ page }) => {
    const permissions = ["finance_report:read"];
    const company = aCompany({
      id: "k9",
      name: "Companhia",
      kind: "grain_merchant",
      membership: { member_id: "m9", role: "restricted", permissions, effective_permissions: permissions },
    });
    await storeActiveCompany(page, company.id);
    await mockApi(page, {
      ...signedIn({ companies: [company] }),
      "GET /harvest-closings": () => ({
        status: 200,
        body: pageOf([aClosing({ harvest_name: "Soja 2025/26", partial: true })], 20),
      }),
    });
    await page.goto(`/comercial/posicao-da-safra?safra=${HARVEST_ID}`);
    await waitForHydration(page);

    await expect(page.getByRole("link", { name: "Soja 2025/26" })).toHaveAttribute(
      "href",
      `/comercial/fechamentos-de-safra/${CLOSING_ID}`,
    );
    await expect(page).toHaveURL(/\/estoque\/safras$/);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("keeps Posição da safra on a farm", async ({ page }) => {
    const farm = aCompany({ id: "k9", name: "Companhia", kind: "farm" });
    await storeActiveCompany(page, farm.id);
    await mockApi(page, {
      ...signedIn({ companies: [farm] }),
      "GET /harvests": () => ({ status: 200, body: pageOf([harvest], 100) }),
      "GET /contracts": () => ({ status: 200, body: pageOf([], 100) }),
    });
    await page.goto(`/comercial/posicao-da-safra?safra=${HARVEST_ID}`);
    await waitForHydration(page);

    await expect(page).toHaveURL(/\/comercial\/posicao-da-safra/);
    await expect(page.getByRole("heading", { level: 1, name: "Posição da safra" })).toBeVisible();
  });

  for (const kind of ["grain_merchant", "farm"] as const) {
    test(`opens the home of a ${kind} from an old Secagem address`, async ({ page }) => {
      const company = aCompany({ id: "k9", name: "Companhia", kind });
      await storeActiveCompany(page, company.id);
      await mockApi(page, {
        ...signedIn({ companies: [company] }),
        "GET /contracts": () => ({ status: 200, body: pageOf([], 20) }),
      });
      await page.goto("/secagem/turnos");
      await waitForHydration(page);

      await expect(page.getByRole("heading", { level: 1, name: "Dashboard" })).toBeVisible();
    });
  }
});
