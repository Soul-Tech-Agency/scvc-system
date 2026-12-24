import { expect, test, type Page } from "@playwright/test";

import {
  ACCOUNT_ID,
  CASH_ID,
  EXPENSE_ID,
  INCOME_ID,
  aCashBox,
  aCategory,
  aReportLine,
  aTransaction,
  anAccount,
  someSettings,
} from "@/features/finance/test/factories";
import { aCompany, errorBody, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import {
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const empty = anAccount({ id: "a-empty", name: "Poupança antiga", balance: 0, has_transactions: true });
const accounts = [anAccount(), aCashBox({ balance: 0 }), empty];
const categories = [
  aCategory({ id: "g", name: "Compra de grão", system_key: "grain_purchase" }),
  aCategory(),
  aCategory({ id: INCOME_ID, name: "Outras receitas", kind: "income" }),
];
const manual = aTransaction({ id: "t-manual", description: "Tarifa bancária" });
const settlement = aTransaction({
  id: "t-baixa",
  description: "Pagamento Compra de Soja",
  origin: "settlement",
  title_id: "title1",
  amount: 1_098_000,
});
const transfer = aTransaction({
  id: "t-transfer",
  description: "Transferência para o caixa",
  origin: "transfer",
  category_id: null,
  category_name: null,
  counterpart_account_id: CASH_ID,
  counterpart_account_name: "Caixa da balança",
  amount: 500_000,
});

function finance(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf(accounts) }),
    "GET /accounts/*": (_request, [id]) => ({
      status: 200,
      body: { data: accounts.find((account) => account.id === id) ?? anAccount() },
    }),
    "GET /transactions": () => ({ status: 200, body: pageOf([manual, settlement, transfer], 20) }),
    "GET /categories": (request) => {
      const kind = new URL(request.url()).searchParams.get("kind");
      return { status: 200, body: pageOf(kind ? categories.filter((each) => each.kind === kind) : categories) };
    },
    "GET /finance/reports/categories": () => ({
      status: 200,
      body: { data: [aReportLine({ done: 0, due: 0 })] },
    }),
    "GET /finance/settings": () => ({ status: 200, body: { data: someSettings() } }),
    "GET /withdrawals": () => ({ status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 0 } } }),
    ...extra,
  };
}

async function open(page: Page, path: string, handlers: Handlers = finance(), companyId = owner.id) {
  await storeActiveCompany(page, companyId);
  const calls = await mockApi(page, handlers);
  await page.goto(path);
  await waitForHydration(page);
  return calls;
}

