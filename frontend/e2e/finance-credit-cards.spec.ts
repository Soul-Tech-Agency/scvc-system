import { expect, test, type Page } from "@playwright/test";

import { CREDIT_CARDS_OFFERED } from "@/features/finance/lib/credit-cards";
import {
  CARD_BILL_ID,
  CARD_ID,
  CREDIT_CARD_ID,
  TITLE_ID,
  aCard,
  aCardBill,
  aCardBillLine,
  aCardBillPayment,
  aCategory,
  aCreditCard,
  aSettlement,
  aTitle,
  aTransaction,
  accountPageOf,
  anAccount,
  anInstallment,
} from "@/features/finance/test/factories";
import { aCardPayment } from "@/features/finance/shared-accounts/test/card-payment";
import { aPartner, pageOf } from "@/test/factories";
import { documentsOf } from "@/test/finance-documents/factories";

import { waitForAnimations, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

test.skip(!CREDIT_CARDS_OFFERED, "Credit cards are not offered: run it with playwright.credit-cards.config.ts.");

const BILL = "Fatura Cartão Exemplo, vence 05/11/2026";
const BILL_PATH = `/financeiro/contas-a-pagar/faturas/${CARD_BILL_ID}`;
const BILLS_PATH = `/financeiro/contas/cartoes/${CREDIT_CARD_ID}/faturas`;
const UNDO = "Estornar o pagamento de 04/11/2026";

const card = aCreditCard();
const bank = anAccount();
const cardAccount = aCard({ id: CARD_ID, name: "Conta do cartão", has_bills: true, balance: -150_000 });
const label = { id: "01960000-0000-7000-8000-0000000000e1", name: "Cartão Pessoa Exemplo", version: 1, created_at: "2026-01-01T12:00:00Z" };
const person = aPartner({ id: "01960000-0000-7000-8000-0000000000e2", name: "Pessoa Exemplo" });
const title = aTitle({ installments: [anInstallment()] });
const sharedPayment = aCardPayment();

function handlers(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: accountPageOf([bank, cardAccount]) }),
    "GET /accounts/*": () => ({ status: 200, body: { data: bank } }),
    "GET /card-labels": () => ({ status: 200, body: pageOf([label]) }),
    "GET /cards": () => ({ status: 200, body: pageOf([card]) }),
    "GET /cards/*": () => ({ status: 200, body: { data: card } }),
    "GET /cards/*/bills": () => ({ status: 200, body: pageOf([aCardBill()]) }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory()]) }),
    "GET /documents": () => ({ status: 200, body: pageOf([]) }),
    "GET /offered-accounts": () => ({ status: 200, body: pageOf([]) }),
    "GET /partners": () => ({ status: 200, body: pageOf([]) }),
    "GET /titles/*": () => ({ status: 200, body: { data: title } }),
    "GET /titles/*/documents": () => ({ status: 200, body: { data: documentsOf({ own: [], settlements: [] }) } }),
    ...extra,
  };
}

async function open(page: Page, path: string, extra: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  const calls = await mockApi(page, handlers(extra));
  await page.goto(path);
  await waitForHydration(page);
  return calls;
}

async function expectSound(page: Page) {
  await page.mouse.move(0, 0);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme });
    expect(await wcagViolations(page), colorScheme).toEqual([]);
  }
  await page.emulateMedia({ colorScheme: null });
}

