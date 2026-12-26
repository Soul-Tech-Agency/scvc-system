import { expect, type Page } from "@playwright/test";

import { randomCpf } from "./documents";
import { waitForHydration } from "./hydration";
import { API_URL } from "./mock-api";
import { logInViaApi, newPerson, registerViaApi, skipUntilCreditCardsOffered } from "./real-backend";

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3100";

export const PAYER = "Cerealista Exemplo";
export const CARD_OWNER = "Fazenda Modelo";
export const CARD = "Cartão Exemplo";
export const EXPENSE = "Peças do secador";
export const NET = 120_000;
export const OPENING = 500_000;

type Titled = { id: string; description: string; open_amount: number };
type Refund = { id: string; amount: number; reduced_amount: number; owed_amount: number };
type Payment = { id: string; side: string; net: number; refunds: Refund[] };
type Bill = { id: string; due_on: string; open_amount: number };

export type Company = Awaited<ReturnType<typeof newCompany>>;

export function todayIso(): string {
  return new Intl.DateTimeFormat("sv-SE", { timeZone: "America/Sao_Paulo" }).format(new Date());
}

export function todayText(): string {
  return todayIso().split("-").reverse().join("/");
}

export function reais(cents: number): string {
  return new Intl.NumberFormat("pt-BR", { style: "currency", currency: "BRL" }).format(cents / 100);
}

async function newCompany(page: Page, name: string, kind: "farm" | "grain_merchant") {
  const request = page.context().request;
  let id = "";
  await expect
    .poll(
      async () => {
        const created = await request.post(`${API_URL}/companies`, {
          headers: { Origin: ORIGIN },
          data: { name, document: randomCpf(), kind },
        });
        if (created.status() === 201) id = ((await created.json()) as { data: { id: string } }).data.id;
        return created.status();
      },
      { timeout: 20_000, intervals: [500, 1_000, 2_000] },
    )
    .toBe(201);
  const headers = { Origin: ORIGIN, "X-Company-Id": id };
  const read = async <T>(path: string): Promise<T> => {
    const response = await request.get(`${API_URL}${path}`, { headers });
    expect(response.status(), await response.text()).toBe(200);
    return (await response.json()) as T;
  };
  const list = async <T>(path: string) => (await read<{ data: T[] }>(path)).data;
  const create = async <T>(path: string, data: unknown): Promise<T> => {
    const response = await request.post(`${API_URL}${path}`, { headers, data });
    expect(response.ok(), await response.text()).toBe(true);
    return ((await response.json()) as { data: T }).data;
  };
  const owed = async (side: "payable" | "receivable") =>
    (await read<{ meta: { totals: { open_amount: number } } }>(`/titles?kind=${side}&per_page=100`)).meta.totals.open_amount;
  await page.addInitScript((company) => window.sessionStorage.setItem("active_company_id", company), id);
  const bank = await create<{ id: string }>("/accounts", {
    name: "Banco Exemplo",
    kind: "bank",
    bank: { bank_code: "001", branch: "1", number: "10" },
    opening_balance: OPENING,
    opening_on: "2026-01-01",
  });
  return {
    id,
    page,
    bankId: bank.id,
    list,
    create,
    open: async (path: string) => {
      await page.goto(path);
      await waitForHydration(page);
    },
    titles: (side: "payable" | "receivable") => list<Titled>(`/titles?kind=${side}&per_page=100`),
    payments: () => list<Payment>("/intercompany-payments?per_page=100"),
    money: async () => {
      const period = `from=${todayIso()}&to=${todayIso()}`;
      const accounts = await read<{
        data: { id: string; balance: number }[];
        meta: { totals: { balance: number; cards_owed: number } };
      }>("/accounts?per_page=100");
      const categories = await list<{ category_name: string; done: number }>(`/finance/reports/categories?${period}`);
      const expenses = await read<{ data: { total: { paid: number } } }>(`/finance/reports/expenses?${period}`);
      return {
        bank: accounts.data.find((account) => account.id === bank.id)?.balance,
        balance: accounts.meta.totals.balance,
        cardsOwed: accounts.meta.totals.cards_owed,
        categories: Object.fromEntries(
          categories.filter((category) => category.done !== 0).map((category) => [category.category_name, category.done]),
        ),
        expenses: expenses.data.total.paid,
        toPay: await owed("payable"),
        toReceive: await owed("receivable"),
      };
    },
  };
}

export async function shareACard(page: Page) {
  const request = page.context().request;
  const person = await registerViaApi(request, newPerson("shared-card"));
  await logInViaApi(request, person, person.email, "sign_up");
  const b = await newCompany(page, PAYER, "grain_merchant");
  const a = await newCompany(await page.context().newPage(), CARD_OWNER, "farm");
  await skipUntilCreditCardsOffered(request, a.id);
  const card = await a.create<{ id: string }>("/cards", {
    kind: "credit",
    name: CARD,
    brand: "Bandeira Exemplo",
    last_digits: "0000",
    bank_account_id: a.bankId,
    credit: { closing_day: 25, due_day: 5, controlled_from: todayIso() },
  });
  const accounts = await a.list<{ id: string; name: string }>("/accounts?per_page=100");
  const link = await a.create<{ id: string }>("/sharing-links", { company_id: b.id });
  await a.create(`/sharing-links/${link.id}/offers`, { account_id: accounts.find((account) => account.name === CARD)?.id });
  const categories = await b.list<{ id: string; name: string }>("/categories?per_page=100");
  const title = await b.create<{ id: string }>("/titles", {
    kind: "payable",
    description: EXPENSE,
    category_id: categories.find((category) => category.name === "Energia")?.id,
    installments: [{ due_on: todayIso(), amount: NET }],
  });
  const bills = async () =>
    (await a.list<Bill>(`/cards/${card.id}/bills?per_page=100`)).sort((one, other) => one.due_on.localeCompare(other.due_on));
  return { a, b, titleId: title.id, bills };
}

export async function fillPayment(b: Company, titleId: string) {
  await b.open(`/financeiro/contas-a-pagar/${titleId}`);
  await b.page.getByRole("button", { name: "Dar baixa", exact: true }).filter({ visible: true }).first().click();
  const dialog = b.page.getByRole("dialog", { name: /^Dar baixa em/ });
  await dialog.getByRole("combobox", { name: "Pagar com" }).click();
  await b.page.getByRole("option", { name: new RegExp(`^${CARD}.*${CARD_OWNER}`) }).click();
  await dialog.getByRole("textbox", { name: "Parcelas no cartão" }).fill("3");
  return dialog;
}

export async function openSettlementAction(b: Company, titleId: string, action: string) {
  await b.open(`/financeiro/contas-a-pagar/${titleId}`);
  await b.page.getByRole("button", { name: `Ações da baixa de ${todayText()}` }).filter({ visible: true }).click();
  await b.page.getByRole("menuitem", { name: action }).click();
}

export async function fillRefund(b: Company, titleId: string, amount: string) {
  await openSettlementAction(b, titleId, "Registrar reembolso");
  const dialog = b.page.getByRole("dialog", { name: "Registrar reembolso" });
  await dialog.getByRole("textbox", { name: "Valor do reembolso" }).fill(amount);
  return dialog;
}
