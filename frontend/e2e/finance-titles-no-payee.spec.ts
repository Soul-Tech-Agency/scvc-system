import { expect, test, type Page } from "@playwright/test";

import {
  EXPENSE_ID,
  PARTNER_ID,
  aCategory,
  aSettlement,
  aTitle,
  anAccount,
  anInstallment,
} from "@/features/finance/test/factories";
import { aPartner, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import {
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const bill = aTitle({
  id: "01960000-0000-7000-8000-0000000001c1",
  description: "Energia 10/2026",
  partner_id: null,
  partner_name: null,
  amount: 85_000,
  open_amount: 85_000,
  next_due_on: "2026-11-20",
  installments: [anInstallment({ due_on: "2026-11-20", amount: 85_000, open: 85_000 })],
});

function money(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
    "GET /accounts/*": () => ({ status: 200, body: { data: anAccount() } }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory()]) }),
    "GET /categories/*": () => ({ status: 200, body: { data: aCategory() } }),
    "GET /partners": () => ({ status: 200, body: pageOf([aPartner({ id: PARTNER_ID, name: "CPFL" })]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: aPartner({ id: PARTNER_ID, name: "CPFL" }) } }),
    "GET /titles": () => ({
      status: 200,
      body: { data: [bill], meta: { page: 1, per_page: 20, total: 1, totals: { open_amount: 85_000, overdue_amount: 0 } } },
    }),
    "GET /titles/*": () => ({ status: 200, body: { data: bill } }),
    ...extra,
  };
}

async function openAs(page: Page, path: string, handlers: Handlers = money()) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, handlers);
  await page.goto(path);
}

async function expectAccessible(page: Page) {
  await page.mouse.move(0, 0);
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test.describe("Conta a pagar sem favorecido", () => {
  test("registers a payable without choosing who is paid", { tag: "@visual" }, async ({ page }) => {
    let body: Record<string, unknown> | null = null;
    await openAs(
      page,
      "/financeiro/contas-a-pagar/nova",
      money({
        "POST /titles": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: bill } };
        },
      }),
    );
    await expect(page.getByRole("combobox", { name: "Pagar a (opcional)" })).toContainText("Sem favorecido");
    await page.getByRole("textbox", { name: "Descrição" }).fill("Energia 10/2026");
    await page.getByRole("combobox", { name: "Categoria" }).click();
    await page.getByRole("option", { name: "Energia" }).click();
    await page.getByRole("textbox", { name: "Valor total" }).fill("850,00");
    await expectAccessible(page);
    await page.getByRole("button", { name: "Registrar conta a pagar" }).click();
    await expect(page.getByText("Conta a pagar registrada.")).toBeVisible();
    expect(body).toMatchObject({ kind: "payable", description: "Energia 10/2026", category_id: EXPENSE_ID });
    expect(body).not.toHaveProperty("partner_id");
  });

  test("lists it as Sem favorecido, gives a baixa and shows the filter note", { tag: "@visual" }, async ({ page }) => {
    let settlement: unknown = null;
    await openAs(
      page,
      "/financeiro/contas-a-pagar",
      money({
        "POST /settlements": (request) => {
          settlement = request.postDataJSON();
          return { status: 201, body: { data: aSettlement() } };
        },
      }),
    );
    await expect(page.getByText(/^Sem favorecido · /).first()).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Ações da conta Energia 10/2026" }).first().click();
    await page.getByRole("menuitem", { name: "Dar baixa em Energia 10/2026" }).click();
    const dialog = page.getByRole("dialog", { name: "Dar baixa em Energia 10/2026" });
    await expect(dialog.getByText(/Sem favorecido/)).toBeVisible();
    await dialog.getByRole("button", { name: "Dar baixa" }).click();
    await expect(page.getByText("Baixa registrada.")).toBeVisible();
    expect(settlement).toMatchObject({ title_id: bill.id, amount: 85_000 });
  });

  test("tells that a partner filter leaves payee-less contas out", async ({ page }) => {
    await openAs(page, `/financeiro/contas-a-pagar?parceiro=${PARTNER_ID}`);
    const note = "Contas sem favorecido e faturas de cartão não aparecem quando você escolhe um parceiro.";
    if ((page.viewportSize()?.width ?? 1280) < 768) {
      await page.getByRole("button", { name: /^Filtros/ }).click();
    }
    await expect(page.getByText(note)).toBeVisible();
  });

  test("shows Sem favorecido on the conta", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/financeiro/contas-a-pagar/${bill.id}`);
    await expect(page.getByText("Sem favorecido", { exact: true })).toBeVisible();
    await expect(page.getByText("Como pagar")).toHaveCount(0);
    await expectAccessible(page);
  });
});
