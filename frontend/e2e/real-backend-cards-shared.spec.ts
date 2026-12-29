import { expect, test, type Page } from "@playwright/test";

import { CREDIT_CARDS_OFFERED } from "@/features/finance/lib/credit-cards";

import { API_URL } from "./support/mock-api";
import { BACKEND_LOG } from "./support/real-backend";
import {
  CARD,
  CARD_OWNER,
  EXPENSE,
  NET,
  OPENING,
  PAYER,
  fillPayment,
  fillRefund,
  openSettlementAction,
  reais,
  shareACard,
  todayIso,
  type Company,
} from "./support/shared-card";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");
test.skip(!CREDIT_CARDS_OFFERED, "Credit cards are not offered yet.");

type World = Awaited<ReturnType<typeof shareACard>>;
type Expected = { expense: number; debt: number; unpaid?: number; owedBack?: number; paid?: number };

const LOST = /^Não recebemos a resposta do servidor\. O registro pode ter sido salvo\./;
const ALREADY_SAVED = "Este registro já tinha sido salvo. Nada foi duplicado.";

function shown(page: Page, text: string | RegExp) {
  return page.getByText(text).filter({ visible: true }).first();
}

function openTotal(cents: number): RegExp {
  return new RegExp(`^Em aberto ${reais(cents).replace(/[.$]/g, "\\$&").replace(/\s/g, "\\s")} `);
}

async function expectOnScreen({ page, open }: Company, path: string, cents: number) {
  await open(path);
  await expect(shown(page, cents > 0 ? openTotal(cents) : /^Nenhuma conta/)).toBeVisible();
}

async function expectMoney({ a, b, bills }: World, { expense, debt, unpaid = 0, owedBack = 0, paid = 0 }: Expected) {
  expect(await b.money(), PAYER).toEqual({
    bank: OPENING - paid,
    balance: OPENING - paid,
    cardsOwed: 0,
    categories: expense > 0 ? { Energia: expense } : {},
    expenses: expense,
    toPay: debt + unpaid,
    toReceive: owedBack,
  });
  expect(await a.money(), CARD_OWNER).toEqual({
    bank: OPENING + paid,
    balance: OPENING + paid,
    cardsOwed: expense,
    categories: {},
    expenses: 0,
    toPay: owedBack,
    toReceive: debt,
  });
  expect((await bills()).reduce((sum, bill) => sum + bill.open_amount, 0)).toBe(expense);
  await expectOnScreen(b, "/financeiro/contas-a-pagar", debt + unpaid);
  await expectOnScreen(b, "/financeiro/contas-a-receber", owedBack);
  await expectOnScreen(a, "/financeiro/contas-a-pagar", expense + owedBack);
  await expectOnScreen(a, "/financeiro/contas-a-receber", debt);
}

async function openFirstBill({ a, bills }: World) {
  await a.open(`/financeiro/contas-a-pagar/faturas/${(await bills())[0].id}`);
}

async function loseNextAnswer(page: Page, path: string) {
  const answers: number[] = [];
  await page.route(
    `${API_URL}${path}`,
    async (route) => {
      answers.push((await route.fetch()).status());
      await route.abort("connectionreset");
    },
    { times: 1 },
  );
  return answers;
}

