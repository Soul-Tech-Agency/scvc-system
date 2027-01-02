import { expect, test, type Page } from "@playwright/test";

import {
  ACCOUNT_ID,
  EXPENSE_ID,
  INCOME_ID,
  PARTNER_ID,
  SETTLEMENT_ID,
  TITLE_ID,
  aCategory,
  aSettlement,
  aTitle,
  anAccount,
  anInstallment,
} from "@/features/finance/test/factories";
import { aCompany, aPartner, errorBody, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { applyFilters, openFilters } from "./support/phone-filters";
import {
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const SOY_ID = "01960000-0000-7000-8000-0000000001a2";
const RECEIVABLE_ID = "01960000-0000-7000-8000-0000000001a3";
const PURCHASE_ID = "01960000-0000-7000-8000-000000000201";

const energy = aTitle({
  overdue: true,
  next_due_on: "2026-10-02",
  installments: [anInstallment({ due_on: "2026-10-02", overdue: true })],
});
const soy = aTitle({
  id: SOY_ID,
  description: "Compra de Soja em 14/10/2026",
  partner_name: "João da Silva",
  category_name: "Compra de grão",
  category_system_key: "grain_purchase",
  origin: "purchase",
  origin_id: PURCHASE_ID,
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
  settlements: [aSettlement({ id: SETTLEMENT_ID, settled_on: "2026-11-13" })],
});
const threeOpen = aTitle({
  id: "01960000-0000-7000-8000-0000000001a4",
  description: "Adubo em três vezes",
  amount: 900_000,
  open_amount: 900_000,
  next_due_on: "2026-11-10",
  installments: [
    anInstallment({ number: 1, due_on: "2026-11-10", amount: 300_000, open: 300_000 }),
    anInstallment({ number: 2, due_on: "2026-12-10", amount: 300_000, open: 300_000 }),
    anInstallment({ number: 3, due_on: "2027-01-09", amount: 300_000, open: 300_000 }),
  ],
});
const reverted = aTitle({
  id: "01960000-0000-7000-8000-0000000001a5",
  description: "Compra de Milho em 02/10/2026",
  origin: "purchase",
  origin_id: PURCHASE_ID,
  origin_status: "reverted",
  amount: 1_098_000,
  settled_amount: 1_098_000,
  open_amount: 0,
  status: "settled",
  has_settlements: true,
  next_due_on: null,
  installments: [
    anInstallment({ number: 1, due_on: "2026-11-13", amount: 1_098_000, settled: 1_098_000, open: 0, status: "settled" }),
  ],
  settlements: [aSettlement({ id: "01960000-0000-7000-8000-0000000001b2", settled_on: "2026-11-13" })],
});
const receivable = aTitle({
  id: RECEIVABLE_ID,
  kind: "receivable",
  description: "Venda de Soja em 14/10/2026",
  partner_name: "Cooperativa Sul",
  category_name: "Venda de grão",
  category_id: INCOME_ID,
  origin: "sale",
  origin_id: "01960000-0000-7000-8000-000000000301",
  origin_status: "priced",
  amount: 12_000_000,
  settled_amount: 7_800_000,
  open_amount: 4_200_000,
  status: "partial",
  has_settlements: true,
  next_due_on: "2026-12-10",
  installments: [
    anInstallment({ number: 1, due_on: "2026-11-10", amount: 7_800_000, settled: 7_800_000, open: 0, status: "settled" }),
    anInstallment({ number: 2, due_on: "2026-12-10", amount: 4_200_000, open: 4_200_000 }),
  ],
  settlements: [aSettlement({ id: "01960000-0000-7000-8000-0000000001b3", title_id: RECEIVABLE_ID, amount: 7_800_000, net: 7_800_000, settled_on: "2026-11-10" })],
});
const all = [energy, soy, threeOpen, reverted, receivable];

function money(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
    "GET /accounts/*": () => ({ status: 200, body: { data: anAccount() } }),
    "GET /categories": (request) => {
      const kind = new URL(request.url()).searchParams.get("kind");
      return {
        status: 200,
        body: pageOf(
          kind === "income"
            ? [aCategory({ id: INCOME_ID, name: "Venda de grão", kind: "income" })]
            : [aCategory(), aCategory({ id: INCOME_ID, name: "Venda de grão", kind: "income" })],
        ),
      };
    },
    "GET /categories/*": () => ({ status: 200, body: { data: aCategory() } }),
    "GET /partners": () => ({ status: 200, body: pageOf([aPartner({ id: PARTNER_ID, name: "CPFL" })]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: aPartner({ id: PARTNER_ID, name: "CPFL" }) } }),
    "GET /titles": (request) => {
      const query = new URL(request.url()).searchParams;
      const kind = query.get("kind");
      const rows = all.filter((title) => title.kind === kind);
      const totals = { open_amount: 1_282_000, overdue_amount: 184_000 };
      if (query.get("status") === "overdue" && query.get("per_page") === "1") {
        return { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 1, totals } } };
      }
      return { status: 200, body: { data: rows, meta: { page: 1, per_page: 20, total: rows.length, totals } } };
    },
    "GET /titles/*": (_request, [id]) => ({
      status: 200,
      body: { data: all.find((title) => title.id === id) ?? energy },
    }),
    ...extra,
  };
}

