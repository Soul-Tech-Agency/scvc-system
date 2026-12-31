import { expect, test } from "@playwright/test";

import type { Contract } from "@/features/finance/api/contracts";

import { DATASETS, SALE_CONTRACT_ID, expectAccessible, expectReachable, open, pageOf } from "./finance-commerce-world";
import { wcagViolations } from "./support/axe";

for (const dataset of DATASETS) {
  test.describe(`A contract typed by mistake, with ${dataset.name}`, () => {
    test("is found among the removed ones and comes back from its page", { tag: "@visual" }, async ({ page }) => {
      const sent: unknown[] = [];
      await open(page, "/comercial/contratos?situacao=removidos", dataset, (world) => {
        const live: Contract = { ...world.purchaseFixed, number: "902/2026", delivered: 0, version: 4 };
        let contract: Contract = {
          ...live,
          deleted_at: "2027-01-10T15:00:00Z",
          removed_by_name: "Maria",
          removal_reason: `Digitado duas vezes. ${dataset.notes}`,
          version: 3,
        };
        return {
          "GET /contracts": (request) => {
            const status = new URL(request.url()).searchParams.get("status");
            return { status: 200, body: pageOf(status === "removed" ? [contract] : world.contracts, 20) };
          },
          "GET /contracts/*": () => ({ status: 200, body: { data: contract } }),
          "POST /contracts/*/restore": (request) => {
            sent.push(request.postDataJSON());
            contract = live;
            return { status: 200, body: { data: contract } };
          },
        };
      });
      await expect(page.getByText("1 contrato", { exact: true })).toBeVisible();
      await expect(page.getByText(/Digitado duas vezes\./)).toBeVisible();
      await expectAccessible(page);

      await page.getByRole("link", { name: /902\/2026/ }).click();
      await expect(page.getByText("Contrato removido por Maria em 10/01/2027.")).toBeVisible();
      await expectAccessible(page);

      await page.getByRole("button", { name: "Trazer de volta" }).click();
      const dialog = page.getByRole("alertdialog", { name: /^Trazer de volta o contrato de compra 902\/2026 com / });
      await expectReachable(page, dialog);
      expect(await wcagViolations(page)).toEqual([]);
      await dialog.getByRole("button", { name: "Trazer de volta" }).click();

      await expect(page.getByText("Contrato de volta.")).toBeVisible();
      expect(sent).toEqual([{ version: 3 }]);
      await expect(page.getByText(/^Contrato removido por /)).toHaveCount(0);
      await expect(page.getByRole("heading", { level: 1 })).toBeFocused();
    });

    test("says what to undo before it can be removed, and leads there", { tag: "@visual" }, async ({ page }) => {
      await open(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, dataset);
      await page.getByRole("button", { name: "Mais ações" }).click();
      await page.getByRole("menuitem", { name: "Remover" }).click();
      const steps = page.getByRole("alertdialog", { name: "Ainda não dá para remover" });
      await expect(steps.getByRole("listitem")).toHaveCount(3);
      await expectReachable(page, steps);
      expect(await wcagViolations(page)).toEqual([]);
      await steps.getByRole("button", { name: "Ir para Fixações" }).click();
      await expect(page.getByRole("heading", { level: 2, name: "Fixações" })).toBeFocused();
    });
  });
}
