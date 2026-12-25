import { expect, test, type Page } from "@playwright/test";

import {
  ACCOUNT_ID,
  CASH_ID,
  aCashBox,
  aCategory,
  aReportLine,
  aTransaction,
  anAccount,
  someSettings,
} from "@/features/finance/test/factories";
import { pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import {
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const accounts = [anAccount(), aCashBox(), anAccount({ id: "a3", name: "Itaú Reserva", balance: -480_000 })];
const categories = [
  aCategory({ id: "g", name: "Compra de grão", system_key: "grain_purchase" }),
  aCategory(),
  aCategory({ id: "r", name: "Outras receitas", kind: "income" }),
];
const transactions = [
  aTransaction({
    id: "t1",
    description: "Pagamento Compra de Soja",
    origin: "settlement",
    title_id: "title1",
    amount: 1_098_000,
  }),
  aTransaction({
    id: "t2",
    description: "Transferência para o caixa",
    origin: "transfer",
    category_id: null,
    category_name: null,
    counterpart_account_id: CASH_ID,
    counterpart_account_name: "Caixa da balança",
    amount: 500_000,
  }),
  aTransaction({ id: "t3" }),
  aTransaction({
    id: "t4",
    direction: "in",
    description: "Depósito de venda no balcão",
    amount: 230_000,
    category_name: "Outras receitas",
  }),
];
const report = [
  aReportLine({ category_id: "g", category_name: "Compra de grão", due: 4_392_000, done: 2_196_000 }),
  aReportLine({ category_id: "e", category_name: "Energia", due: 184_000, done: 0 }),
  aReportLine({ category_id: "s", category_name: "Venda de grão", kind: "income", due: 12_000_000, done: 7_800_000 }),
];

function finance(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf(accounts) }),
    "GET /accounts/*": (_request, [id]) => ({
      status: 200,
      body: { data: accounts.find((account) => account.id === id) ?? anAccount() },
    }),
    "GET /transactions": () => ({ status: 200, body: pageOf(transactions, 20) }),
    "GET /categories": (request) => {
      const kind = new URL(request.url()).searchParams.get("kind");
      return { status: 200, body: pageOf(kind ? categories.filter((each) => each.kind === kind) : categories) };
    },
    "GET /finance/reports/categories": () => ({ status: 200, body: { data: report } }),
    "GET /finance/settings": () => ({
      status: 200,
      body: { data: someSettings({ drying_cleaning_fee_per_sack: null }) },
    }),
    "GET /withdrawals": () => ({ status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 3 } } }),
    ...extra,
  };
}

async function openAs(page: Page, path: string, handlers: Handlers = finance()) {
  await storeActiveCompany(page, owner.id);
  const calls = await mockApi(page, handlers);
  await page.goto(path);
  return calls;
}

