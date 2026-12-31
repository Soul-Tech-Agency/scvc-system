import { expect, test } from "@playwright/test";

import { CONTRACT_ID, SALE_CONTRACT_ID, SALE_ID, WITHDRAWAL_ID } from "@/features/finance/test/factories";

import { LONG, expectAccessible, id, open } from "./finance-commerce-world";

test.use({ viewport: { width: 320, height: 640 } });

const ROUTES: ReadonlyArray<readonly [string, string]> = [
  ["/comercial/lousa", "Lousa"],
  ["/comercial/contratos", "Contratos"],
  [`/comercial/contratos/${SALE_CONTRACT_ID}`, ""],
  [`/comercial/contratos/${CONTRACT_ID}`, ""],
  ["/comercial/contratos/novo?tipo=purchase", "Novo contrato"],
  ["/comercial/compras", "Compras de grão"],
  [`/comercial/compras/${id(10)}`, ""],
  [`/comercial/compras/${id(13)}`, ""],
  ["/comercial/compras/nova", "Registrar compra"],
  ["/comercial/vendas", "Vendas"],
  ["/comercial/vendas/retiradas", "Retiradas da companhia"],
  [`/comercial/vendas/${SALE_ID}`, ""],
  [`/comercial/vendas/${id(22)}`, ""],
  ["/comercial/retiradas", "Retiradas"],
  [`/comercial/retiradas/${WITHDRAWAL_ID}`, ""],
];

test.describe("The comercial reflows at 320 px (WCAG 1.4.10)", () => {
  for (const [path, heading] of ROUTES) {
    test(`keeps ${path} inside the screen`, { tag: "@visual" }, async ({ page }) => {
      await open(page, path, LONG);
      await expect(page.getByRole("heading", { level: 1, name: heading || undefined })).toBeVisible();
      await expectAccessible(page);
    });
  }
});
