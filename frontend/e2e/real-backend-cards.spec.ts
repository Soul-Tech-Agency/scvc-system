import { expect, test, type APIRequestContext, type Page } from "@playwright/test";

import { randomCpf } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { BACKEND_LOG, logInViaApi, newPerson, registerViaApi } from "./support/real-backend";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3100";
const CARD = "Cartão da oficina";
const BILL = "Energia da oficina";

type World = { request: APIRequestContext; companyId: string };
type Account = { id: string; name: string; balance: number };
type Entry = {
  account_id: string;
  amount: number;
  direction: string;
  origin: string;
  title_id: string | null;
  card: { name: string } | null;
};
type Bill = { id: string; status: string; open_amount: number; settlements: { card: { name: string } | null }[] };

async function call<T>(world: World, method: "get" | "post", path: string, data?: unknown): Promise<T> {
  const response = await world.request[method](`${API_URL}${path}`, {
    headers: { Origin: ORIGIN, "X-Company-Id": world.companyId },
    data,
  });
  expect(response.ok(), await response.text()).toBe(true);
  return ((await response.json()) as { data: T }).data;
}

async function setup(page: Page): Promise<World> {
  const request = page.context().request;
  const owner = await registerViaApi(request, newPerson("cards"));
  await logInViaApi(request, owner, owner.email, "sign_up");
  let companyId = "";
  await expect
    .poll(
      async () => {
        const created = await request.post(`${API_URL}/companies`, {
          headers: { Origin: ORIGIN },
          data: { name: "Cerealista Cartões E2E", document: randomCpf(), kind: "grain_merchant" },
        });
        if (created.status() === 201) companyId = ((await created.json()) as { data: { id: string } }).data.id;
        return created.status();
      },
      { timeout: 20_000, intervals: [500, 1_000, 2_000] },
    )
    .toBe(201);
  await page.addInitScript((id) => {
    window.localStorage.setItem("active_company_id", id);
    window.sessionStorage.setItem("active_company_id", id);
  }, companyId);
  return { request, companyId };
}

async function registerBank(world: World, name: string, number: string): Promise<Account> {
  return call<Account>(world, "post", "/accounts", {
    name,
    kind: "bank",
    bank: { bank_code: "001", branch: "1", number },
    opening_balance: 100_000,
    opening_on: "2026-01-01",
  });
}

async function balances(world: World): Promise<Record<string, number>> {
  const accounts = await call<Account[]>(world, "get", "/accounts?per_page=100");
  return Object.fromEntries(accounts.map((account) => [account.name, account.balance]));
}

test("pays a bill with a debit card: the money leaves its account once, and comes back when it is reversed", async ({
  page,
}) => {
  test.setTimeout(120_000);
  const world = await setup(page);
  const bank = await registerBank(world, "Banco Exemplo", "10");
  await registerBank(world, "Outro Banco", "20");
  const categories = await call<{ id: string; name: string }[]>(world, "get", "/categories?per_page=100");
  const bill = await call<Bill>(world, "post", "/titles", {
    kind: "payable",
    description: BILL,
    category_id: categories.find((category) => category.name === "Energia")?.id,
    installments: [{ due_on: "2026-12-10", amount: 20_000 }],
  });

  await page.goto("/financeiro/contas/cartoes/novo");
  await waitForHydration(page);
  await page.getByLabel("Nome").fill(CARD);
  await page.getByLabel("Bandeira").fill("Bandeira Exemplo");
  await page.getByLabel("4 últimos dígitos").fill("0000");
  await page.getByRole("combobox", { name: "Conta do débito" }).click();
  await page.getByRole("option", { name: /^Banco Exemplo/ }).click();
  await page.getByRole("button", { name: "Cadastrar cartão" }).click();
  await expect(page.getByText("Cartão cadastrado.")).toBeVisible();
  await expect(page).toHaveURL(/\/financeiro\/contas$/);
  await expect(page.getByRole("link", { name: CARD })).toBeVisible();
  await expect(page.getByText("Débito em Banco Exemplo").filter({ visible: true })).toBeVisible();
  expect(await balances(world)).toEqual({ "Banco Exemplo": 100_000, "Outro Banco": 100_000 });

  await page.goto(`/financeiro/contas-a-pagar/${bill.id}`);
  await waitForHydration(page);
  await page.getByRole("button", { name: "Dar baixa" }).first().click();
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("combobox", { name: "Pagar com" }).click();
  await page.getByRole("option", { name: new RegExp(CARD) }).click();
  await dialog.getByRole("button", { name: "Dar baixa" }).click();
  await expect(page.getByText("Baixa registrada.")).toBeVisible();
  await expect(page.getByText(`Com ${CARD}`).filter({ visible: true })).toBeVisible();

  expect(await balances(world)).toEqual({ "Banco Exemplo": 80_000, "Outro Banco": 100_000 });
  const entries = await call<Entry[]>(world, "get", "/transactions?per_page=100");
  expect(entries).toHaveLength(1);
  expect(entries[0]).toMatchObject({
    account_id: bank.id,
    amount: 20_000,
    direction: "out",
    origin: "settlement",
    title_id: bill.id,
    card: { name: CARD },
  });
  const paid = await call<Bill>(world, "get", `/titles/${bill.id}`);
  expect(paid).toMatchObject({ status: "settled", open_amount: 0, settlements: [{ card: { name: CARD } }] });

  await page.goto(`/financeiro/lancamentos?conta=${bank.id}`);
  await expect(page.getByText(`Com ${CARD}`).filter({ visible: true })).toBeVisible();

  await page.goto(`/financeiro/contas-a-pagar/${bill.id}`);
  await waitForHydration(page);
  await page.getByRole("button", { name: /^Estornar a baixa/ }).filter({ visible: true }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Estornar baixa" }).click();
  await expect(page.getByText("Baixa estornada.")).toBeVisible();

  expect(await balances(world)).toEqual({ "Banco Exemplo": 100_000, "Outro Banco": 100_000 });
  expect(await call<Entry[]>(world, "get", "/transactions?per_page=100")).toEqual([]);
  const reopened = await call<Bill>(world, "get", `/titles/${bill.id}`);
  expect(reopened).toMatchObject({ status: "open", open_amount: 20_000, settlements: [] });
});
