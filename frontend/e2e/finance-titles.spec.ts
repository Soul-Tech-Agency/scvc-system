import { expect, test, type Page } from "@playwright/test";

import {
  ACCOUNT_ID,
  EXPENSE_ID,
  PARTNER_ID,
  TITLE_ID,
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

const energy = aTitle({
  overdue: true,
  next_due_on: "2026-10-02",
  installments: [anInstallment({ due_on: "2026-10-02", overdue: true })],
});
const soy = aTitle({
  id: "01960000-0000-7000-8000-0000000001a2",
  description: "Compra de Soja em 14/10/2026",
  partner_name: "João da Silva",
  category_name: "Compra de grão",
  category_system_key: "grain_purchase",
  origin: "purchase",
  origin_id: "01960000-0000-7000-8000-000000000201",
  origin_status: "priced",
  amount: 2_196_000,
  settled_amount: 1_098_000,
  open_amount: 1_098_000,
  status: "partial",
  has_settlements: true,
  next_due_on: "2026-12-13",
  installments: [
    anInstallment({ number: 1, due_on: "2026-11-13", amount: 1_098_000, settled: 1_098_000, open: 0, status: "settled" }),
    anInstallment({ number: 2, due_on: "2026-12-13", amount: 1_098_000, open: 1_098_000 }),
  ],
  settlements: [aSettlement()],
});
const titles = [energy, soy];

function money(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
    "GET /accounts/*": () => ({ status: 200, body: { data: anAccount() } }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory()]) }),
    "GET /categories/*": () => ({ status: 200, body: { data: aCategory() } }),
    "GET /partners": () => ({ status: 200, body: pageOf([aPartner({ id: PARTNER_ID, name: "CPFL" })]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: aPartner({ id: PARTNER_ID, name: "CPFL" }) } }),
    "GET /titles": (request) => {
      const query = new URL(request.url()).searchParams;
      const totals = { open_amount: 1_282_000, overdue_amount: 184_000 };
      if (query.get("status") === "overdue" && query.get("per_page") === "1") {
        return { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 1, totals } } };
      }
      return { status: 200, body: { data: titles, meta: { page: 1, per_page: 20, total: 2, totals } } };
    },
    "GET /titles/*": (_request, [id]) => ({
      status: 200,
      body: { data: titles.find((title) => title.id === id) ?? energy },
    }),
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

test.describe("Contas a pagar", () => {
  test("lists what falls due and gives a baixa from the row", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await openAs(
      page,
      "/financeiro/contas-a-pagar",
      money({
        "POST /settlements": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: aSettlement() } };
        },
      }),
    );

    await expect(page).toHaveTitle("Contas a pagar · SCVC Sistemas");
    await expect(page.getByRole("heading", { level: 1, name: "Contas a pagar" })).toBeVisible();
    await expect(page.getByText("1 conta a pagar está vencida, num total de R$ 1.840,00.")).toBeVisible();
    await expect(page.getByText("Em aberto R$ 12.820,00 · Vencido R$ 1.840,00 (nas 2 contas do filtro)")).toBeVisible();
    await expect(page.getByRole("link", { name: "Compra de Soja em 14/10/2026" }).first()).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Ações da conta Energia de setembro" }).first().click();
    await page.getByRole("menuitem", { name: "Dar baixa em Energia de setembro" }).click();
    const dialog = page.getByRole("dialog", { name: "Dar baixa em Energia de setembro" });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("textbox", { name: "Valor pago" })).toHaveValue("1.840,00");
    await expect(dialog.getByRole("combobox", { name: "Pagar com a conta" })).toContainText("Sicredi Principal");
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Dar baixa" }).click();
    await expect(page.getByText("Baixa registrada.")).toBeVisible();
    expect(body).toMatchObject({ title_id: TITLE_ID, installment_number: 1, account_id: ACCOUNT_ID, amount: 184_000 });
  });
});

test.describe("Uma conta", () => {
  test("shows the parcelas and the baixas and asks before an estorno", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/financeiro/contas-a-pagar/${soy.id}`);

    await expect(page.getByRole("heading", { level: 1, name: "Compra de Soja em 14/10/2026" })).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Parcelas" })).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Baixas" })).toBeVisible();
    await expect(page.getByText("O que sai da conta é o valor, mais juros e multa, menos o desconto.")).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Estornar a baixa de 13/11/2026" }).click();
    const confirm = page.getByRole("alertdialog", { name: "Estornar a baixa de 13/11/2026?" });
    await expect(confirm).toBeVisible();
    await expect(confirm.getByRole("button", { name: "Cancelar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(page.getByRole("button", { name: "Estornar a baixa de 13/11/2026" })).toBeFocused();
  });

  test("locks the parcelas of a conta with a baixa in the edit form", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/financeiro/contas-a-pagar/${soy.id}/editar`);
    await expect(page.getByRole("heading", { level: 1, name: "Compra de Soja em 14/10/2026" })).toBeVisible();
    await expect(
      page.getByText(
        "Esta conta já tem baixa, então as parcelas não podem mudar. Para mudá-las, estorne as baixas na página da conta.",
      ),
    ).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Nova conta a pagar", () => {
  test("asks for what is missing and registers the conta", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await openAs(
      page,
      `/financeiro/contas-a-pagar/nova?parceiro=${PARTNER_ID}`,
      money({
        "POST /titles": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: energy } };
        },
      }),
    );

    await expect(page.getByRole("heading", { level: 1, name: "Nova conta a pagar" })).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Descrição" })).toBeFocused();
    await page.getByRole("button", { name: "Registrar conta a pagar" }).click();
    await expect(page.getByText("Informe a descrição.")).toBeVisible();
    await expect(page.getByText("Informe o valor total.")).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("textbox", { name: "Descrição" }).fill("Energia de setembro");
    await page.getByRole("combobox", { name: "Categoria" }).click();
    await page.getByRole("option", { name: "Energia" }).click();
    await page.getByRole("textbox", { name: "Valor total" }).fill("1.840,00");
    await expect(page.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("1.840,00");
    await page.getByRole("button", { name: "Registrar conta a pagar" }).click();
    await expect(page.getByText("Conta a pagar registrada.")).toBeVisible();
    await page.waitForURL(`**/financeiro/contas-a-pagar/${TITLE_ID}`);
    expect(body).toMatchObject({
      kind: "payable",
      partner_id: PARTNER_ID,
      description: "Energia de setembro",
      category_id: EXPENSE_ID,
      installments: [{ amount: 184_000 }],
    });
  });
});