async function expectAccessible(page: Page) {
  await page.mouse.move(0, 0);
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test.describe("Contas e caixa", () => {
  test("lists the accounts with the total and opens the removal dialog", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/financeiro/contas");

    await expect(page).toHaveTitle("Contas e caixa · SCVC Sistemas");
    await expect(page.getByRole("heading", { level: 1, name: "Contas e caixa" })).toBeVisible();
    await expect(page.getByText("3 contas · Saldo total R$ 128.400,00")).toBeVisible();
    await expect(page.getByText("−R$ 4.800,00").first()).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Ações da conta Caixa da balança" }).first().click();
    await expect(page.getByRole("menuitem", { name: /Remover/ })).toHaveAttribute("aria-disabled", "true");
    await page.keyboard.press("Escape");
  });

  test("restores a removed account", { tag: "@visual" }, async ({ page }) => {
    let removed = [
      { ...anAccount({ id: "a4", name: "Itaú Antigo", balance: 0, deleted_at: "2026-12-20T15:00:00Z" }), version: 4 },
      { ...aCashBox({ id: "a5", name: "Caixa antigo", balance: -480_000, deleted_at: "2026-11-03T15:00:00Z" }), version: 2 },
    ];
    let body: unknown = null;
    await openAs(
      page,
      "/financeiro/contas",
      finance({
        "GET /accounts/*": (_request, [id]) => ({
          status: 200,
          body: id === "removed" ? pageOf(removed) : { data: anAccount() },
        }),
        "POST /accounts/*/restore": (request, [id]) => {
          body = request.postDataJSON();
          removed = removed.filter((account) => account.id !== id);
          return { status: 200, body: { data: anAccount({ id, name: "Itaú Antigo", balance: 0 }) } };
        },
      }),
    );

    await page.getByRole("link", { name: "Contas removidas" }).click();
    await expect(page).toHaveURL(/\/financeiro\/contas\/removidas$/);
    await expect(page).toHaveTitle("Contas removidas · SCVC Sistemas");
    await expect(page.getByText("2 contas")).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Restaurar a conta Itaú Antigo" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Restaurar a conta Itaú Antigo?" });
    await expect(dialog).toBeVisible();
    await expectAccessible(page);
    await dialog.getByRole("button", { name: "Restaurar" }).click();

    await expect(page.getByText("Conta restaurada.")).toBeVisible();
    await expect(page.getByText("1 conta", { exact: true })).toBeVisible();
    await expect(page.getByRole("heading", { level: 1, name: "Contas removidas" })).toBeFocused();
    expect(body).toEqual({ version: 4 });
  });

  for (const menu of ["closed", "open"] as const) {
    test(`fits the accounts and the removed accounts at 768 px with the menu ${menu}`, async ({ page }) => {
      await page.setViewportSize({ width: 768, height: 1024 });
      const removed = [
        { ...anAccount({ id: "a4", name: "Itaú Antigo", balance: 0, deleted_at: "2026-12-20T15:00:00Z" }), version: 4 },
        { ...aCashBox({ id: "a5", name: "Caixa antigo", balance: -480_000, deleted_at: "2026-11-03T15:00:00Z" }), version: 2 },
      ];
      await openAs(
        page,
        "/financeiro/contas",
        finance({ "GET /accounts/*": () => ({ status: 200, body: pageOf(removed) }) }),
      );
      const rightEdges = (selector: string) =>
        page.locator(selector).evaluateAll((all) => all.map((each) => Math.round(each.getBoundingClientRect().right)));

      if (menu === "open") await page.getByRole("button", { name: "Abrir ou fechar o menu" }).click();
      await expect(page.getByRole("link", { name: "Nova conta" })).toBeVisible();
      await expect(page.locator("[data-slot=sidebar-gap]")).toHaveCSS("width", menu === "open" ? "256px" : "48px");
      const actions = await rightEdges("main a[data-slot=button]");
      expect(actions).toHaveLength(3);
      expect.soft(Math.max(...actions), `header actions end at ${actions.join(", ")}`).toBeLessThanOrEqual(744);

      await page.getByRole("link", { name: "Contas removidas" }).click();
      await expect(page.getByText("2 contas")).toBeVisible();
      const columns = await rightEdges("main thead th");
      expect.soft(Math.max(...columns), `columns end at ${columns.join(", ")}`).toBeLessThanOrEqual(744);
      expect.soft(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    });
  }

  test("registers a caixa", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await openAs(
      page,
      "/financeiro/contas/nova",
      finance({
        "POST /accounts": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: aCashBox() } };
        },
      }),
    );

    await expect(page.getByRole("heading", { level: 1, name: "Nova conta" })).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Nome" })).toBeFocused();
    await page.getByRole("button", { name: "Cadastrar conta" }).click();
    await expect(page.getByText("Informe o nome da conta.")).toBeVisible();
    await expectAccessible(page);

    await page.getByText("Caixa", { exact: true }).click();
    await expect(page.getByRole("textbox", { name: "Código do banco" })).toHaveCount(0);
    await page.getByRole("textbox", { name: "Nome" }).fill("Caixa da balança");
    await page.getByRole("button", { name: "Cadastrar conta" }).click();
    await expect(page.getByText("Conta cadastrada.")).toBeVisible();
    await page.waitForURL("**/financeiro/contas");
    expect(body).toMatchObject({ name: "Caixa da balança", kind: "cash", opening_balance: 0 });
  });

  test("shows a used account with its type locked and its opening correctable by the owner", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/financeiro/contas/${ACCOUNT_ID}`);

    await expect(page.getByRole("heading", { level: 1, name: "Sicredi Principal" })).toBeVisible();
    await expect(page.getByText("O tipo não muda depois do primeiro lançamento.")).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Saldo inicial", exact: true })).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Lançamentos", () => {
  test("shows the extrato of the month and of one account", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/financeiro/lancamentos");

    await expect(page).toHaveTitle("Lançamentos · SCVC Sistemas");
    await expect(page.getByText("4 lançamentos")).toBeVisible();
    await expect(page.getByText("Manual · Outras despesas").first()).toBeVisible();
    await expect(page.getByRole("link", { name: "Transferência para Caixa da balança" }).first()).toBeVisible();
    await expectAccessible(page);

    await page.goto(`/financeiro/lancamentos?conta=${ACCOUNT_ID}`);
    await expect(page.getByText("Conta: Sicredi Principal · Saldo atual R$ 120.000,00")).toBeVisible();
    await expectAccessible(page);
  });

  test("registers a saída in an account", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await openAs(
      page,
      `/financeiro/lancamentos/novo?tipo=saida&conta=${ACCOUNT_ID}`,
      finance({
        "POST /transactions": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: aTransaction() } };
        },
      }),
    );

    await expect(page.getByRole("heading", { level: 1, name: "Novo lançamento" })).toBeVisible();
    await expect(page.getByRole("combobox", { name: "Conta" })).toContainText("Sicredi Principal");
    await page.getByRole("button", { name: "Registrar saída" }).click();
    await expect(page.getByText("Informe o valor.")).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("textbox", { name: "Valor" }).fill("38,00");
    await page.getByRole("textbox", { name: "Descrição" }).fill("Tarifa bancária");
    await page.getByRole("combobox", { name: "Categoria" }).click();
    await page.getByRole("option", { name: "Energia" }).click();
    await page.getByRole("button", { name: "Registrar saída" }).click();
    await expect(page.getByText("Saída registrada.")).toBeVisible();
    expect(body).toMatchObject({
      account_id: ACCOUNT_ID,
      direction: "out",
      amount: 3_800,
      description: "Tarifa bancária",
    });
  });

  test("shows the transfer fields", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, `/financeiro/lancamentos/novo?tipo=transferencia&conta=${ACCOUNT_ID}`);

    await expect(page.getByRole("combobox", { name: "Sai da conta" })).toContainText("Sicredi Principal");
    await expect(page.getByRole("textbox", { name: "Descrição" })).toHaveValue("Transferência entre contas");
    await expectAccessible(page);
  });
});

test.describe("Categorias", () => {
  test("lists the categories and opens the dialog of a new one", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/financeiro/categorias");

    await expect(page).toHaveTitle("Categorias · SCVC Sistemas");
    await expect(page.getByText("Do sistema").first()).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Nova categoria" }).click();
    const dialog = page.getByRole("dialog", { name: "Nova categoria" });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("textbox", { name: "Nome" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(page.getByRole("button", { name: "Nova categoria" })).toBeFocused();
  });
});

test.describe("Resumo por categoria", () => {
  test("shows the despesas and receitas of the month", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/financeiro/resumo-por-categoria");

    await expect(page).toHaveTitle("Resumo por categoria · SCVC Sistemas");
    await expect(page.getByRole("heading", { level: 2, name: "Despesas" })).toBeVisible();
    await expect(page.getByText("Recebido menos pago no período: R$ 56.040,00")).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Configurações do financeiro", () => {
  test("asks before setting the fee while retiradas wait", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await openAs(
      page,
      "/financeiro/configuracoes",
      finance({
        "PATCH /finance/settings": (request) => {
          body = request.postDataJSON();
          return { status: 200, body: { data: someSettings() } };
        },
      }),
    );

    await expect(page).toHaveTitle("Configurações do financeiro · SCVC Sistemas");
    await expect(
      page.getByText("A taxa de secagem e limpeza ainda não foi definida. As retiradas esperam por ela."),
    ).toBeVisible();
    await expect(
      page.getByText("3 retiradas estão esperando a taxa. Ao salvar, elas são cobradas com essa taxa."),
    ).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("textbox", { name: /^Taxa de secagem e limpeza por saca/ }).fill("3,00");
    await page.locator("form").filter({ has: page.getByRole("textbox", { name: /^Taxa de secagem e limpeza por saca/ }) }).getByRole("button", { name: "Salvar" }).click();
    const dialog = page.getByRole("alertdialog", { name: /Definir a taxa de R\$\s3,00 por saca\?/ });
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Definir taxa" }).click();
    await expect(page.getByText("Taxa definida.")).toBeVisible();
    expect(body).toEqual({ drying_cleaning_fee_per_sack: 300 });
  });
});