test("registers a credit card after showing what can't be corrected, and lists it", async ({ page }) => {
  const sent: { body: unknown; key: string | undefined; company: string | undefined }[] = [];
  await open(page, "/financeiro/contas/cartoes/novo", {
    "POST /cards": (request) => {
      const headers = request.headers();
      sent.push({ body: request.postDataJSON(), key: headers["idempotency-key"], company: headers["x-company-id"] });
      return { status: 201, body: { data: card } };
    },
  });

  await page.getByRole("radio", { name: "Cartão de crédito" }).click();
  await page.getByRole("textbox", { name: "Nome" }).fill("Cartão Exemplo");
  await page.getByRole("textbox", { name: "Bandeira" }).fill("Bandeira Exemplo");
  await page.getByRole("textbox", { name: "4 últimos dígitos" }).fill("0000");
  await page.getByRole("combobox", { name: "Conta que paga a fatura" }).click();
  await expect(page.getByRole("option", { name: /Conta do cartão/ })).toHaveCount(0);
  await page.getByRole("option", { name: /Sicredi Principal/ }).click();
  await page.getByRole("textbox", { name: "Dia de fechamento" }).fill("25");
  await page.getByRole("textbox", { name: "Dia de vencimento" }).fill("5");
  await page.getByRole("textbox", { name: "Controlar a partir de" }).fill("01/01/2026");
  await page.getByRole("button", { name: "Adicionar fatura" }).click();
  const opening = page.getByRole("group", { name: "Fatura 1" });
  await opening.getByRole("textbox", { name: "Mês em que a fatura fecha" }).fill("01/2026");
  await opening.getByRole("textbox", { name: "Já devido nesta fatura" }).fill("100,00");
  await expectSound(page);

  await page.getByRole("button", { name: "Cadastrar cartão" }).click();
  const dialog = page.getByRole("alertdialog", { name: "Cadastrar Cartão Exemplo?" });
  await expect(dialog.getByText("Controlado a partir de 01/01/2026.")).toBeVisible();
  await expect(dialog.getByText(/^Total já devido: R\$\s100,00$/)).toBeVisible();
  expect(sent).toEqual([]);
  await expectSound(page);
  await dialog.getByRole("button", { name: "Cadastrar cartão" }).click();

  await expect(page).toHaveURL(/\/financeiro\/contas$/);
  expect(sent).toHaveLength(1);
  expect(sent[0].key).toBeTruthy();
  expect(sent[0].company).toBe(owner.id);
  expect(sent[0].body).toMatchObject({
    kind: "credit",
    credit: { closing_day: 25, due_day: 5, controlled_from: "2026-01-01", opening: [{ month: "2026-01", amount: 10_000 }] },
  });
  await expect(page.getByText("Cartão Exemplo").filter({ visible: true }).first()).toBeVisible();
  await expect(page.getByText(/Total devido nos cartões R\$\s1\.500,00/).filter({ visible: true })).toBeVisible();
  await expectSound(page);
});

test("opens a bill from the card's bills", async ({ page }) => {
  await open(page, BILLS_PATH, {
    "GET /card-bills/*": () => ({
      status: 200,
      body: {
        data: {
          bill: aCardBill(),
          lines: [aCardBillLine({ installments: 3 }), aCardBillLine({ entry_id: "reversed", reversed: true })],
          lines_restricted: false,
          payments: [],
          carries: [],
        },
      },
    }),
  });

  await expect(page.getByRole("heading", { level: 1, name: "Faturas Cartão Exemplo" })).toBeVisible();
  await expectSound(page);
  await page.getByRole("link", { name: /05\/11\/2026/ }).filter({ visible: true }).click();
  await expect(page).toHaveURL(new RegExp(`${BILL_PATH}$`));
  await expect(page.getByRole("heading", { level: 1, name: BILL })).toBeVisible();
  await expect(page.getByText("1 de 3").filter({ visible: true })).toBeVisible();
  await expect(page.getByText("Estornada", { exact: true }).filter({ visible: true })).toBeVisible();
  await expectSound(page);
});