test("pays with another company's credit card, refunds a part, undoes it and reverses the payment", async ({ page }) => {
  test.setTimeout(300_000);
  const world = await shareACard(page);
  const { a, b, titleId, bills } = world;
  await expectMoney(world, { expense: 0, debt: 0, unpaid: NET });

  await (await fillPayment(b, titleId)).getByRole("button", { name: "Dar baixa" }).click();
  await expect(shown(b.page, `Baixa registrada. A conta a pagar à ${CARD_OWNER} foi criada.`)).toBeVisible();
  await expect(shown(b.page, `Paga com a conta ${CARD} da ${CARD_OWNER}`)).toBeVisible();
  expect((await bills()).map((bill) => bill.open_amount)).toEqual([40_000, 40_000, 40_000]);
  await expectMoney(world, { expense: NET, debt: NET });
  await openFirstBill(world);
  await expect(shown(a.page, `Pagamento da ${PAYER}: ${EXPENSE}`)).toBeVisible();
  await expect(shown(a.page, "1 de 3")).toBeVisible();

  await (await fillRefund(b, titleId, "500,00")).getByRole("button", { name: "Registrar reembolso" }).click();
  await expect(shown(b.page, "Reembolso registrado.")).toBeVisible();
  await expect(b.page.getByRole("list", { name: "Reembolsos" })).toContainText(`${reais(50_000)} abatidos da dívida`);
  await expectMoney(world, { expense: 70_000, debt: 70_000 });
  await openFirstBill(world);
  await expect(shown(a.page, `Reembolso da ${PAYER}: ${EXPENSE}`)).toBeVisible();

  await a.page.getByRole("button", { name: /^Ações de Reembolso da/ }).filter({ visible: true }).click();
  await a.page.getByRole("menuitem", { name: "Estornar reembolso" }).click();
  await a.page.getByRole("alertdialog").getByRole("button", { name: "Estornar reembolso" }).click();
  await expect(shown(a.page, "Reembolso estornado.")).toBeVisible();
  expect((await b.payments())[0].refunds).toEqual([]);
  expect((await bills()).map((bill) => bill.open_amount)).toEqual([40_000, 40_000, 40_000]);
  await expectMoney(world, { expense: NET, debt: NET });

  await openSettlementAction(b, titleId, "Estornar");
  await b.page.getByRole("alertdialog").getByRole("textbox", { name: "Motivo do estorno" }).fill("Lançada em duplicidade.");
  await b.page.getByRole("alertdialog").getByRole("button", { name: "Estornar baixa" }).click();
  await expect(shown(b.page, "Baixa estornada.")).toBeVisible();
  await expectMoney(world, { expense: 0, debt: 0, unpaid: NET });
  await openFirstBill(world);
  await expect(shown(a.page, "Estornada")).toBeVisible();
});

test("a payment and a refund whose answers were lost are saved once each", async ({ page }) => {
  test.setTimeout(300_000);
  const world = await shareACard(page);
  const { a, b, titleId } = world;

  const payment = (await fillPayment(b, titleId)).getByRole("button", { name: "Dar baixa" });
  const paid = await loseNextAnswer(b.page, "/intercompany-payments");
  await payment.click();
  await expect(b.page.getByRole("alert").filter({ hasText: LOST })).toBeVisible();
  expect(paid).toEqual([201]);
  await payment.click();
  await expect(shown(b.page, ALREADY_SAVED)).toBeVisible();
  expect(await b.payments()).toHaveLength(1);
  await expectMoney(world, { expense: NET, debt: NET });

  for (const [company, side] of [[b, "payable"], [a, "receivable"]] as const) {
    await company.create("/settlements", {
      title_id: (await company.titles(side)).find((title) => title.open_amount > 0)?.id,
      installment_number: 1,
      account_id: company.bankId,
      amount: 100_000,
      settled_on: todayIso(),
    });
  }
  await expectMoney(world, { expense: NET, debt: 20_000, paid: 100_000 });

  const refund = (await fillRefund(b, titleId, "500,00")).getByRole("button", { name: "Registrar reembolso" });
  const refunded = await loseNextAnswer(b.page, "/intercompany-payments/*/refunds");
  await refund.click();
  await expect(b.page.getByRole("alert").filter({ hasText: LOST })).toBeVisible();
  expect(refunded).toEqual([201]);
  await refund.click();
  await expect(shown(b.page, ALREADY_SAVED)).toBeVisible();
  const [saved] = await b.payments();
  expect(saved.refunds).toHaveLength(1);
  expect(saved.refunds[0]).toMatchObject({ amount: 50_000, reduced_amount: 20_000, owed_amount: 30_000 });
  await expect(b.page.getByRole("list", { name: "Reembolsos" })).toContainText(`${reais(30_000)} a receber da ${CARD_OWNER}`);
  await expectMoney(world, { expense: 70_000, debt: 0, owedBack: 30_000, paid: 100_000 });
});
