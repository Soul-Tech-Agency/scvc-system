import { expect, test, type Page } from "@playwright/test";

import {
  accountPageOf,
  DEBIT_CARD_ID,
  TITLE_ID,
  aCashBox,
  aDebitCard,
  aSettlement,
  aTitle,
  aTransaction,
  anAccount,
  anInstallment,
} from "@/features/finance/test/factories";
import { documentsOf } from "@/test/finance-documents/factories";
import { errorBody, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const NAME_REFUSED = "O nome parece ter um número de cartão. Use só um apelido, como Cartão do João.";

const card = aDebitCard();
const title = aTitle({ installments: [anInstallment()] });
const paid = aTitle({
  status: "settled",
  settled_amount: 184_000,
  open_amount: 0,
  installments: [anInstallment({ status: "settled", settled: 184_000, settled_money: 184_000, open: 0 })],
  settlements: [aSettlement({ amount: 184_000, net: 184_000, card: { id: card.id, kind: "debit", name: card.name } })],
});

function handlers(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: accountPageOf([anAccount(), aCashBox()]) }),
    "GET /accounts/*": () => ({ status: 200, body: { data: anAccount() } }),
    "GET /cards": () => ({ status: 200, body: pageOf([card]) }),
    "GET /cards/*": () => ({ status: 200, body: { data: card } }),
    "GET /offered-accounts": () => ({ status: 200, body: pageOf([]) }),
    "GET /titles/*/documents": () => ({ status: 200, body: { data: documentsOf({ own: [], settlements: [] }) } }),
    "GET /categories": () => ({ status: 200, body: pageOf([]) }),
    "GET /titles/*": () => ({ status: 200, body: { data: title } }),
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

test.describe("debit cards @visual", () => {
  test("the cards are listed under the accounts, and the page has no violation", async ({ page }) => {
    await open(page, "/financeiro/contas");

    await expect(page.getByRole("heading", { name: "Cartões", exact: true })).toBeVisible();
    await expect(page.getByRole("link", { name: card.name })).toBeVisible();
    await expect(page.getByText("Débito em Sicredi Principal")).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("a card is registered, and a refused name shows what to do", async ({ page }) => {
    let attempts = 0;
    const bodies: unknown[] = [];
    await open(page, "/financeiro/contas/cartoes/novo", {
      "POST /cards": (request) => {
        bodies.push(request.postDataJSON());
        attempts += 1;
        return attempts === 1
          ? { status: 422, body: errorBody("invalid", NAME_REFUSED, "name") }
          : { status: 201, body: { data: card } };
      },
    });

    await page.getByLabel("Nome").fill("Cartão 4111 1111 1111 1111");
    await page.getByLabel("Bandeira").fill(card.brand);
    await page.getByLabel("4 últimos dígitos").fill(card.last_digits);
    await page.getByRole("combobox", { name: "Conta do débito" }).click();
    await expect(page.getByRole("option", { name: /Caixa da balança/ })).toHaveCount(0);
    await page.getByRole("option", { name: /Sicredi Principal/ }).click();
    await page.getByRole("button", { name: "Cadastrar cartão" }).click();
    await expect(page.getByText(NAME_REFUSED)).toBeVisible();
    await waitForAnimations(page);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByLabel("Nome").fill(card.name);
    await page.getByRole("button", { name: "Cadastrar cartão" }).click();
    await expect(page).toHaveURL(/\/financeiro\/contas$/);
    expect(bodies[1]).toMatchObject({ kind: "debit", name: card.name, last_digits: card.last_digits });
  });

  test("a payment made with a card sends the card and its account", async ({ page }) => {
    let body: Record<string, unknown> = {};
    await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, {
      "POST /settlements": (request) => {
        body = request.postDataJSON() as Record<string, unknown>;
        return { status: 201, body: { data: aSettlement({ card: { id: card.id, kind: "debit", name: card.name } }) } };
      },
    });

    await page.getByRole("button", { name: "Dar baixa" }).first().click();
    const dialog = page.getByRole("dialog");
    await dialog.getByRole("combobox", { name: "Pagar com" }).click();
    await page.getByRole("option", { name: /Cartão da oficina/ }).click();
    await waitForAnimations(page);
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Dar baixa" }).click();
    await expect(dialog).toHaveCount(0);
    expect(body).toMatchObject({ card_id: DEBIT_CARD_ID, account_id: card.bank_account_id });
  });

  test("the payment and the statement name the card", async ({ page }) => {
    await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, {
      "GET /titles/*": () => ({ status: 200, body: { data: paid } }),
      "GET /transactions": () => ({
        status: 200,
        body: pageOf([
          aTransaction({
            description: "Manutenção do secador e das máquinas da unidade de armazenagem, com peças e mão de obra",
            account_name: "Conta da unidade de armazenagem",
            amount: 12_345_678,
            balance_after: 1_234_567_890,
            origin: "settlement",
            title_id: TITLE_ID,
            card: { id: card.id, kind: "debit", name: card.name },
          }),
        ]),
      }),
    });
    await expect(page.getByText("Com Cartão da oficina").filter({ visible: true })).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.goto(`/financeiro/lancamentos?conta=${card.bank_account_id}`);
    await expect(page.getByText("Com Cartão da oficina").filter({ visible: true })).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    const date = page.locator("time").filter({ hasText: /^\d{2}\/\d{2}\/\d{4}$/, visible: true }).first();
    const lines = await date.evaluate((element) => {
      const text = document.createRange();
      text.selectNodeContents(element);
      return text.getClientRects().length;
    });
    expect(lines).toBe(1);
  });
});