test("pays a bill and undoes the payment", async ({ page }) => {
  let payments: ReturnType<typeof aCardBillPayment>[] = [];
  let undone = "";
  const sent: { body: unknown; key: string | undefined; company: string | undefined }[] = [];
  const paid = () => payments.some((payment) => !payment.reversed);
  await open(page, BILL_PATH, {
    "GET /card-bills/*": () => ({
      status: 200,
      body: {
        data: {
          bill: aCardBill(paid() ? { state: "paid", paid: 100_000, open_amount: 0 } : { state: "closed" }),
          lines: [aCardBillLine()],
          lines_restricted: false,
          payments,
          carries: [],
        },
      },
    }),
    "POST /card-bills/*/payments": (request) => {
      const headers = request.headers();
      sent.push({ body: request.postDataJSON(), key: headers["idempotency-key"], company: headers["x-company-id"] });
      payments = [aCardBillPayment({ amount: 100_000 })];
      return { status: 201, body: { data: payments[0] } };
    },
    "DELETE /card-bill-payments/*": (_request, [id]) => {
      undone = id;
      payments = [aCardBillPayment({ amount: 100_000, reversed: true })];
      return { status: 204 };
    },
  });

  await page.getByRole("button", { name: "Pagar fatura" }).click();
  const dialog = page.getByRole("dialog", { name: "Pagar fatura" });
  await expect(dialog.getByRole("combobox", { name: "Pagar com" })).toContainText("Sicredi Principal");
  await expect(dialog.getByRole("textbox", { name: "Valor do pagamento" })).toHaveValue("1.000,00");
  await expectSound(page);
  await dialog.getByRole("button", { name: "Pagar fatura" }).click();
  await expect(page.getByText("Pagamento da fatura registrado.")).toBeVisible();
  await expect(dialog).toHaveCount(0);
  expect(sent).toHaveLength(1);
  expect(sent[0].key).toBeTruthy();
  expect(sent[0].company).toBe(owner.id);
  expect(sent[0].body).toMatchObject({ account_id: bank.id, amount: 100_000, expected_open_amount: 100_000 });
  await expect(page.getByRole("button", { name: "Pagar fatura" })).toHaveCount(0);
  await expect(page.getByText("Nenhum documento neste pagamento.")).toBeVisible();
  await expectSound(page);

  await page.getByRole("button", { name: UNDO }).filter({ visible: true }).click();
  const confirm = page.getByRole("alertdialog", { name: `${UNDO}?` });
  await expect(confirm).toBeVisible();
  await expectSound(page);
  await confirm.getByRole("button", { name: "Estornar" }).click();
  await expect(page.getByText("Pagamento estornado.")).toBeVisible();
  expect(undone).toBe(payments[0].id);
  await expect(page.getByRole("button", { name: "Pagar fatura" })).toBeVisible();
});

function billsOf(request: { url: () => string }) {
  const query = new URL(request.url()).searchParams;
  const count = Number(query.get("installments"));
  return {
    status: 200,
    body: {
      data: {
        refused: false,
        reopened: [],
        bills: Array.from({ length: count }, (_, index) => ({
          installment: index + 1,
          month: `2026-0${index + 1}`,
          closes_on: `2026-0${index + 1}-25`,
          due_on: `2026-0${index + 2}-05`,
          amount: Number(query.get("amount")) / count,
          paid: false,
          open_amount: Number(query.get("amount")) / count,
          closed: false,
        })),
      },
    },
  };
}

test("registers a lançamento bought with a credit card", async ({ page }) => {
  let body: unknown = null;
  await open(page, "/financeiro/lancamentos/novo?tipo=saida", {
    "GET /cards/*/purchase-bills": billsOf,
    "GET /transactions": () => ({ status: 200, body: pageOf([]) }),
    "POST /transactions": (request) => {
      body = request.postDataJSON();
      return { status: 201, body: { data: aTransaction({ account_id: CARD_ID }) } };
    },
  });
  await page.getByRole("combobox", { name: "Pagar com" }).click();
  await page.getByRole("option", { name: /Cartão Exemplo/ }).click();
  await page.getByRole("textbox", { name: "Valor" }).fill("90,00");
  await page.getByRole("textbox", { name: "Descrição" }).fill("Peça");
  await page.getByRole("combobox", { name: "Categoria" }).click();
  await page.getByRole("option").first().click();
  await page.getByRole("textbox", { name: "Parcelas no cartão" }).fill("3");
  await expect(page.getByRole("list", { name: "Faturas da compra" }).getByRole("listitem")).toHaveCount(3);
  await expectSound(page);
  await page.getByRole("button", { name: "Registrar saída" }).click();
  await expect(page).toHaveURL(new RegExp(`conta=${CARD_ID}`));
  expect(body).toMatchObject({ account_id: CARD_ID, card_id: CREDIT_CARD_ID, installments: 3, amount: 9_000 });
});

test("says how a purchase already paid with a credit card is recorded", async ({ page }) => {
  await open(page, "/financeiro/compras-de-insumos/nova", {
    "GET /cards/*/purchase-bills": billsOf,
    "GET /products": () => ({ status: 200, body: pageOf([]) }),
  });
  await page.getByRole("textbox", { name: "Custo total do item 1" }).fill("90,00");
  await page.getByRole("radio", { name: "Já foi pago" }).click();
  await page.getByRole("combobox", { name: "Pago com" }).click();
  await page.getByRole("option", { name: /Cartão Exemplo/ }).click();
  await page.getByRole("textbox", { name: "Parcelas no cartão" }).fill("2");
  await expect(page.getByRole("list", { name: "Faturas da compra" }).getByRole("listitem")).toHaveCount(2);
  await expect(page.getByText(/nasce já paga com o cartão Cartão Exemplo: R\$\s90,00 entram na fatura/)).toBeVisible();
  await expectSound(page);
});

