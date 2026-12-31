import { expect, test, type Page } from "@playwright/test";

import {
  ACCOUNT_ID,
  CASH_ID,
  EXPENSE_ID,
  SETTLEMENT_ID,
  TITLE_ID,
  aCashBox,
  aCategory,
  aSettlement,
  aTitle,
  aTransaction,
  anAccount,
  anInstallment,
} from "@/features/finance/test/factories";
import { pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const TX_ID = "01960000-0000-7000-8000-0000000000d1";
const IN_SIDE_ID = "01960000-0000-7000-8000-0000000000d6";
const BB_ID = "01960000-0000-7000-8000-0000000000f3";

const sicredi = anAccount({ name: "Sicredi PJ", opening_on: "2026-01-01" });
const caixa = aCashBox({ name: "Caixa", opening_on: "2026-01-01" });
const bb = anAccount({ id: BB_ID, name: "Banco do Brasil PF", opening_on: "2026-01-01" });
const accounts = [sicredi, caixa, bb];

const settlement = aSettlement({
  account_id: BB_ID,
  account_name: "Banco do Brasil PF",
  amount: 4_800_000,
  net: 4_800_000,
  settled_on: "2026-09-25",
});
const saleTitle = aTitle({
  kind: "receivable",
  description: "Venda soja TX",
  partner_name: "TX",
  amount: 5_000_000,
  settled_amount: 4_800_000,
  open_amount: 200_000,
  status: "partial",
  has_settlements: true,
  version: 4,
  installments: [
    anInstallment({ due_on: "2026-09-30", amount: 5_000_000, settled: 4_800_000, open: 200_000, status: "partial" }),
  ],
  settlements: [settlement],
});
const reopened = aTitle({
  ...saleTitle,
  settled_amount: 0,
  open_amount: 5_000_000,
  status: "open",
  has_settlements: false,
  version: 5,
  installments: [anInstallment({ due_on: "2026-09-30", amount: 5_000_000, settled: 0, open: 5_000_000 })],
  settlements: [],
});

const manual = {
  ...aTransaction({
    id: TX_ID,
    account_id: ACCOUNT_ID,
    account_name: "Sicredi PJ",
    amount: 85_000,
    occurred_on: "2026-10-10",
    description: "Conta de energia",
    category_id: EXPENSE_ID,
    category_name: "Energia",
  }),
  version: 0,
};
const transferIn = {
  ...manual,
  id: IN_SIDE_ID,
  account_id: CASH_ID,
  account_name: "Caixa",
  direction: "in",
  amount: 500_000,
  description: "Transferência entre contas",
  origin: "transfer",
  origin_id: "01960000-0000-7000-8000-0000000000c9",
  category_id: null,
  category_name: null,
  counterpart_account_id: ACCOUNT_ID,
  counterpart_account_name: "Sicredi PJ",
};

function handlers(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf(accounts) }),
    "GET /accounts/*": (_request, [id]) => ({
      status: 200,
      body: { data: accounts.find((account) => account.id === id) ?? sicredi },
    }),
    "GET /categories": (request) => {
      const kind = new URL(request.url()).searchParams.get("kind");
      const rows = [aCategory({ name: "Energia" }), aCategory({ id: "m", name: "Manutenção" })];
      return { status: 200, body: pageOf(kind === "income" ? [] : rows) };
    },
    "GET /categories/*": () => ({ status: 200, body: { data: aCategory({ name: "Energia" }) } }),
    "GET /titles/*": () => ({ status: 200, body: { data: saleTitle } }),
    "GET /transactions": () => ({ status: 200, body: pageOf([manual, transferIn], 20) }),
    "GET /transactions/*": (_request, [id]) => ({
      status: 200,
      body: { data: id === IN_SIDE_ID ? transferIn : manual },
    }),
    ...extra,
  };
}

async function open(page: Page, path: string, extra: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, handlers(extra));
  await page.goto(path);
  await waitForHydration(page);
}