async function open(page: Page, path: string, handlers: Handlers = money(), companyId = owner.id) {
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

test.describe("Contas a pagar and a receber: the lists", () => {
  test("lists the row actions in the spec's order and says why a generated conta is not removed", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/contas-a-pagar");

    await page.getByRole("button", { name: "Ações da conta Compra de Soja em 14/10/2026" }).click();
    const items = page.getByRole("menu").getByRole("menuitem");
    await expect(items).toHaveText([
      "Ver conta",
      "Dar baixa",
      "Editar",
      "Ver origem",
      "Ver histórico",
      "Dívida perdoada pelo credor",
      "Remover" + "Vem de uma compra: desfaça a compra.",
    ]);
    await expect(page.getByRole("menuitem", { name: "Dar baixa em Compra de Soja em 14/10/2026" })).toBeVisible();
    await expect(page.getByRole("menuitem", { name: "Ver origem" })).toHaveAttribute(
      "href",
      `/comercial/compras/${PURCHASE_ID}`,
    );
    await expect(page.getByRole("menuitem", { name: /Remover/ })).toHaveAttribute("aria-disabled", "true");
    await waitForAnimations(page);
    await page.mouse.move(0, 0);
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
  });

  test("sets the filters from the attention strip and from the situation", { tag: "@visual" }, async ({ page }) => {
    const queries: string[] = [];
    await open(
      page,
      "/financeiro/contas-a-pagar",
      money({
        "GET /titles": (request) => {
          const query = new URL(request.url()).searchParams;
          queries.push(query.toString());
          const totals = { open_amount: 1_282_000, overdue_amount: 184_000 };
          if (query.get("status") === "overdue" && query.get("per_page") === "1") {
            return { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 3, totals } } };
          }
          return { status: 200, body: { data: [energy], meta: { page: 1, per_page: 20, total: 1, totals } } };
        },
      }),
    );

    await expect(page.getByRole("heading", { level: 2, name: "Contas que precisam de você" })).toBeVisible();
    await expect(page.getByText("3 contas a pagar estão vencidas, num total de R$ 1.840,00.")).toBeVisible();
    await expect(page.getByText("Em aberto R$ 12.820,00 · Vencido R$ 1.840,00 (na única conta do filtro)")).toBeVisible();
    await page.mouse.move(0, 0);
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByRole("button", { name: "Ver vencidas" }).click();
    await expect(page).toHaveURL(/situacao=overdue/);
    if (isPhone(page)) {
      // On a phone the state is shown as the phone-only chip of the bar.
      await expect(page.getByRole("button", { name: /Situação: Vencidas/ })).toBeVisible();
    } else {
      await expect(page.getByRole("combobox", { name: "Situação: Vencidas" })).toBeVisible();
    }
    await expect(page.getByText(/estão vencidas/)).toHaveCount(0);
    await expect.poll(() => queries.some((query) => query.includes("status=overdue") && query.includes("per_page=20"))).toBe(true);

    const filters = await openFilters(page);
    await filters.getByRole("combobox", { name: "Situação: Vencidas" }).click();
    await expect(page.getByRole("option")).toHaveText(["Em aberto", "Vencidas", "Pagas", "Estornadas", "Todas"]);
    await page.getByRole("option", { name: "Pagas" }).click();
    await applyFilters(page);
    await expect(page.getByText(/\(na única conta do filtro\)/)).toHaveCount(0);
    await expectAccessible(page);
  });

  test("offers the origins of each kind in the origin filter", async ({ page }) => {
    await open(page, "/financeiro/contas-a-receber");

    await expect(page.getByRole("heading", { level: 1, name: "Contas a receber" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Nova conta a receber" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-receber/nova",
    );
    if (isPhone(page)) {
      await page.getByRole("button", { name: /^Filtros/ }).click();
      await page.getByRole("dialog", { name: "Filtros" }).getByRole("combobox", { name: "Origem: Todas" }).click();
    } else {
      await page.getByRole("button", { name: /^Mais filtros/ }).click();
      await page.getByRole("dialog", { name: "Mais filtros" }).getByRole("combobox", { name: "Origem: Todas" }).click();
    }
    await expect(page.getByRole("option")).toHaveText(["Todas", "Manual", "Venda", "Fixação", "Retirada", "Acerto entre companhias"]);
    await page.keyboard.press("Escape");
  });

  test("offers the origins of a pagar, the employee payment included", async ({ page }) => {
    await open(page, "/financeiro/contas-a-pagar");

    await expect(page.getByRole("heading", { level: 1, name: "Contas a pagar" })).toBeVisible();
    if (isPhone(page)) {
      await page.getByRole("button", { name: /^Filtros/ }).click();
      await page.getByRole("dialog", { name: "Filtros" }).getByRole("combobox", { name: "Origem: Todas" }).click();
    } else {
      await page.getByRole("button", { name: /^Mais filtros/ }).click();
      await page.getByRole("dialog", { name: "Mais filtros" }).getByRole("combobox", { name: "Origem: Todas" }).click();
    }
    await expect(page.getByRole("option")).toHaveText([
      "Todas",
      "Manual",
      "Compra de grão",
      "Frete",
      "Compra de insumos",
      "Comissão de corretagem",
      "Imposto retido",
      "Pagamento a funcionário",
      "Acerto entre companhias",
    ]);
    await page.keyboard.press("Escape");
  });

  test("explains the period of due dates and keeps the situation words of a receber", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/contas-a-receber?periodo=hoje");

    const filters = await openFilters(page);
    await filters.getByRole("button", { name: "Vencimento: Hoje" }).click();
    await expect(page.getByText("Mostra as contas com alguma parcela que vence no período.")).toBeVisible();
    await page.keyboard.press("Escape");
    await filters.getByRole("combobox", { name: "Situação: Em aberto" }).click();
    await expect(page.getByRole("option")).toHaveText(["Em aberto", "Vencidas", "Recebidas", "Estornadas", "Todas"]);
    await page.keyboard.press("Escape");
    await expectAccessible(page);
  });

  test("shows the conta of one origin even when it is settled", async ({ page }) => {
    const queries: URLSearchParams[] = [];
    await open(
      page,
      `/financeiro/contas-a-pagar?origem=purchase&origem_id=${PURCHASE_ID}`,
      money({
        "GET /titles": (request) => {
          const query = new URL(request.url()).searchParams;
          queries.push(query);
          const totals = { open_amount: 0, overdue_amount: 0 };
          return { status: 200, body: { data: [reverted], meta: { page: 1, per_page: 20, total: 1, totals } } };
        },
      }),
    );

    await expect(page.getByRole("button", { name: /Só esta origem: Compra de grão/ })).toBeVisible();
    await expect
      .poll(() =>
        queries.some(
          (query) =>
            query.get("per_page") === "20" &&
            query.get("origin") === "purchase" &&
            query.get("origin_id") === PURCHASE_ID &&
            query.get("status") === null,
        ),
      )
      .toBe(true);
  });

  test("tells a company with no conta at all from one with everything paid", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      "/financeiro/contas-a-pagar",
      money({
        "GET /titles": () => ({
          status: 200,
          body: {
            data: [],
            meta: { page: 1, per_page: 20, total: 0, totals: { open_amount: 0, overdue_amount: 0 } },
          },
        }),
      }),
    );

    await expect(page.getByRole("heading", { name: "Nenhuma conta a pagar ainda" })).toBeVisible();
    await expect(
      page.getByText("As contas a pagar nascem das compras de grão, dos insumos e dos fretes, ou você registra uma à mão."),
    ).toBeVisible();
    await expectAccessible(page);
  });

  test("closes the page to a member without title:read", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/contas-a-pagar", { ...money(), "GET /titles": () => ({ status: 403, body: errorBody("forbidden", "Sem permissão.") }) });

    await expect(page.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeVisible();
    await expectAccessible(page);
  });
});