test("receives a conta on a credit card as a credit of the bill", async ({ page }) => {
  let body: unknown = null;
  const receivable = { ...title, kind: "receivable" as const };
  await open(page, `/financeiro/contas-a-receber/${TITLE_ID}`, {
    "GET /titles/*": () => ({ status: 200, body: { data: receivable } }),
    "POST /settlements": (request) => {
      body = request.postDataJSON();
      return { status: 201, body: { data: aSettlement() } };
    },
  });
  await page.getByRole("button", { name: "Dar baixa" }).first().click();
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("combobox", { name: "Receber na conta" }).click();
  await page.getByRole("option", { name: /Cartão Exemplo/ }).click();
  await expect(dialog.getByText(/^Este valor vira crédito na fatura de Cartão Exemplo/)).toBeVisible();
  await expect(dialog.getByRole("textbox", { name: "Parcelas no cartão" })).toHaveCount(0);
  await expectSound(page);
  await dialog.getByRole("button", { name: "Dar baixa" }).click();
  await expect(dialog).toHaveCount(0);
  expect(body).toMatchObject({ account_id: CARD_ID, card_id: CREDIT_CARD_ID });
  expect(body).not.toHaveProperty("installments");
});

test("pays a conta with a credit card in installments", async ({ page }) => {
  let body: unknown = null;
  await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, {
    "GET /cards/*/purchase-bills": (request) => {
      const query = new URL(request.url()).searchParams;
      const count = Number(query.get("installments"));
      const amount = Number(query.get("amount"));
      return {
        status: 200,
        body: {
          data: {
            refused: false,
            reopened: [{ due_on: "2026-04-05", open_amount: 10_000 }],
            bills: Array.from({ length: count }, (_, index) => ({
              installment: index + 1,
              month: `2026-0${index + 1}`,
              closes_on: `2026-0${index + 1}-25`,
              due_on: `2026-0${index + 2}-05`,
              amount: amount / count,
              paid: index === 0,
              open_amount: amount / count,
              closed: false,
            })),
          },
        },
      };
    },
    "POST /settlements": (request) => {
      body = request.postDataJSON();
      return {
        status: 201,
        body: { data: aSettlement({ card: { id: CREDIT_CARD_ID, kind: "credit", name: "Cartão Exemplo" } }) },
      };
    },
  });

  await page.getByRole("button", { name: "Dar baixa" }).first().click();
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("combobox", { name: "Pagar com" }).click();
  await page.getByRole("option", { name: /Cartão Exemplo/ }).click();
  await dialog.getByRole("textbox", { name: "Parcelas no cartão" }).fill("2");
  await expect(dialog.getByRole("list", { name: "Faturas da compra" }).getByRole("listitem")).toHaveCount(2);
  await expect(dialog.getByText(/^1 de 2 · fatura que vence em 05\/02\/2026/)).toBeVisible();
  await expect(dialog.getByText(/^Esta fatura já foi paga\. A compra vai deixar R\$/)).toBeVisible();
  await expect(dialog.getByText(/^A fatura que vence em 05\/04\/2026 volta a ter R\$\s100,00 em aberto\.$/)).toBeVisible();
  await expectSound(page);
  await dialog.getByRole("button", { name: "Dar baixa" }).click();
  await expect(dialog).toHaveCount(0);
  expect(body).toMatchObject({ account_id: CARD_ID, card_id: CREDIT_CARD_ID, installments: 2 });
});

