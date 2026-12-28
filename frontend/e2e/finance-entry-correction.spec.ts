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

test.describe("Editar a baixa (S2)", () => {
  for (const width of [1280, 1440]) {
    test(`shows Editar before Estornar in the Baixas table at ${width} px and corrects a baixa`, { tag: "@visual" }, async ({ page }, info) => {
      test.skip(info.project.name !== "desktop", "desktop widths only");
      await page.setViewportSize({ width, height: 900 });
      let body: unknown = null;
      await open(page, `/financeiro/contas-a-receber/${TITLE_ID}`, {
        "PATCH /settlements/*": async (request) => {
          body = request.postDataJSON();
          return { status: 200, body: { data: { ...settlement, account_id: ACCOUNT_ID, account_name: "Sicredi PJ" } } };
        },
      });
      const table = page.getByRole("region", { name: "Baixas da conta" });
      await expect(table.getByRole("button", { name: "Editar a baixa de 25/09/2026" })).toBeVisible();
      await expect(table.getByRole("button", { name: "Estornar a baixa de 25/09/2026" })).toBeVisible();
      const sizes = await table.evaluate((element) => ({ scroll: element.scrollWidth, client: element.clientWidth }));
      expect(sizes.scroll).toBe(sizes.client);
      const area = await table.boundingBox();
      const reverse = await table.getByRole("button", { name: "Estornar a baixa de 25/09/2026" }).boundingBox();
      expect(area && reverse && reverse.x + reverse.width <= area.x + area.width).toBe(true);
      await expectAccessible(page);

      await table.getByRole("button", { name: "Editar a baixa de 25/09/2026" }).click();
      const dialog = page.getByRole("dialog", { name: "Editar a baixa de 25/09/2026" });
      await expect(dialog.getByText("Hoje: R$ 48.000,00 em 25/09/2026, na conta Banco do Brasil PF")).toBeVisible();
      await expect(dialog.getByRole("combobox", { name: "Receber na conta" })).toContainText("Banco do Brasil PF");
      await expectAccessible(page);
      await dialog.getByRole("combobox", { name: "Receber na conta" }).click();
      await page.getByRole("option", { name: /^Sicredi PJ/ }).click();
      const value = dialog.getByRole("textbox", { name: "Valor recebido" });
      await value.fill("");
      await value.pressSequentially("5000000");
      const date = dialog.getByRole("textbox", { name: "Data da baixa" });
      await date.fill("");
      await date.pressSequentially("03102026");
      await date.press("Enter");
      await expect(page.getByText("Baixa corrigida.")).toBeVisible();
      expect(body).toEqual({ account_id: ACCOUNT_ID, amount: 5_000_000, settled_on: "2026-10-03", version: 4 });
      await expect(table.getByRole("button", { name: "Editar a baixa de 25/09/2026" })).toBeFocused();
    });
  }

  test("below 1280 px the baixa block has Editar and Estornar side by side, 44 px tall", { tag: "@visual" }, async ({ page }, info) => {
    test.skip(info.project.name !== "mobile", "phone only");
    await open(page, `/financeiro/contas-a-receber/${TITLE_ID}`);
    const block = page.getByRole("list", { name: "Baixas da conta" });
    const edit = block.getByRole("button", { name: "Editar a baixa de 25/09/2026" });
    const reverse = block.getByRole("button", { name: "Estornar a baixa de 25/09/2026" });
    await expect(edit).toBeVisible();
    const [a, b] = [await edit.boundingBox(), await reverse.boundingBox()];
    expect(a && b && a.height >= 43.99 && b.height >= 43.99 && Math.abs(a.y - b.y) < 2 && a.x < b.x).toBe(true);
    await edit.click();
    await expect(page.getByRole("dialog", { name: "Editar a baixa de 25/09/2026" })).toBeVisible();
    await expectAccessible(page);
  });

  for (const { state, listed, account, field, keys, typed } of [
    { state: "saved", listed: accounts, account: bb, field: "Valor recebido", keys: "4500000", typed: "45.000,00" },
    {
      state: "removed",
      listed: [sicredi, caixa],
      account: { ...bb, deleted_at: "2026-10-20T12:00:00Z" },
      field: "Data da baixa",
      keys: "03102026",
      typed: "03/10/2026",
    },
  ]) {
    test(`AC-19: Atualizar leaves the focus in ${field} when the account is ${state}`, async ({ page }) => {
      let title = saleTitle;
      await open(page, `/financeiro/contas-a-receber/${TITLE_ID}?baixa=${SETTLEMENT_ID}`, {
        "GET /accounts": () => ({ status: 200, body: pageOf(listed) }),
        "GET /accounts/*": () => ({ status: 200, body: { data: account } }),
        "GET /titles/*": () => ({ status: 200, body: { data: title } }),
        "PATCH /settlements/*": () => {
          title = { ...saleTitle, version: 5, settlements: [{ ...settlement, amount: 4_700_000, net: 4_700_000, settled_on: "2026-09-28" }] };
          return {
            status: 409,
            body: { error: { code: "conflict", message: "Esta conta foi alterada por outra pessoa. Atualize e tente de novo." } },
          };
        },
      });
      const dialog = page.getByRole("dialog", { name: /^Editar a baixa de/ });
      const date = dialog.getByRole("textbox", { name: "Data da baixa" });
      await expect(date).toBeVisible();
      await expect(dialog.getByRole("textbox", { name: "Valor recebido" })).toHaveCount(state === "saved" ? 1 : 0);
      await date.fill("");
      await date.pressSequentially("01102026");
      await dialog.getByRole("button", { name: "Salvar" }).click();
      await dialog.getByRole("button", { name: "Atualizar" }).click();
      await expect(date).toHaveValue("28/09/2026");
      const focused = dialog.getByRole("textbox", { name: field });
      await expect(focused).toBeFocused();
      if (state === "removed") await page.keyboard.press("ControlOrMeta+a");
      await page.keyboard.type(keys);
      await expect(focused).toHaveValue(typed);
    });
  }

  test("opens from the extrato's Editar a baixa (?baixa=)", async ({ page }, info) => {
    test.skip(info.project.name !== "desktop", "desktop only");
    await open(page, `/financeiro/contas-a-receber/${TITLE_ID}?baixa=${SETTLEMENT_ID}`);
    await expect(page.getByRole("dialog", { name: "Editar a baixa de 25/09/2026" })).toBeVisible();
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
        return { status: 200, body: { data: { ...manual, amount: 58_000, version: 1 } } };
      },
    });
    await page.getByRole("button", { name: "Ações do lançamento Conta de energia" }).first().click();
    await page.getByRole("menuitem", { name: "Editar" }).click();
    await page.waitForURL(`**/financeiro/lancamentos/${TX_ID}/editar?voltar=*`);
    const value = page.getByRole("textbox", { name: "Valor" });
    await expect(value).toBeFocused();
    await expect(page.getByText("Para trocar saída por entrada, remova o lançamento e lance de novo.")).toBeVisible();
    await expectAccessible(page);
    await value.fill("");
    await value.pressSequentially("58000");
    await value.press("Enter");
    await expect(page.getByText("Lançamento corrigido.")).toBeVisible();
    await page.waitForURL("**/financeiro/lancamentos");
    expect(body).toEqual({ version: 0, amount: 58_000 });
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
    await expect(page.getByRole("combobox", { name: "Sai da conta" })).toContainText("Sicredi PJ");
    await expect(page.getByRole("combobox", { name: "Entra na conta" })).toContainText("Caixa");
    await expectAccessible(page);
    await page.getByRole("combobox", { name: "Entra na conta" }).click();
    await page.getByRole("option", { name: /^Banco do Brasil PF/ }).click();
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Transferência corrigida.")).toBeVisible();
    expect(body).toEqual({ version: 0, to_account_id: BB_ID });
  });
});