test.describe("Uma conta: baixa and estorno", () => {
  test("gives a partial baixa on a parcela with juros, multa and desconto", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await open(
      page,
      `/financeiro/contas-a-pagar/${SOY_ID}`,
      money({
        "POST /settlements": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: aSettlement() } };
        },
      }),
    );

    await page.getByRole("button", { name: "Dar baixa na parcela 2" }).click();
    const dialog = page.getByRole("dialog", { name: "Dar baixa em Compra de Soja em 14/10/2026" });
    await expect(dialog.getByText("João da Silva · conta a pagar")).toBeVisible();
    await expect(dialog.getByText("Parcela 2 de 2 · vence 13/12/2026 · falta R$ 10.980,00")).toBeVisible();
    await expect(dialog.getByRole("combobox", { name: "Parcela" })).toHaveCount(0);
    await expect(dialog.getByRole("textbox", { name: "Valor pago" })).toBeFocused();

    await dialog.getByRole("textbox", { name: "Valor pago" }).fill("7.980,00");
    await expect(dialog.getByText("Falta R$ 3.000,00 nesta parcela.")).toBeVisible();
    await expect(dialog.getByRole("textbox", { name: "Valor pago" })).toHaveAccessibleDescription(
      /Falta R\$\s3\.000,00 nesta parcela\./,
    );
    await dialog.getByRole("button", { name: /Juros, multa ou desconto/ }).click();
    await dialog.getByRole("textbox", { name: "Juros e multa" }).fill("120,00");
    await dialog.getByRole("textbox", { name: "Desconto", exact: true }).fill("20,00");
    await dialog.getByRole("textbox", { name: "Motivo dos juros ou do desconto" }).fill("Combinado com o produtor");
    await expect(dialog.getByText("Sai da conta Sicredi Principal: R$ 8.080,00").first()).toBeVisible();
    await page.mouse.move(0, 0);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    if (isPhone(page)) {
      const confirm = await dialog.getByRole("button", { name: "Dar baixa", exact: true }).boundingBox();
      const cancel = await dialog.getByRole("button", { name: "Cancelar" }).boundingBox();
      expect(confirm?.y ?? 0).toBeLessThan(cancel?.y ?? 0);
    }

    await dialog.getByRole("button", { name: "Dar baixa", exact: true }).click();
    await expect(page.getByText("Baixa registrada.")).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Parcelas" })).toBeFocused();
    expect(body).toMatchObject({
      title_id: SOY_ID,
      installment_number: 2,
      account_id: ACCOUNT_ID,
      amount: 798_000,
      interest: 12_000,
      discount: 2_000,
      version: 3,
    });
  });

  test("asks for the parcela when several are open and follows its owed value", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/financeiro/contas-a-pagar/${threeOpen.id}`);

    await page.getByRole("button", { name: "Dar baixa", exact: true }).click();
    const dialog = page.getByRole("dialog", { name: "Dar baixa em Adubo em três vezes" });
    const parcela = dialog.getByRole("combobox", { name: "Parcela" });
    await expect(parcela).toContainText("1 · vence 10/11/2026 · falta R$ 3.000,00");
    await expect(dialog.getByRole("textbox", { name: "Valor pago" })).toHaveValue("3.000,00");
    await parcela.click();
    await expect(page.getByRole("option")).toHaveCount(3);
    await page.getByRole("option", { name: /^3 · vence 09\/01\/2027/ }).click();
    await expect(parcela).toContainText("3 · vence 09/01/2027");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("fills the value of the parcela chosen until it is typed, and then keeps what was typed", async ({ page }) => {
    const uneven = aTitle({
      ...threeOpen,
      installments: [
        anInstallment({ number: 1, due_on: "2026-11-10", amount: 300_000, open: 300_000 }),
        anInstallment({ number: 2, due_on: "2026-12-10", amount: 600_000, open: 600_000 }),
      ],
    });
    let body: unknown = null;
    await open(
      page,
      `/financeiro/contas-a-pagar/${uneven.id}`,
      money({
        "GET /titles/*": () => ({ status: 200, body: { data: uneven } }),
        "POST /settlements": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: aSettlement() } };
        },
      }),
    );

    await page.getByRole("button", { name: "Dar baixa", exact: true }).click();
    const dialog = page.getByRole("dialog", { name: "Dar baixa em Adubo em três vezes" });
    const parcela = dialog.getByRole("combobox", { name: "Parcela" });
    const value = dialog.getByRole("textbox", { name: "Valor pago" });
    await expect(value).toHaveValue("3.000,00");
    await parcela.click();
    await page.getByRole("option", { name: /^2 ·/ }).click();
    await expect(value).toHaveValue("6.000,00");

    await value.click();
    await page.keyboard.type("500,00");
    await expect(value).toHaveValue("500,00");
    await parcela.click();
    await page.getByRole("option", { name: /^1 ·/ }).click();
    await expect(parcela).toContainText("1 · vence 10/11/2026");
    await expect(value).toHaveValue("500,00");

    await dialog.getByRole("button", { name: "Dar baixa", exact: true }).click();
    await expect(page.getByText("Baixa registrada.")).toBeVisible();
    expect(body).toMatchObject({ installment_number: 1, amount: 50_000 });
  });

  test("refuses a value above what is owed and a baixa that takes nothing out of the account", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/financeiro/contas-a-pagar/${SOY_ID}`);

    await page.getByRole("button", { name: "Dar baixa", exact: true }).click();
    const dialog = page.getByRole("dialog", { name: "Dar baixa em Compra de Soja em 14/10/2026" });
    const value = dialog.getByRole("textbox", { name: "Valor pago" });
    await value.fill("10.980,01");
    await dialog.getByRole("button", { name: "Dar baixa", exact: true }).click();
    await expect(value).toHaveAccessibleDescription(/O valor não pode passar do que falta: R\$\s10\.980,00\./);
    await expect(value).toBeFocused();

    await value.fill("100,00");
    await dialog.getByRole("button", { name: /Juros, multa ou desconto/ }).click();
    await dialog.getByRole("textbox", { name: "Desconto", exact: true }).fill("100,00");
    await dialog.getByRole("textbox", { name: "Motivo dos juros ou do desconto" }).fill("Combinado com o produtor");
    await dialog.getByRole("button", { name: "Dar baixa", exact: true }).click();
    await expect(value).toHaveAccessibleDescription(/O valor que sai da conta precisa ser maior que zero\./);
    await expect(dialog.getByText(/Sai da conta Sicredi Principal: R\$\s0,00/).first()).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("lands the API's refusal of an exceeded parcela under the value", async ({ page }) => {
    await open(
      page,
      `/financeiro/contas-a-pagar/${SOY_ID}`,
      money({
        "POST /settlements": () => ({
          status: 422,
          body: errorBody("settlement_exceeds_installment", "O valor passa do que falta pagar desta parcela."),
        }),
      }),
    );

    await page.getByRole("button", { name: "Dar baixa", exact: true }).click();
    const dialog = page.getByRole("dialog", { name: "Dar baixa em Compra de Soja em 14/10/2026" });
    await dialog.getByRole("button", { name: "Dar baixa", exact: true }).click();
    await expect(dialog.getByRole("textbox", { name: "Valor pago" })).toHaveAccessibleDescription(
      /O valor passa do que falta pagar desta parcela\./,
    );
    await expect(dialog).toBeVisible();
  });

  test("uses the words of a receber in the dialog and in the page", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/financeiro/contas-a-receber/${RECEIVABLE_ID}`);

    await expect(page.getByRole("heading", { level: 1, name: "Venda de Soja em 14/10/2026" })).toBeVisible();
    await expect(page.getByText("A receber", { exact: true })).toBeVisible();
    await expect(page.getByText("Receber de", { exact: true })).toBeVisible();
    await expect(page.getByText("Recebido", { exact: true }).first()).toBeVisible();
    await expect(page.getByText("O que entra na conta é o valor, mais juros e multa, menos o desconto.")).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Dar baixa", exact: true }).click();
    const dialog = page.getByRole("dialog", { name: "Dar baixa em Venda de Soja em 14/10/2026" });
    await expect(dialog.getByText("Cooperativa Sul · conta a receber")).toBeVisible();
    await expect(dialog.getByRole("combobox", { name: "Receber na conta" })).toBeVisible();
    await expect(dialog.getByRole("textbox", { name: "Valor recebido" })).toHaveValue("42.000,00");
    await expect(dialog.getByText("Entra na conta Sicredi Principal: R$ 42.000,00").first()).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("estorna a baixa after confirming and moves the focus to the baixas", async ({ page }) => {
    let reversed = false;
    await open(
      page,
      `/financeiro/contas-a-pagar/${SOY_ID}`,
      money({
        "GET /titles/*": () => ({
          status: 200,
          body: { data: reversed ? { ...soy, settlements: [], has_settlements: false } : soy },
        }),
        "DELETE /settlements/*": () => {
          reversed = true;
          return { status: 200, body: { data: aSettlement() } };
        },
      }),
    );

    await page.getByRole("button", { name: "Estornar a baixa de 13/11/2026" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Estornar a baixa de 13/11/2026?" });
    await expect(dialog).toContainText(
      "A baixa é desfeita e o lançamento dela sai da conta Sicredi Principal. A parcela 1 volta a ficar em aberto. A baixa continua no registro de alterações.",
    );
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    await dialog.getByRole("textbox", { name: "Motivo do estorno" }).fill("Lançada em duplicidade.");
    await dialog.getByRole("button", { name: "Estornar baixa" }).click();
    await expect(page.getByText("Baixa estornada.")).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Baixas" })).toBeFocused();
    await expect(page.getByText("Nenhuma baixa nesta conta.")).toBeVisible();
  });

  test("says what happens after the estorno of a conta kept by an undone operation", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/financeiro/contas-a-pagar/${reverted.id}`);

    await expect(
      page.getByText(
        "A compra foi desfeita no estoque, mas esta conta já tinha baixa e foi mantida. Estorne as baixas dela para fechar a conta.",
      ),
    ).toBeVisible();
    await expect(page.getByRole("link", { name: "Ver a compra" })).toHaveAttribute(
      "href",
      `/comercial/compras/${PURCHASE_ID}`,
    );
    await page.getByRole("button", { name: "Estornar a baixa de 13/11/2026" }).click();
    await expect(page.getByRole("alertdialog")).toContainText("A operação desta conta foi desfeita: quando não houver mais baixa, a conta fica estornada, sem nada em aberto.");
    expect(await wcagViolations(page)).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(page.getByRole("alertdialog")).toHaveCount(0);
    await expectAccessible(page);
  });

  test("shows the settled conta with its situation and no baixa button", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/financeiro/contas-a-pagar/${reverted.id}`);

    await expect(page.getByRole("button", { name: "Dar baixa", exact: true })).toHaveCount(0);
    await expect(page.getByRole("button", { name: /^Dar baixa na parcela/ })).toHaveCount(0);
    await expectAccessible(page);
  });
});

test.describe("Conta: the form", () => {
  test("splits the total into parcelas, shows what is missing, and asks for the right sum", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    await open(
      page,
      `/financeiro/contas-a-pagar/nova?parceiro=${PARTNER_ID}`,
      money({
        "POST /titles": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: energy } };
        },
      }),
    );

    await page.getByRole("textbox", { name: "Descrição" }).fill("Adubo em três vezes");
    await page.getByRole("combobox", { name: "Categoria" }).click();
    await page.getByRole("option", { name: "Energia" }).click();
    await page.getByRole("textbox", { name: "Valor total" }).fill("1.000,00");
    await page.getByRole("textbox", { name: "Dividir em" }).fill("3");
    await page.getByRole("textbox", { name: "A partir de" }).fill("10/11/2026");
    await page.getByRole("button", { name: "Dividir" }).click();

    await expect(page.getByRole("textbox", { name: "Vencimento da parcela 1" })).toBeFocused();
    await expect(page.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("333,34");
    await expect(page.getByRole("textbox", { name: "Valor da parcela 2" })).toHaveValue("333,33");
    await expect(page.getByRole("textbox", { name: "Vencimento da parcela 3" })).toHaveValue("09/01/2027");
    await expect(page.getByText("Soma das parcelas: R$ 1.000,00 de R$ 1.000,00").first()).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("textbox", { name: "Valor da parcela 3" }).fill("300,00");
    await expect(page.getByText("Faltam R$ 33,33 para fechar o valor.").first()).toBeVisible();
    await page.getByRole("button", { name: "Registrar conta a pagar" }).click();
    await expect(page.getByText("A soma das parcelas deve ser igual a R$ 1.000,00.")).toBeVisible();
    expect(body).toBeNull();
    await expect(page.locator("div[data-invalid='true'][tabindex='-1']")).toBeFocused();
    await expectAccessible(page);

    await page.getByRole("textbox", { name: "Valor da parcela 3" }).fill("340,00");
    await expect(page.getByText("Passam R$ 6,67 do valor.").first()).toBeVisible();
    await page.getByRole("textbox", { name: "Valor da parcela 3" }).fill("333,33");
    await page.getByRole("button", { name: "Registrar conta a pagar" }).click();
    await expect(page.getByText("Conta a pagar registrada.")).toBeVisible();
    expect(body).toMatchObject({
      kind: "payable",
      partner_id: PARTNER_ID,
      category_id: EXPENSE_ID,
      installments: [
        { due_on: "2026-11-10", amount: 33_334 },
        { due_on: "2026-12-10", amount: 33_333 },
        { due_on: "2027-01-09", amount: 33_333 },
      ],
    });
  });

  test("puts the rows in due-date order when a date loses focus", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/financeiro/contas-a-pagar/nova?parceiro=${PARTNER_ID}`);

    await page.getByRole("textbox", { name: "Valor total" }).fill("1.000,00");
    await page.getByRole("button", { name: "Adicionar parcela" }).click();
    await page.getByRole("textbox", { name: "Vencimento da parcela 2" }).fill("01/01/2027");
    await page.getByRole("textbox", { name: "Vencimento da parcela 1" }).fill("01/03/2027");
    await page.getByRole("textbox", { name: "Valor da parcela 1" }).focus();
    await expect(page.getByRole("textbox", { name: "Vencimento da parcela 1" })).toHaveValue("01/01/2027");
    await expect(page.getByRole("textbox", { name: "Vencimento da parcela 2" })).toHaveValue("01/03/2027");
    await expectAccessible(page);
  });

  test("registers a conta a receber with its own words", async ({ page }) => {
    let body: unknown = null;
    await open(
      page,
      "/financeiro/contas-a-receber/nova",
      money({
        "POST /titles": (request) => {
          body = request.postDataJSON();
          return { status: 201, body: { data: receivable } };
        },
      }),
    );

    await expect(page.getByRole("heading", { level: 1, name: "Nova conta a receber" })).toBeVisible();
    await page.getByRole("combobox", { name: "Receber de" }).click();
    await page.getByRole("option", { name: /^CPFL/ }).click();
    await page.getByRole("textbox", { name: "Descrição" }).fill("Venda no balcão");
    await page.getByRole("combobox", { name: "Categoria" }).click();
    await expect(page.getByRole("option")).toHaveText(["Venda de grão", "Cadastrar categoria"]);
    await page.getByRole("option", { name: "Venda de grão" }).click();
    await page.getByRole("textbox", { name: "Valor total" }).fill("500,00");
    await page.getByRole("button", { name: "Registrar conta a receber" }).click();
    await expect(page.getByText("Conta a receber registrada.")).toBeVisible();
    expect(body).toMatchObject({ kind: "receivable", partner_id: PARTNER_ID, category_id: INCOME_ID });
  });

  test("registers another conta, keeping the category and moving the focus to the description", { tag: "@visual" }, async ({ page }) => {
    const bodies: unknown[] = [];
    await open(
      page,
      `/financeiro/contas-a-pagar/nova?parceiro=${PARTNER_ID}`,
      money({
        "POST /titles": (request) => {
          bodies.push(request.postDataJSON());
          return { status: 201, body: { data: energy } };
        },
      }),
    );

    await page.getByRole("textbox", { name: "Descrição" }).fill("Energia de setembro");
    await page.getByRole("combobox", { name: "Categoria" }).click();
    await page.getByRole("option", { name: "Energia" }).click();
    await page.getByRole("textbox", { name: "Valor total" }).fill("1.840,00");
    await page.getByRole("button", { name: "Registrar e cadastrar outra" }).click();

    await expect(page.getByRole("textbox", { name: "Descrição" })).toBeFocused();
    await expect(page.getByRole("textbox", { name: "Descrição" })).toHaveValue("");
    await expect(page.getByRole("textbox", { name: "Valor total" })).toHaveValue("");
    await expect(page.getByRole("combobox", { name: "Categoria" })).toContainText("Energia");
    expect(bodies).toHaveLength(1);
    await expectAccessible(page);
  });

  test("keeps the total of a generated conta and lets the parcelas move", { tag: "@visual" }, async ({ page }) => {
    let body: unknown = null;
    const generated = aTitle({
      id: "01960000-0000-7000-8000-0000000001a6",
      description: "Frete do ticket 48213",
      origin: "freight",
      origin_id: "01960000-0000-7000-8000-0000000001c1",
      origin_status: "registered",
      amount: 540_000,
      open_amount: 540_000,
      installments: [anInstallment({ due_on: "2026-11-20", amount: 540_000, open: 540_000 })],
    });
    await open(
      page,
      `/financeiro/contas-a-pagar/${generated.id}/editar`,
      money({
        "GET /titles/*": () => ({ status: 200, body: { data: generated } }),
        "PATCH /titles/*": (request) => {
          body = request.postDataJSON();
          return { status: 200, body: { data: generated } };
        },
      }),
    );

    await expect(
      page.getByText(
        "Esta conta vem de um frete. O valor total é o da operação e não muda. Você pode mudar a descrição, a categoria e a divisão em parcelas.",
      ),
    ).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Valor total" })).toHaveCount(0);
    await expect(page.getByText("Pagar a", { exact: true })).toBeVisible();
    await expect(page.getByText("CPFL", { exact: true })).toBeVisible();
    await page.getByRole("textbox", { name: "Vencimento da parcela 1" }).fill("25/11/2026");
    await expect(page.getByText("Soma das parcelas: R$ 5.400,00 de R$ 5.400,00").first()).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Alterações salvas.")).toBeVisible();
    expect(body).toEqual({ installments: [{ due_on: "2026-11-25", amount: 540_000 }], version: 3 });
  });

  test("asks to reload when the conta changed meanwhile and says the typing is lost", { tag: "@visual" }, async ({ page }) => {
    await open(
      page,
      `/financeiro/contas-a-pagar/${TITLE_ID}/editar`,
      money({
        "PATCH /titles/*": () => ({
          status: 409,
          body: errorBody("conflict", "A conta foi alterada por outra pessoa."),
        }),
      }),
    );

    await page.getByRole("textbox", { name: "Descrição" }).fill("Energia de outubro");
    await page.getByRole("button", { name: "Salvar" }).click();
    const alert = page.getByRole("alert").filter({ hasText: "A conta foi alterada por outra pessoa." });
    await expect(alert).toContainText("Ao atualizar, o que você digitou se perde.");
    await expect(alert).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows the edit form read-only to a member without title:update", { tag: "@visual" }, async ({ page }) => {
    const reader = aCompany({
      id: "c-reader",
      membership: { member_id: "m-reader", role: "restricted", permissions: ["title:read"], effective_permissions: ["title:read"] },
    });
    await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}/editar`, {
      ...money(),
      ...signedIn({ companies: [reader] }),
    }, reader.id);

    await expect(page.getByRole("heading", { level: 1, name: "Energia de setembro" })).toBeVisible();
    await expect(page.getByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeVisible();
    await expect(page.locator("main").getByRole("textbox")).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Voltar" })).toBeVisible();
    await expectAccessible(page);
  });
});