test("adds a charge, refunds a purchase, moves it and takes the rest to the next bill", async ({ page }) => {
  const sent: { path: string; body: unknown }[] = [];
  const entry = (kind: string) => ({
    id: "entry",
    card_id: CREDIT_CARD_ID,
    kind,
    occurred_on: "2026-10-10",
    amount: 4_500,
    shift: 0,
    bills: [{ bill_id: CARD_BILL_ID, installment: 1, amount: 4_500, due_on: "2026-12-05" }],
  });
  const lines = [
    aCardBillLine({ installments: 3, shift: 1 }),
    aCardBillLine({ entry_id: "charge", kind: "charge", description: "Juros", amount: 4_500 }),
    aCardBillLine({ entry_id: "credit", kind: "credit", description: "Reembolso: Energia", amount: -10_000 }),
    aCardBillLine({
      entry_id: "carry",
      kind: "carry",
      description: "Saldo da fatura de 05/10/2026",
      occurred_on: null,
      amount: 20_000,
    }),
  ];
  let taken = false;
  const accept = (path: string, kind: string) => (request: { postDataJSON: () => unknown }) => {
    sent.push({ path, body: request.postDataJSON() });
    if (kind === "carry") taken = true;
    return { status: kind === "move" ? 200 : 201, body: { data: entry(kind) } };
  };
  await open(page, BILL_PATH, {
    "GET /card-bills/*": () => ({
      status: 200,
      body: {
        data: {
          bill: aCardBill(taken ? { state: "closed", taken: 100_000, open_amount: 0 } : { state: "closed" }),
          lines,
          lines_restricted: false,
          payments: [],
          carries: taken
            ? [{ entry_id: "rest", amount: 100_000, parts: 3, first_due_on: "2026-12-05", reversed: false }]
            : [],
        },
      },
    }),
    "GET /cards/*/purchase-bills": () => ({
      status: 200,
      body: {
        data: {
          bills: [
            {
              installment: 1,
              month: "2026-10",
              closes_on: "2026-10-25",
              due_on: "2026-11-05",
              amount: 4_500,
              paid: false,
              open_amount: 104_500,
              closed: false,
            },
          ],
          refused: false,
          reopened: [],
        },
      },
    }),
    "POST /cards/*/charges": accept("charge", "charge"),
    "POST /cards/*/refunds": accept("refund", "credit"),
    "POST /card-entries/*/move": accept("move", "move"),
    "POST /card-bills/*/carry": accept("carry", "carry"),
  });
  const menu = async (action: string) => {
    await page.getByRole("button", { name: "Ações de Energia" }).filter({ visible: true }).click();
    await page.getByRole("menuitem", { name: action }).click();
  };

  await expect(page.getByText("Movido uma fatura para a frente").filter({ visible: true })).toBeVisible();
  await expectSound(page);

  await page.getByRole("button", { name: "Adicionar encargo" }).click();
  const charge = page.getByRole("dialog", { name: "Adicionar encargo" });
  await charge.getByRole("radio", { name: "Outro" }).click();
  await charge.getByRole("textbox", { name: "Descrição" }).fill("Seguro");
  await charge.getByRole("textbox", { name: "Valor" }).fill("45,00");
  await charge.getByRole("textbox", { name: "Data do encargo" }).fill("10/10/2026");
  await charge.getByRole("combobox", { name: "Categoria da despesa" }).click();
  await page.getByRole("option", { name: aCategory().name }).click();
  await expect(charge.getByText("Entra na fatura que vence em 05/11/2026.")).toBeVisible();
  await expectSound(page);
  await charge.getByRole("button", { name: "Adicionar encargo" }).click();
  await expect(charge).toHaveCount(0);

  await menu("Lançar reembolso");
  const refund = page.getByRole("dialog", { name: "Lançar reembolso" });
  const refunded = refund.getByRole("textbox", { name: "Valor do reembolso" });
  await expect(page.getByRole("menu")).toHaveCount(0);
  await expect(refunded).toBeFocused();
  await waitForAnimations(page);
  await expect(refund.getByText("Informe o valor.")).toHaveCount(0);
  await page.keyboard.press("Escape");
  await expect(refund).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Ações de Energia" }).filter({ visible: true })).toBeFocused();
  await menu("Lançar reembolso");
  await refund.getByRole("textbox", { name: "Valor do reembolso" }).fill("100,00");
  await refund.getByRole("textbox", { name: "Data do reembolso" }).fill("28/10/2026");
  await expectSound(page);
  await refund.getByRole("button", { name: "Lançar reembolso" }).click();
  await expect(refund).toHaveCount(0);

  await menu("Mover para a fatura anterior");
  const move = page.getByRole("alertdialog", { name: "Mover para a fatura anterior?" });
  await expectSound(page);
  await move.getByRole("button", { name: "Mover" }).click();
  await expect(move).toHaveCount(0);

  await page.getByRole("button", { name: "Levar para a próxima fatura" }).click();
  const carry = page.getByRole("dialog", { name: "Levar para a próxima fatura" });
  await carry.getByRole("textbox", { name: "Em quantas partes" }).fill("3");
  await expectSound(page);
  await carry.getByRole("button", { name: "Levar", exact: true }).click();
  await expect(page.getByText(/levados em 3 partes, a partir da fatura de 05\/12\/2026$/)).toBeVisible();
  await expectSound(page);

  expect(sent).toEqual([
    {
      path: "charge",
      body: { amount: 4_500, occurred_on: "2026-10-10", description: "Seguro", category_id: aCategory().id },
    },
    {
      path: "refund",
      body: { amount: 10_000, refunded_on: "2026-10-28", entry_id: aCardBillLine().entry_id },
    },
    { path: "move", body: { shift: 0 } },
    { path: "carry", body: { parts: 3, expected_open_amount: 100_000 } },
  ]);
});