async function expectAccessible(page: Page) {
  await page.mouse.move(0, 0);
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test.describe("Estornar e lançar de novo", () => {
  for (const width of [1280, 1440]) {
    test(`shows Corrigir before Estornar in the Baixas table at ${width} px, reverses and pays again`, { tag: "@visual" }, async ({ page }, info) => {
      test.skip(info.project.name !== "desktop", "desktop widths only");
      await page.setViewportSize({ width, height: 900 });
      let reason: unknown = null;
      let body: unknown = null;
      await open(page, `/financeiro/contas-a-receber/${TITLE_ID}`, {
        "GET /titles/*": () => ({ status: 200, body: { data: reason === null ? saleTitle : reopened } }),
        "DELETE /settlements/*": (request) => {
          reason = request.postDataJSON();
          return { status: 200, body: { data: settlement } };
        },
        "POST /settlements": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: { ...settlement, account_id: ACCOUNT_ID, account_name: "Sicredi PJ" } } };
        },
      });
      const table = page.getByRole("region", { name: "Baixas da conta" });
      await expect(table.getByRole("button", { name: "Corrigir a baixa de 25/09/2026" })).toBeVisible();
      await expect(table.getByRole("button", { name: "Estornar a baixa de 25/09/2026" })).toBeVisible();
      const sizes = await table.evaluate((element) => ({ scroll: element.scrollWidth, client: element.clientWidth }));
      expect(sizes.scroll).toBe(sizes.client);
      const area = await table.boundingBox();
      const reverse = await table.getByRole("button", { name: "Estornar a baixa de 25/09/2026" }).boundingBox();
      expect(area && reverse && reverse.x + reverse.width <= area.x + area.width).toBe(true);
      await expectAccessible(page);

      await table.getByRole("button", { name: "Corrigir a baixa de 25/09/2026" }).click();
      const confirm = page.getByRole("alertdialog", { name: "Estornar a baixa de 25/09/2026 e lançar de novo?" });
      await confirm.getByRole("textbox", { name: "Motivo do estorno" }).fill("Conta errada");
      await expectAccessible(page);
      await confirm.getByRole("button", { name: "Estornar e lançar de novo" }).click();
      const dialog = page.getByRole("dialog", { name: "Dar baixa em Venda soja TX" });
      await expect(dialog.getByText(/^A baixa de 25\/09\/2026 já foi estornada\./)).toBeVisible();
      await expect(dialog.getByRole("combobox", { name: "Receber na conta" })).toContainText("Banco do Brasil PF");
      await expectAccessible(page);
      await dialog.getByRole("combobox", { name: "Receber na conta" }).click();
      await page.getByRole("option", { name: /^Sicredi PJ/ }).click();
      const value = dialog.getByRole("textbox", { name: "Valor recebido" });
      await expect(value).toHaveValue("48.000,00");
      await value.fill("");
      await value.pressSequentially("5000000");
      const date = dialog.getByRole("textbox", { name: "Data da baixa" });
      await expect(date).toHaveValue("25/09/2026");
      await date.press("Enter");
      await expect(page.getByText("Baixa registrada.")).toBeVisible();
      expect(reason).toEqual({ reason: "Conta errada", to_correct: true });
      expect(body).toMatchObject({ account_id: ACCOUNT_ID, amount: 5_000_000, settled_on: "2026-09-25", version: 5 });
      await expect(page.getByRole("heading", { level: 2, name: "Parcelas" })).toBeFocused();
    });
  }

  test("below 1280 px the baixa block has Corrigir and Estornar side by side, 44 px tall", { tag: "@visual" }, async ({ page }, info) => {
    test.skip(info.project.name !== "mobile", "phone only");
    await open(page, `/financeiro/contas-a-receber/${TITLE_ID}`);
    const block = page.getByRole("list", { name: "Baixas da conta" });
    const redo = block.getByRole("button", { name: "Corrigir a baixa de 25/09/2026" });
    const reverse = block.getByRole("button", { name: "Estornar a baixa de 25/09/2026" });
    await expect(redo).toBeVisible();
    const [a, b] = [await redo.boundingBox(), await reverse.boundingBox()];
    expect(a && b && a.height >= 43.99 && b.height >= 43.99 && Math.abs(a.y - b.y) < 2 && a.x < b.x).toBe(true);
    await redo.click();
    await expect(page.getByRole("alertdialog", { name: "Estornar a baixa de 25/09/2026 e lançar de novo?" })).toBeVisible();
    await expectAccessible(page);
  });

  test("opens from the extrato's Corrigir a baixa (?baixa=)", async ({ page }, info) => {
    test.skip(info.project.name !== "desktop", "desktop only");
    await open(page, `/financeiro/contas-a-receber/${TITLE_ID}?baixa=${SETTLEMENT_ID}`);
    await expect(page.getByRole("alertdialog", { name: "Estornar a baixa de 25/09/2026 e lançar de novo?" })).toBeVisible();
  });
});

