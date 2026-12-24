import { expect, test } from "@playwright/test";

import { aHarvest, pageOf } from "@/test/factories";

import { waitForHydration } from "./support/hydration";
import { mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const HARVEST_ID = "01960000-0000-7000-8000-0000000000f1";
const harvest = aHarvest({ id: HARVEST_ID, name: "Soja 2025/26" });

const REMOVED: ReadonlyArray<readonly [string, string]> = [
  ["/secagem", "/balanca/tickets"],
  ["/secagem/turnos", "/balanca/tickets"],
  [`/secagem/turnos/${HARVEST_ID}/editar`, "/balanca/tickets"],
  ["/secagem/custo", "/balanca/tickets"],
  ["/secagem/secadores", "/balanca/tickets"],
  ["/secagem/silos", "/balanca/tickets"],
  ["/comercial/capacidade-de-recebimento", "/painel"],
  ["/comercial/posicao-da-safra", "/estoque/safras"],
  [`/comercial/posicao-da-safra?safra=${HARVEST_ID}`, `/estoque/safras/${HARVEST_ID}`],
  ["/comercial/posicao-da-safra?safra=abc", "/estoque/safras"],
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
});