test("lists the bills beside the accounts in Contas a pagar", async ({ page }) => {
  const calls = await open(page, "/financeiro/contas-a-pagar", {
    "GET /payables": (request) => {
      const overdue = new URL(request.url()).searchParams.get("status") === "overdue";
      const data = [
        { type: "card_bill", bill: aCardBill({ state: "partially_paid", paid: 40_000, open_amount: 60_000 }), title: null },
        { type: "title", bill: null, title },
      ];
      const totals = { open_amount: overdue ? 0 : 244_000, overdue_amount: 0 };
      return {
        status: 200,
        body: {
          data: overdue ? [] : data,
          meta: { page: 1, per_page: 20, total: overdue ? 0 : data.length, totals },
        },
      };
    },
  });

  await expect(page.getByRole("link", { name: BILL }).filter({ visible: true })).toHaveAttribute("href", BILL_PATH);
  await expect(page.getByText("Parcialmente paga").filter({ visible: true })).toBeVisible();
  await expect(page.getByRole("link", { name: title.description }).filter({ visible: true })).toBeVisible();
  expect(calls).not.toContain("GET /titles");
  await expectSound(page);
});

test("pays a bill under someone else's card, and undoes it", async ({ page }) => {
  let paid = false;
  let undone = false;
  const sent: unknown[] = [];
  await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, {
    "GET /titles/*": () => ({
      status: 200,
      body: {
        data: paid
          ? aTitle({
              status: "settled",
              open_amount: 0,
              settled_amount: 184_000,
              has_settlements: true,
              installments: [anInstallment({ status: "settled", open: 0, settled: 184_000, settled_money: 184_000 })],
              settlements: [
                aSettlement({
                  kind: "offset",
                  account_id: null,
                  account_name: null,
                  amount: 184_000,
                  net: 184_000,
                  settled_on: "2026-01-10",
                  offset_purpose: "paid_by_other",
                  card_label: { id: label.id, name: label.name },
                }),
              ],
            })
          : title,
      },
    }),
    "POST /titles/*/paid-by-other": (request) => {
      sent.push(request.postDataJSON());
      paid = true;
      return {
        status: 201,
        body: {
          data: {
            id: label.id,
            title_id: TITLE_ID,
            installment_number: 1,
            paid_on: "2026-01-10",
            reimburse: false,
            label_id: label.id,
            partner_id: null,
            amount: 184_000,
          },
        },
      };
    },
    "DELETE /titles/*/paid-by-other/*": () => {
      paid = false;
      undone = true;
      return { status: 204 };
    },
  });

  await page.getByRole("button", { name: /Mais ações/ }).click();
  await page.getByRole("menuitem", { name: "Pago por outra pessoa" }).click();
  const dialog = page.getByRole("dialog", { name: "Pago por outra pessoa" });
  await expect(dialog.getByRole("radio", { checked: true })).toHaveCount(0);
  await dialog.getByRole("textbox", { name: "Data em que a pessoa pagou" }).fill("10/01/2026");
  await dialog.getByRole("radio", { name: "Não" }).click();
  await expect(dialog.getByText(/para gastos que a companhia não vai devolver/)).toBeVisible();
  await expectSound(page);
  await dialog.getByRole("combobox", { name: "Cartão de outra pessoa" }).click();
  await page.getByRole("option", { name: label.name }).click();
  await dialog.getByRole("button", { name: "Salvar" }).click();
  await expect(dialog).toHaveCount(0);
  expect(sent).toEqual([
    { version: title.version, installment_number: 1, paid_on: "2026-01-10", reimburse: false, label_id: label.id },
  ]);
  await expect(page.getByText(`Pago com cartão de outra pessoa: ${label.name}`).filter({ visible: true })).toBeVisible();
  await expectSound(page);

  await page.getByRole("button", { name: "Desfazer pagamento de 10/01/2026" }).filter({ visible: true }).click();
  const confirm = page.getByRole("alertdialog", { name: `Desfazer pagamento feito por ${label.name}?` });
  await expectSound(page);
  await confirm.getByRole("button", { name: "Desfazer pagamento" }).click();
  await expect(confirm).toHaveCount(0);
  expect(undone).toBe(true);
});