test.describe("Corrigir a abertura (S3)", () => {
  test("the owner corrects the opening balance after confirming its effect", { tag: "@visual" }, async ({ page }, info) => {
    test.skip(!["desktop", "mobile"].includes(info.project.name), "desktop and phone");
    const used = {
      ...sicredi,
      opening_balance: 81_200_000,
      balance: 95_123_000,
      has_transactions: true,
      first_transaction_on: "2026-10-10",
    };
    let body: unknown = null;
    await open(page, `/financeiro/contas/${ACCOUNT_ID}`, {
      "GET /accounts/*": () => ({ status: 200, body: { data: used } }),
      "PATCH /accounts/*": async (request) => {
        body = request.postDataJSON();
        return { status: 200, body: { data: { ...used, opening_balance: 43_700 } } };
      },
    });
    await expect(page.getByText("Pode ir até 10/10/2026, a data do primeiro lançamento.")).toBeVisible();
    await expectAccessible(page);
    const balance = page.getByRole("textbox", { name: "Saldo inicial", exact: true });
    await balance.fill("");
    await balance.pressSequentially("43700");
    await page.getByRole("button", { name: "Salvar" }).click();
    const confirm = page.getByRole("alertdialog", { name: "Corrigir a abertura de Sicredi PJ?" });
    await expect(confirm.getByText("O saldo depois de cada lançamento cai R$ 811.563,00.")).toBeVisible();
    await expect(confirm.getByRole("button", { name: "Cancelar" })).toBeFocused();
    await expectAccessible(page);
    await confirm.getByRole("button", { name: "Corrigir abertura" }).click();
    await expect(page.getByText("Abertura da conta corrigida.")).toBeVisible();
    expect(body).toEqual({ opening_balance: 43_700 });
  });
});

test.describe("Editar lançamento (S1)", () => {
  test("corrects a manual lançamento from the extrato's menu with the keyboard and returns to the extrato", { tag: "@visual" }, async ({ page }, info) => {
    test.skip(!["desktop", "mobile"].includes(info.project.name), "desktop and phone");
    let body: unknown = null;
    await open(page, "/financeiro/lancamentos", {
      "PATCH /transactions/*": async (request) => {
        body = request.postDataJSON();
        return { status: 200, body: { data: { ...manual, description: "Energia de outubro", version: 1 } } };
      },
    });
    await page.getByRole("button", { name: "Ações do lançamento Conta de energia" }).first().click();
    await page.getByRole("menuitem", { name: "Editar" }).click();
    await page.waitForURL(`**/financeiro/lancamentos/${TX_ID}/editar?voltar=*`);
    const description = page.getByRole("textbox", { name: "Descrição" });
    await expect(description).toBeFocused();
    await expect(page.getByText("Conta, valor, data e tipo não mudam. Para corrigir, estorne o lançamento e lance de novo.")).toBeVisible();
    await expectAccessible(page);
    await description.fill("Energia de outubro");
    await description.press("Enter");
    await expect(page.getByText("Lançamento corrigido.")).toBeVisible();
    await page.waitForURL("**/financeiro/lancamentos");
    expect(body).toEqual({ version: 0, description: "Energia de outubro" });
  });

  test("corrects a transfer opened from its In side", { tag: "@visual" }, async ({ page }, info) => {
    test.skip(!["desktop", "mobile"].includes(info.project.name), "desktop and phone");
    let body: unknown = null;
    await open(page, `/financeiro/lancamentos/${IN_SIDE_ID}/editar`, {
      "PATCH /transactions/*": async (request) => {
        body = request.postDataJSON();
        return { status: 200, body: { data: { ...transferIn, version: 1 } } };
      },
    });
    await expect(page.getByText("Contas, valor e data não mudam.")).toBeVisible();
    await expectAccessible(page);
    await page.getByRole("textbox", { name: "Descrição" }).fill("Retirada");
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Transferência corrigida.")).toBeVisible();
    expect(body).toEqual({ version: 0, description: "Retirada" });
  });
});
