import { expect, test } from "@playwright/test";

import { wcagViolations } from "./support/axe";
import { horizontalOverflow, mockApi, storeActiveCompany } from "./support/mock-api";
import { OTHER, PAYMENT_ID, TITLE_ID, aSettlement, aTitle, anInstallment, baseHandlers, farmOwned, ownerCompany } from "./shared-accounts-world";

// AC-37 (sharpened, spec c4b16254): A's own ordinary baixa of an inter-company receivable shows and accepts the comprovante;
// only B's receipt stays invisible on A's side.
test("A's receivable with A's own ordinary baixa: receipt line and upload are there", { tag: "@visual" }, async ({ page }) => {
  const receivable = Object.assign(
    aTitle({
      kind: "receivable",
      description: "Acerto com a Fazenda",
      partner_id: null,
      partner_name: null,
      category_name: "Acerto entre companhias (a receber)",
      category_system_key: "intercompany_receivable",
      origin: "intercompany_receivable",
      origin_id: PAYMENT_ID,
      status: "settled",
      has_settlements: true,
      installments: [anInstallment()],
      settlements: [Object.assign(aSettlement({ settled_on: "2026-11-11" } as never), { receipt_missing: true, documents_count: 0 })],
    } as never),
    { counterpart_company_name: OTHER },
  );
  await storeActiveCompany(page, "c1");
  await mockApi(
    page,
    baseHandlers([ownerCompany, farmOwned], {
      "GET /titles/*": () => ({ status: 200, body: { data: receivable } }),
      "GET /intercompany-payments/*": () => ({
        status: 200,
        body: {
          data: {
            id: PAYMENT_ID,
            other_company_name: "Cerealista Pioneiro",
            account_name: "Cartão SCVC",
            description: "Energia de setembro",
            amount: null,
            interest: null,
            discount: null,
            net: 184_000,
            settled_on: "2026-11-11",
            other_company_purged: false,
            reversed: false,
            created_at: "2026-11-11T12:00:00Z",
            side: "account",
            expense: null,
            account: { account_id: "ac1", transaction_id: "t1", receivable_title_id: TITLE_ID },
          },
        },
      }),
    }),
  );
  await page.goto(`/financeiro/contas-a-receber/${TITLE_ID}`);
  const baixas = page.getByRole("region", { name: "Baixas", exact: true });
  await expect(baixas.getByText("Sem comprovante")).toBeVisible();
  await baixas.getByRole("button", { name: /Anexar comprovante à baixa de/ }).click();
  await expect(page.getByRole("dialog", { name: /Anexar comprovante à baixa de/ })).toBeVisible();
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
});