test("keeps a bill open for the person the company will pay back", async ({ page }) => {
  let marked = false;
  const sent: unknown[] = [];
  await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, {
    "GET /partners": () => ({ status: 200, body: pageOf([person]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: person } }),
    "GET /titles/*": () => ({
      status: 200,
      body: {
        data: marked
          ? aTitle({
              partner_name: "Loja Exemplo",
              installments: [
                anInstallment({
                  reimbursement: { partner_id: person.id, partner_name: person.name, paid_on: "2026-01-10" },
                }),
              ],
            })
          : title,
      },
    }),
    "POST /titles/*/paid-by-other": (request) => {
      sent.push(request.postDataJSON());
      marked = true;
      return {
        status: 201,
        body: {
          data: {
            id: label.id,
            title_id: TITLE_ID,
            installment_number: 1,
            paid_on: "2026-01-10",
            reimburse: true,
            label_id: null,
            partner_id: person.id,
            amount: null,
          },
        },
      };
    },
    "DELETE /titles/*/paid-by-other/*": () => {
      marked = false;
      return { status: 204 };
    },
  });

  await page.getByRole("button", { name: /Mais ações/ }).click();
  await page.getByRole("menuitem", { name: "Pago por outra pessoa" }).click();
  const dialog = page.getByRole("dialog", { name: "Pago por outra pessoa" });
  await dialog.getByRole("textbox", { name: "Data em que a pessoa pagou" }).fill("10/01/2026");
  await dialog.getByRole("radio", { name: "Sim, reembolsar" }).click();
  await dialog.getByRole("combobox", { name: "Quem pagou" }).click();
  await page.getByRole("option", { name: /Pessoa Exemplo/ }).click();
  await expectSound(page);
  await dialog.getByRole("button", { name: "Salvar" }).click();
  await expect(dialog).toHaveCount(0);
  expect(sent).toEqual([
    { version: title.version, installment_number: 1, paid_on: "2026-01-10", reimburse: true, partner_id: person.id },
  ]);
  await expect(page.getByText("A reembolsar: Pessoa Exemplo").filter({ visible: true })).toBeVisible();
  await expect(page.getByText("Pago à Loja Exemplo em 10/01/2026").filter({ visible: true })).toBeVisible();
  await expectSound(page);
  await page.getByRole("button", { name: "Desfazer reembolso a pagar da parcela 1" }).filter({ visible: true }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Desfazer reembolso a pagar" }).click();
  await expect(page.getByText("A reembolsar: Pessoa Exemplo")).toHaveCount(0);
});

test("lists someone else's cards in Contas e caixa", async ({ page }) => {
  await open(page, "/financeiro/contas");
  const section = page.getByRole("region", { name: "Cartões de outras pessoas" });
  await expect(section.getByText(label.name)).toBeVisible();
  await expectSound(page);
  await section.getByRole("button", { name: `Ações de ${label.name}` }).click();
  await page.getByRole("menuitem", { name: "Mudar o nome" }).click();
  await expect(page.getByRole("dialog", { name: "Mudar o nome" }).getByRole("textbox", { name: "Nome" })).toHaveValue(label.name);
  await expectSound(page);
});

const OFFER = {
  account_id: "ac000000-0000-4000-8000-0000000000c1",
  account_name: "Cartão Exemplo",
  company_name: "Fazenda Modelo",
  credit_card: true,
};