async function expectAccessible(page: Page) {
  await page.mouse.move(0, 0);
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

function isPhone(page: Page): boolean {
  return (page.viewportSize()?.width ?? 1280) < 768;
}

test.describe("Contas e caixa: menu, removal, and states", () => {
  test("lists the row actions in the spec's order and keeps them 44 px high on a phone", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/contas");

    await page.getByRole("button", { name: "Ações da conta Caixa da balança" }).click();
    const items = page.getByRole("menu").getByRole("menuitem");
    await expect(items).toHaveText(["Ver lançamentos", "Transferir", "Editar", "Ver histórico", "Remover"]);
    await waitForAnimations(page);
    if (isPhone(page)) {
      for (const item of await items.all()) {
        const box = await item.boundingBox();
        expect(box?.height ?? 0).toBeGreaterThanOrEqual(43.5);
      }
    }
    await page.mouse.move(0, 0);
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
  });

  test("keeps the disabled removal focusable and says why", async ({ page }) => {
    await open(page, "/financeiro/contas");

    await page.getByRole("button", { name: "Ações da conta Sicredi Principal" }).focus();
    await page.keyboard.press("Enter");
    const remove = page.getByRole("menuitem", { name: /Remover/ });
    await expect(remove).toHaveAttribute("aria-disabled", "true");
    await expect(remove).toHaveAccessibleDescription("Zere o saldo antes.");
    await page.keyboard.press("End");
    await expect(remove).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("menu")).toBeVisible();
    await expect(page.getByRole("alertdialog")).toHaveCount(0);
  });

  test("removes an account with a zero balance and returns the focus to the heading", { tag: "@visual" }, async ({ page }) => {
    let removed = false;
    await open(
      page,
      "/financeiro/contas",
      finance({
        "GET /accounts": () => ({ status: 200, body: pageOf(removed ? [anAccount()] : accounts) }),
        "DELETE /accounts/*": () => {
          removed = true;
          return { status: 200, body: { data: aCashBox() } };
        },
      }),
    );

    await page.getByRole("button", { name: "Ações da conta Caixa da balança" }).click();
    await page.getByRole("menuitem", { name: "Remover" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Remover a conta Caixa da balança?" });
    await expect(dialog).toBeVisible();
    await expect(
      dialog.getByText(
        "Ela sai da lista de contas. Só é possível com o saldo zerado. Os lançamentos que ela teve continuam no histórico. Esta ação não pode ser desfeita.",
      ),
    ).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);

    await dialog.getByRole("button", { name: "Remover" }).click();
    await expect(page.getByText("Conta removida.")).toBeVisible();
    await expect(dialog).toHaveCount(0);
    await expect(page.getByRole("heading", { level: 1, name: "Contas e caixa" })).toBeFocused();
    await expect(page.getByRole("link", { name: "Caixa da balança" })).toHaveCount(0);
  });

  test("shows the refusal for a balance inside the dialog with the way out", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      "/financeiro/contas",
      finance({
        "DELETE /accounts/*": () => ({
          status: 422,
          body: errorBody("account_has_balance", "A conta ainda tem saldo. Zere o saldo para removê-la."),
        }),
      }),
    );

    await page.getByRole("button", { name: "Ações da conta Caixa da balança" }).click();
    await page.getByRole("menuitem", { name: "Remover" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Remover a conta Caixa da balança?" });
    await dialog.getByRole("button", { name: "Remover" }).click();

    await expect(dialog.getByText("A conta ainda tem saldo. Zere o saldo para removê-la.")).toBeVisible();
    await expect(
      dialog.getByText("Zere o saldo com uma transferência ou um lançamento e tente de novo."),
    ).toBeVisible();
    await expect(dialog.getByRole("link", { name: "Ver lançamentos" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows the empty state with the way to register the first account", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/contas", finance({ "GET /accounts": () => ({ status: 200, body: pageOf([]) }) }));

    await expect(page.getByRole("heading", { name: "Nenhuma conta cadastrada" })).toBeVisible();
    await expect(
      page.getByText(
        "Cadastre as contas bancárias, os caixas e os cartões da companhia. As baixas, as transferências e os lançamentos usam essas contas.",
      ),
    ).toBeVisible();
    await expect(page.getByRole("link", { name: "Cadastrar conta" }).first()).toHaveAttribute(
      "href",
      "/financeiro/contas/nova",
    );
    await expectAccessible(page);
  });

  test("shows the list without the actions to a member who may only read", { tag: "@visual" }, async ({ page }) => {
    const reader = aCompany({
      id: "c-reader",
      membership: { member_id: "m-reader", role: "restricted", permissions: ["account:read"], effective_permissions: ["account:read"] },
    });
    await open(
      page,
      "/financeiro/contas",
      { ...finance(), ...signedIn({ companies: [reader] }) },
      reader.id,
    );

    await expect(page.getByRole("heading", { level: 1, name: "Contas e caixa" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Nova conta" })).toHaveCount(0);
    await page.getByRole("button", { name: "Ações da conta Caixa da balança" }).click();
    await expect(page.getByRole("menu").getByRole("menuitem")).toHaveText(["Ver"]);
    await page.keyboard.press("Escape");
    await expectAccessible(page);
  });

  test("closes the page to a member without account:read", { tag: "@visual" }, async ({ page }) => {
    const nobody = aCompany({
      id: "c-nobody",
      membership: { member_id: "m-nobody", role: "restricted", permissions: ["category:read"], effective_permissions: ["category:read"] },
    });
    await open(
      page,
      "/financeiro/contas",
      { ...finance(), ...signedIn({ companies: [nobody] }) },
      nobody.id,
    );

    await expect(page.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Conta: the form", () => {
  test("registers a bank account with a negative opening balance", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await open(
      page,
      "/financeiro/contas/nova",
      finance({
        "POST /accounts": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: anAccount() } };
        },
      }),
    );

    await page.getByRole("textbox", { name: "Nome" }).fill("Itaú Reserva");
    await page.getByRole("textbox", { name: "Código do banco" }).fill("341");
    await page.getByRole("textbox", { name: "Agência" }).fill("0911");
    await page.getByRole("textbox", { name: "Número da conta" }).fill("55012-3");
    await page.getByRole("textbox", { name: "Saldo inicial", exact: true }).fill("4.800,00");
    await page.getByRole("checkbox", { name: "Saldo negativo" }).check();
    await page.getByRole("textbox", { name: "Data do saldo inicial" }).fill("01/10/2026");
    await expectAccessible(page);

    await page.getByRole("button", { name: "Cadastrar conta" }).click();
    await expect(page.getByText("Conta cadastrada.")).toBeVisible();
    expect(body).toEqual({
      name: "Itaú Reserva",
      kind: "bank",
      bank: { bank_code: "341", branch: "0911", number: "55012-3" },
      opening_balance: -480_000,
      opening_on: "2026-10-01",
    });
  });

  test("asks for the three bank fields of a bank account", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/contas/nova");

    await page.getByRole("textbox", { name: "Nome" }).fill("Itaú Reserva");
    await page.getByRole("button", { name: "Cadastrar conta" }).click();

    await expect(page.getByText("Informe o código do banco.")).toBeVisible();
    await expect(page.getByText("Informe a agência.")).toBeVisible();
    await expect(page.getByText("Informe o número da conta.")).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Código do banco" })).toBeFocused();
    await expectAccessible(page);
  });

  test("puts a name already in use under Nome and focuses it", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      "/financeiro/contas/nova",
      finance({
        "POST /accounts": () => ({
          status: 409,
          body: errorBody("account_name_in_use", "Já existe uma conta ou um cartão com este nome nesta companhia."),
        }),
      }),
    );

    await page.getByText("Caixa", { exact: true }).click();
    await page.getByRole("textbox", { name: "Nome" }).fill("Caixa da balança");
    await page.getByRole("button", { name: "Cadastrar conta" }).click();

    const name = page.getByRole("textbox", { name: "Nome" });
    await expect(name).toHaveAccessibleDescription(/Já existe uma conta ou um cartão com este nome nesta companhia\./);
    await expect(name).toBeFocused();
    await expectAccessible(page);
  });

  test("lets the opening of an account with no lançamento change and shows the caixa without bank", { tag: "@visual" }, async ({
    page,
  }) => {
    await open(page, `/financeiro/contas/${CASH_ID}`);

    await expect(page.getByRole("heading", { level: 1, name: "Caixa da balança" })).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Código do banco" })).toHaveCount(0);
    await expect(page.getByRole("textbox", { name: "Saldo inicial", exact: true })).toBeEditable();
    await expect(page.getByRole("button", { name: "Remover conta" })).toBeVisible();
    await expectAccessible(page);
  });

  test("shows the account read-only to a member who may only read", { tag: "@visual" }, async ({ page }) => {
    const reader = aCompany({
      id: "c-reader",
      membership: { member_id: "m-reader", role: "restricted", permissions: ["account:read"], effective_permissions: ["account:read"] },
    });
    await open(
      page,
      `/financeiro/contas/${ACCOUNT_ID}`,
      { ...finance(), ...signedIn({ companies: [reader] }) },
      reader.id,
    );

    await expect(page.getByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeVisible();
    await expect(page.locator("main").getByRole("textbox")).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Voltar" })).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Lançamentos: filters, removal, and states", () => {
  test("filters by direction and puts it in the address", { tag: "@visual" }, async ({ page }) => {
    const queries: string[] = [];
    await open(
      page,
      "/financeiro/lancamentos",
      finance({
        "GET /transactions": (request) => {
          queries.push(new URL(request.url()).search);
          return { status: 200, body: pageOf([manual, settlement, transfer], 20) };
        },
      }),
    );

    if (isPhone(page)) {
      await page.getByRole("button", { name: /^Filtros/ }).click();
      const sheet = page.getByRole("dialog", { name: "Filtros" });
      await expect(sheet).toBeVisible();
      await sheet.getByRole("combobox", { name: "Sentido: Todos" }).click();
      await page.getByRole("option", { name: "Saídas" }).click();
      expect(await wcagViolations(page)).toEqual([]);
      await sheet.getByRole("button", { name: "Aplicar" }).click();
      await expect(page.getByRole("button", { name: /^Filtros/ })).toBeFocused();
    } else {
      await page.getByRole("combobox", { name: "Sentido: Todos" }).click();
      await page.getByRole("option", { name: "Saídas" }).click();
    }

    await expect(page).toHaveURL(/sentido=out/);
    await expect.poll(() => queries.at(-1)).toContain("direction=out");
    await expect.poll(() => queries.at(-1)).toMatch(/from=\d{4}-\d{2}-01/);
    await expect(page.getByRole("button", { name: "Limpar filtros" })).toBeVisible();
    await page.getByRole("button", { name: "Limpar filtros" }).click();
    await expect(page).not.toHaveURL(/sentido=/);
    await expectAccessible(page);
  });

  test("shows the extrato with the balance column only for one account", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/lancamentos");
    if (!isPhone(page)) {
      await expect(page.getByRole("columnheader", { name: "Saldo" })).toHaveCount(0);
      await expect(page.getByRole("columnheader", { name: "Entrada" })).toBeVisible();
      await expect(page.getByRole("columnheader", { name: "Saída" })).toBeVisible();
    }

    await page.goto(`/financeiro/lancamentos?conta=${ACCOUNT_ID}`);
    await expect(page.getByText("Conta: Sicredi Principal · Saldo atual R$ 120.000,00")).toBeVisible();
    if (isPhone(page)) {
      await expect(page.getByText(/^Saldo R\$/).first()).toBeVisible();
    } else {
      await expect(page.getByRole("columnheader", { name: "Saldo" })).toBeVisible();
    }
    await expectAccessible(page);
  });

  test("removes a manual lançamento and returns the focus to the heading", { tag: "@visual" }, async ({ page }) => {
    let removed = false;
    await open(
      page,
      "/financeiro/lancamentos",
      finance({
        "GET /transactions": () => ({
          status: 200,
          body: pageOf(removed ? [settlement, transfer] : [manual, settlement, transfer], 20),
        }),
        "DELETE /transactions/*": () => {
          removed = true;
          return { status: 200, body: { data: manual } };
        },
      }),
    );

    await page.getByRole("button", { name: "Ações do lançamento Tarifa bancária" }).click();
    await page.getByRole("menuitem", { name: "Remover" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Remover o lançamento «Tarifa bancária»?" });
    await expect(
      dialog.getByText("Ele sai do extrato e o saldo da conta volta ao que era. Esta ação não pode ser desfeita."),
    ).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Remover" }).click();

    await expect(page.getByText("Lançamento removido.")).toBeVisible();
    await expect(page.getByRole("heading", { level: 1, name: "Lançamentos" })).toBeFocused();
  });

  test("names both sides when removing a transfer and refuses a baixa's lançamento", async ({ page }) => {
    await open(page, "/financeiro/lancamentos");

    await page.getByRole("button", { name: "Ações do lançamento Transferência para o caixa" }).click();
    await page.getByRole("menuitem", { name: "Remover" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Remover a transferência?" });
    await expect(dialog).toContainText("Os dois lados saem: a saída de Sicredi Principal e a entrada em Caixa da balança.");
    await dialog.getByRole("button", { name: "Cancelar" }).click();
    await expect(page.getByRole("button", { name: "Ações do lançamento Transferência para o caixa" })).toBeFocused();

    await page.getByRole("button", { name: "Ações do lançamento Pagamento Compra de Soja" }).click();
    const remove = page.getByRole("menuitem", { name: /Remover/ });
    await expect(remove).toHaveAttribute("aria-disabled", "true");
    await expect(remove).toHaveAccessibleDescription("Vem de uma baixa: estorne a baixa na conta.");
  });

  test("shows the empty month and the empty filter with their ways out", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      "/financeiro/lancamentos",
      finance({ "GET /transactions": () => ({ status: 200, body: pageOf([], 20) }) }),
    );

    await expect(page.getByRole("heading", { name: "Nenhum lançamento neste período" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Mudar o período" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Novo lançamento" }).first()).toBeVisible();
    await expectAccessible(page);

    await page.goto("/financeiro/lancamentos?sentido=in");
    await expect(page.getByRole("heading", { name: "Nada encontrado" })).toBeVisible();
    await expect(
      page.getByText(
        "Nenhum lançamento corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
      ),
    ).toBeVisible();
    await expectAccessible(page);
  });

  test("shows the kind chooser alone before a kind is picked", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/lancamentos/novo");

    await expect(page.getByText("Escolha o tipo de lançamento para continuar.")).toBeVisible();
    await expect(page.getByRole("radio", { name: "Entrada" })).not.toBeChecked();
    await expect(page.getByRole("radio", { name: "Saída" })).not.toBeChecked();
    await expect(page.getByRole("textbox", { name: "Valor" })).toHaveCount(0);
    await expectAccessible(page);
  });

  test("registers another entrada keeping the kind and the account", { tag: "@visual" }, async ({ page }) => {
    const bodies: unknown[] = [];
    await open(
      page,
      `/financeiro/lancamentos/novo?tipo=entrada&conta=${ACCOUNT_ID}`,
      finance({
        "POST /transactions": (request) => {
          bodies.push(request.postDataJSON());
          return { status: 201, body: { data: aTransaction() } };
        },
      }),
    );

    await page.getByRole("textbox", { name: "Valor" }).fill("2.300,00");
    await page.getByRole("textbox", { name: "Descrição" }).fill("Depósito de venda no balcão");
    await page.getByRole("combobox", { name: "Categoria" }).click();
    await page.getByRole("option", { name: /Outras receitas/ }).click();
    await expect(page.getByRole("textbox", { name: "Valor" })).toHaveAccessibleDescription(/Saldo da conta: R\$\s120\.000,00/);
    await expect(page.getByText("O saldo inicial desta conta é de 01/10/2026.")).toBeVisible();

    await page.getByRole("button", { name: "Registrar e adicionar outro" }).click();
    await expect(page.getByText("Entrada registrada.", { exact: true }).first()).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Valor" })).toBeFocused();
    await expect(page.getByRole("textbox", { name: "Valor" })).toHaveValue("");
    await expect(page.getByRole("radio", { name: "Entrada" })).toBeChecked();
    expect(bodies).toHaveLength(1);
    expect(bodies[0]).toMatchObject({
      account_id: ACCOUNT_ID,
      direction: "in",
      amount: 230_000,
      category_id: INCOME_ID,
    });
    await expectAccessible(page);
  });

  test("asks for the destination account of a transfer", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/financeiro/lancamentos/novo?tipo=transferencia&conta=${ACCOUNT_ID}`);

    await page.getByRole("textbox", { name: "Valor" }).fill("100,00");
    await page.getByRole("button", { name: "Transferir" }).click();

    await expect(page.getByText("Escolha a conta de destino.")).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Categorias: dialogs and states", () => {
  test("renames a system category with its explanation and keeps the type read-only", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await open(
      page,
      "/financeiro/categorias",
      finance({
        "PATCH /categories/*": (request) => {
          body = request.postDataJSON();
          return { status: 200, body: { data: categories[0] } };
        },
      }),
    );

    await page.getByRole("button", { name: "Ações da categoria Compra de grão" }).click();
    await page.getByRole("menuitem", { name: "Renomear" }).click();
    const dialog = page.getByRole("dialog", { name: "Renomear a categoria Compra de grão" });
    await expect(dialog.getByText("Só o nome muda. O tipo não pode ser alterado.")).toBeVisible();
    await expect(
      dialog.getByText(
        "Esta categoria é usada pelo sistema nas contas que ele gera. Você pode mudar o nome, mas não removê-la.",
      ),
    ).toBeVisible();
    await expect(dialog.getByRole("textbox", { name: "Nome" })).toBeFocused();
    await expect(dialog.getByRole("radio")).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);

    await dialog.getByRole("textbox", { name: "Nome" }).fill("Compra de soja e milho");
    await dialog.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Alterações salvas.")).toBeVisible();
    await expect(dialog).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Ações da categoria Compra de grão" })).toBeFocused();
    expect(body).toEqual({ name: "Compra de soja e milho" });
  });

  test("refuses a name in use under Nome without closing the dialog", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      "/financeiro/categorias",
      finance({
        "POST /categories": () => ({
          status: 409,
          body: errorBody("category_name_in_use", "Já existe uma categoria com este nome nesta companhia."),
        }),
      }),
    );

    await page.getByRole("button", { name: "Nova categoria" }).click();
    const dialog = page.getByRole("dialog", { name: "Nova categoria" });
    await dialog.getByRole("textbox", { name: "Nome" }).fill("Energia");
    await dialog.getByText("Despesa", { exact: true }).click();
    await dialog.getByRole("button", { name: "Cadastrar categoria" }).click();

    const name = dialog.getByRole("textbox", { name: "Nome" });
    await expect(name).toHaveAccessibleDescription(/Já existe uma categoria com este nome nesta companhia\./);
    await expect(name).toBeFocused();
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("blocks the removal of a system category and explains the refusal for use", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      "/financeiro/categorias",
      finance({
        "DELETE /categories/*": () => ({
          status: 422,
          body: errorBody("category_in_use", "A categoria é usada por contas ou lançamentos."),
        }),
      }),
    );

    await page.getByRole("button", { name: "Ações da categoria Compra de grão" }).click();
    const blocked = page.getByRole("menuitem", { name: /Remover/ });
    await expect(blocked).toHaveAttribute("aria-disabled", "true");
    await expect(blocked).toHaveAccessibleDescription("Usada pelo sistema.");
    await page.keyboard.press("Escape");

    await page.getByRole("button", { name: "Ações da categoria Energia" }).click();
    await page.getByRole("menuitem", { name: "Remover" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Remover a categoria Energia?" });
    await dialog.getByRole("button", { name: "Remover" }).click();
    await expect(dialog.getByText("A categoria é usada por contas ou lançamentos.")).toBeVisible();
    await expect(
      dialog.getByText("Mude a categoria das contas e dos lançamentos que a usam e tente de novo."),
    ).toBeVisible();
    await expect(dialog.getByRole("link", { name: "Ver contas desta categoria" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar?categoria=${EXPENSE_ID}&situacao=todas`,
    );
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("filters by kind and shows the empty filter", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/categorias");

    await page.getByRole("combobox", { name: "Tipo: Todos" }).click();
    await page.getByRole("option", { name: "Receitas" }).click();
    await expect(page).toHaveURL(/tipo=income/);
    await expect(page.getByText("Outras receitas").first()).toBeVisible();
    await expect(page.getByText("Compra de grão")).toHaveCount(0);
    await expectAccessible(page);

    await page.goto("/financeiro/categorias?tipo=expense");
    await expect(page.getByText("Energia").first()).toBeVisible();
  });
});

test.describe("Resumo por categoria: states", () => {
  test("invites to change the period when nothing happened", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/resumo-por-categoria");

    await expect(page.getByRole("heading", { name: "Nada neste período" })).toBeVisible();
    await expect(
      page.getByText("Nenhuma conta venceu e nada foi pago ou recebido neste período. Escolha outro período."),
    ).toBeVisible();
    await page.getByRole("button", { name: "Mudar o período" }).click();
    await expect(page.getByRole("radiogroup", { name: "Período" })).toBeVisible();
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
  });

  test("keeps the quiet categories in the list and hides the difference when nothing was done", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      "/financeiro/resumo-por-categoria",
      finance({
        "GET /finance/reports/categories": () => ({
          status: 200,
          body: {
            data: [
              aReportLine({ category_name: "Energia", due: 184_000, done: 0 }),
              aReportLine({ category_id: "q", category_name: "Combustível", due: 0, done: 0 }),
            ],
          },
        }),
      }),
    );

    await expect(page.getByText("Combustível").first()).toBeVisible();
    await expect(page.getByText("Total das despesas").first()).toBeVisible();
    await expect(page.getByText("Recebido menos pago no período:")).toHaveCount(0);
    await expectAccessible(page);
  });
});

test.describe("Configurações do financeiro: read-only and conflict", () => {
  test("shows the values as text to a member who is not an owner", { tag: "@visual" }, async ({ page }) => {
    const clerk = aCompany({
      id: "c-clerk",
      membership: { member_id: "m-clerk", role: "restricted", permissions: [], effective_permissions: [] },
    });
    await open(
      page,
      "/financeiro/configuracoes",
      { ...finance(), ...signedIn({ companies: [clerk] }) },
      clerk.id,
    );

    await expect(page.getByText("Você pode ver estes valores, mas só um dono da companhia pode alterá-los.")).toBeVisible();
    await expect(page.getByText("R$ 3,00 por saca")).toBeVisible();
    await expect(page.getByText("R$ 10,00 por saca")).toBeVisible();
    await expect(page.getByRole("button", { name: "Salvar" })).toHaveCount(0);
    await expect(page.locator("main").getByRole("textbox")).toHaveCount(0);
    await expectAccessible(page);
  });

  test("saves only the markup without a question and says it was saved", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await open(
      page,
      "/financeiro/configuracoes",
      finance({
        "PATCH /finance/settings": (request) => {
          body = request.postDataJSON();
          return { status: 200, body: { data: someSettings({ withdrawal_markup_per_sack: 1_500 }) } };
        },
      }),
    );

    await page.getByRole("textbox", { name: /^Acréscimo na compra para retirada por saca/ }).fill("15,00");
    await page.locator("form").filter({ has: page.getByRole("textbox", { name: /^Acréscimo na compra para retirada por saca/ }) }).getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Alterações salvas.")).toBeVisible();
    expect(body).toEqual({ withdrawal_markup_per_sack: 1_500 });
    await expectAccessible(page);
  });

  test("asks for the markup and refuses an absurd value", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/configuracoes");

    const markup = page.getByRole("textbox", { name: /^Acréscimo na compra para retirada por saca/ });
    await markup.fill("");
    await page.locator("form").filter({ has: markup }).getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Informe o acréscimo. Use R$ 0,00 se não houver.")).toBeVisible();
    await markup.fill("99999999999999999");
    await expect(page.getByText("Informe um valor de até R$ 100.000.000.000,00.")).toBeVisible();
    await expectAccessible(page);
  });
});
