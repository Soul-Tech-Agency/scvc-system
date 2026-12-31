import { expect, test } from "@playwright/test";

import { TITLE_ID, aTitle } from "@/features/finance/test/factories";
import { pageOf } from "@/test/factories";
import { documentsOf } from "@/test/finance-documents/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const OTHER_ID = "01960000-0000-7000-8000-0000000001a2";
const OFFSET_ID = "01960000-0000-7000-8000-0000000001f1";

test("registers an encontro, reverses it and reads it on both accounts", async ({ page }) => {
  let state: "none" | "live" | "reversed" = "none";
  const titleOf = (id: string) => {
    const payable = id === TITLE_ID;
    const live = state === "live";
    return {
      ...aTitle({
        id,
        kind: payable ? "payable" : "receivable",
        description: payable ? "Conta de frete" : "Venda de milho",
        partner_name: "Parceiro A",
        amount: 1_000,
        open_amount: live ? 0 : 1_000,
        status: live ? "settled" : "open",
        settled_amount: live ? 1_000 : 0,
      }),
      can_encontro: state === "none",
      encontro_amount: live ? 1_000 : 0,
      encontros:
        state === "none"
          ? []
          : [
              {
                offset_id: OFFSET_ID,
                installment_number: 1,
                amount: 1_000,
                settled_on: "2026-12-10",
                reason: "Acordo com o parceiro",
                counterpart: {
                  title_id: payable ? OTHER_ID : TITLE_ID,
                  kind: payable ? "receivable" : "payable",
                  description: payable ? "Venda de milho" : "Conta de frete",
                  installment_number: 1,
                },
                reversed:
                  state === "reversed"
                    ? { by_name: "Ana", at: "2026-12-11T12:00:00Z", reason: "Acordo desfeito pelo parceiro" }
                    : null,
                partner_purged: false,
              },
            ],
    };
  };
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn({ companies: [owner] }),
    "GET /documents": () => ({ status: 200, body: pageOf([]) }),
    "GET /titles/*": (_, [id]) => ({ status: 200, body: { data: titleOf(id) } }),
    "GET /titles/*/documents": () => ({ status: 200, body: { data: documentsOf({ own: [], settlements: [] }) } }),
    "GET /titles/*/encontro-candidates": () => ({
      status: 200,
      body: pageOf([
        {
          title_id: OTHER_ID,
          kind: "receivable",
          description: "Venda de milho",
          installment_number: 1,
          due_on: "2027-01-10",
          open_amount: 1_000,
          version: 1,
          earliest_on: "2026-12-01",
          owner_reason: null,
        },
      ]),
    }),
    "POST /offsets": () => {
      state = "live";
      return { status: 201, body: { data: {} } };
    },
    "POST /offsets/*/reverse": () => {
      state = "reversed";
      return { status: 200, body: { data: {} } };
    },
  });

  await page.goto(`/financeiro/contas-a-pagar/${TITLE_ID}`);
  await waitForHydration(page);
  await page.getByRole("button", { name: "Encontro de contas" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("textbox", { name: "Data do acordo" }).fill("10/12/2026");
  await dialog.getByRole("textbox", { name: "Motivo" }).fill("Acordo com o parceiro");
  await dialog.getByRole("button", { name: "Conferir" }).click();
  await dialog.getByRole("button", { name: "Registrar encontro" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByText("Compensada").first()).toBeVisible();
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

  await page.getByRole("button", { name: /Estornar o encontro/ }).click();
  await dialog.getByRole("textbox", { name: "Motivo do estorno" }).fill("Acordo desfeito pelo parceiro");
  await dialog.getByRole("button", { name: "Estornar" }).click();
  await expect(dialog).toHaveCount(0);

  for (const path of [`/financeiro/contas-a-pagar/${TITLE_ID}`, `/financeiro/contas-a-receber/${OTHER_ID}`]) {
    await page.goto(path);
    await expect(page.getByRole("heading", { name: "Encontros de contas" })).toBeVisible();
    await expect(page.getByText("Estornado", { exact: true })).toBeVisible();
  }
});