test("pays with another company's credit card, in installments", async ({ page }) => {
  const sent: unknown[] = [];
  await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, {
    "GET /cards": () => ({ status: 200, body: pageOf([]) }),
    "GET /offered-accounts": () => ({ status: 200, body: { data: [OFFER] } }),
    "POST /intercompany-payments": (request) => {
      sent.push(request.postDataJSON());
      return { status: 201, body: { data: sharedPayment } };
    },
  });
  await page.getByRole("button", { name: "Dar baixa", exact: true }).filter({ visible: true }).first().click();
  const dialog = page.getByRole("dialog", { name: /^Dar baixa em/ });
  await dialog.getByRole("combobox", { name: "Pagar com" }).click();
  await page.getByRole("option", { name: /^Cartão Exemplo.*Fazenda Modelo · Cartão de crédito/ }).click();
  await dialog.getByRole("textbox", { name: "Parcelas no cartão" }).fill("3");
  await expect(dialog.getByText("Cartão de outra companhia")).toBeVisible();
  await expectSound(page);
  await dialog.getByRole("button", { name: "Dar baixa" }).click();
  await expect(page.getByText("Baixa registrada. A conta a pagar à Fazenda Modelo foi criada.")).toBeVisible();
  expect(sent[0]).toMatchObject({ account_id: OFFER.account_id, installments: 3 });
});

test("records a refund of a purchase on another company's card, and undoes it", async ({ page }) => {
  let refunded = false;
  const sent: { body: unknown; key: string | undefined }[] = [];
  const refund = {
    id: "1c000000-0000-4000-8000-0000000000f1",
    payment_id: sharedPayment.id,
    amount: 10_000,
    reduced_amount: 3_000,
    owed_amount: 7_000,
    refunded_on: "2026-10-21",
    created_at: "2026-10-21T12:00:00Z",
  };
  await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, {
    "GET /titles/*": () => ({
      status: 200,
      body: {
        data: aTitle({
          status: "settled",
          open_amount: 0,
          has_settlements: true,
          installments: [anInstallment({ amount: 120_000, settled: 120_000, open: 0, status: "settled" })],
          settlements: [
            aSettlement({
              account_id: null,
              account_name: null,
              kind: "intercompany",
              amount: 120_000,
              net: 120_000,
              settled_on: "2026-10-20",
              intercompany: {
                payment_id: sharedPayment.id,
                account_name: sharedPayment.account_name,
                company_name: sharedPayment.other_company_name,
              },
            }),
          ],
        }),
      },
    }),
    "GET /intercompany-payments/*": () => ({
      status: 200,
      body: { data: { ...sharedPayment, refunds: refunded ? [refund] : [] } },
    }),
    "POST /intercompany-payments/*/refunds": (request) => {
      sent.push({ body: request.postDataJSON(), key: request.headers()["idempotency-key"] });
      refunded = true;
      return { status: 201, body: { data: refund } };
    },
    "DELETE /intercompany-refunds/*": () => {
      refunded = false;
      return { status: 204 };
    },
  });

  await page.getByRole("button", { name: "Ações da baixa de 20/10/2026" }).filter({ visible: true }).click();
  await page.getByRole("menuitem", { name: "Registrar reembolso" }).click();
  const dialog = page.getByRole("dialog", { name: "Registrar reembolso" });
  await expect(dialog.getByRole("textbox", { name: "Valor do reembolso" })).toBeFocused();
  await dialog.getByRole("textbox", { name: "Valor do reembolso" }).fill("100,00");
  await dialog.getByRole("textbox", { name: "Data do reembolso" }).fill("21/10/2026");
  await expectSound(page);
  await dialog.getByRole("button", { name: "Registrar reembolso" }).click();
  await expect(dialog).toHaveCount(0);
  expect(sent).toEqual([{ body: { amount: 10_000, refunded_on: "2026-10-21" }, key: expect.any(String) }]);

  await expect(page.getByRole("list", { name: "Reembolsos" }).getByText(/abatidos da dívida/)).toBeVisible();
  await expectSound(page);
  await page.getByRole("button", { name: "Estornar o reembolso de 21/10/2026" }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Estornar reembolso" }).click();
  await expect(page.getByRole("list", { name: "Reembolsos" })).toHaveCount(0);
});
