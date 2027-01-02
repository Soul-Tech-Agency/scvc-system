import { expect, type Page, test } from "@playwright/test";

import { randomCpf, randomMobile } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { BACKEND_LOG } from "./support/real-backend";
import { api, checkAccessible, dayInBrasilia, newWorld, picture, type World } from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const FARM = "Fazenda do Sócio Exemplo";
const FIRST = "João Exemplo";
const SECOND = "Maria Exemplo";
const DEBT = new RegExp(`${FARM} deve à Cerealista: R\\$\\s500,00\\. Fora do total\\.`);

type Position = {
  company_owes: { total: number };
  shareholder_owes: { total: number };
  net: { amount: number };
  farm_debts: { farm_name: string; open_amount: number }[];
};

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

test("moves a farm's debt to the sócio the owner chooses, and back to the CPF, without changing any total", async ({ page }) => {
  test.setTimeout(240_000);
  const world = await newWorld(page, "sociofazenda");
  const document = randomCpf();
  const { id: farmId } = await api<{ id: string }>(world, "post", "/companies", { name: FARM, document, kind: "farm" });
  const farm: World = { ...world, companyId: farmId };

  const partner = (name: string, cpf: string) =>
    api<{ id: string }>(world, "post", "/partners", { name, document: cpf, phone: `+55${randomMobile()}`, types: ["producer"] });
  const first = await partner(FIRST, document);
  const second = await partner(SECOND, randomCpf());
  await api(world, "patch", "/finance/settings", { shareholder_ids: [first.id, second.id] });

  const category = (company: World, name: string, kind: string) =>
    api<{ id: string }>(company, "post", "/categories", { name, kind });
  const income = await category(world, "Receita Exemplo", "income");
  await api(world, "post", "/titles", {
    kind: "receivable",
    description: "Conta do sócio",
    partner_id: first.id,
    category_id: income.id,
    installments: [{ due_on: dayInBrasilia(10), amount: 30_000 }],
  });

  const account = await api<{ id: string }>(world, "post", "/accounts", {
    name: "Caixa Exemplo",
    kind: "cash",
    opening_balance: 0,
    opening_on: "2026-01-01",
  });
  const link = await api<{ id: string }>(world, "post", "/sharing-links", { company_id: farmId });
  await api(world, "post", `/sharing-links/${link.id}/offers`, { account_id: account.id });
  const expense = await category(farm, "Despesa Exemplo", "expense");
  const bill = await api<{ id: string }>(farm, "post", "/titles", {
    kind: "payable",
    description: "Conta da fazenda",
    category_id: expense.id,
    installments: [{ due_on: dayInBrasilia(), amount: 50_000 }],
  });
  await api(farm, "post", "/intercompany-payments", {
    title_id: bill.id,
    installment_number: 1,
    account_id: account.id,
    amount: 50_000,
    settled_on: dayInBrasilia(),
  });

  const position = (id: string) => api<Position>(world, "get", `/shareholder-positions/${id}`);
  const totals = async (id: string) => {
    const { company_owes, shareholder_owes, net } = await position(id);
    return [company_owes.total, shareholder_owes.total, net.amount];
  };
  const debts = async (id: string) => (await position(id)).farm_debts;
  const owed = [{ farm_name: FARM, open_amount: 50_000 }];
  await expect.poll(() => debts(first.id), { timeout: 30_000 }).toEqual(owed);
  const before = { first: await totals(first.id), second: await totals(second.id) };
  expect(before.first[1]).toBe(30_000);

  const balance = page.getByRole("region", { name: "Saldo após o encontro" });
  const farms = page.getByRole("region", { name: "Fazendas do sócio (fora do total)" });
  const shown = async (id: string, has: boolean) => {
    await open(page, `/parceiros/${id}/posicao`);
    await expect(balance).toBeVisible();
    if (has) await expect(farms).toContainText(DEBT);
    else await expect(farms).toHaveCount(0);
    return balance.innerText();
  };
  const dialog = page.getByRole("dialog", { name: "De quem é esta fazenda?" });
  const choose = async (option: string) => {
    await page.getByRole("button", { name: `Escolher sócio de ${FARM}` }).click();
    await dialog.getByRole("combobox", { name: "Sócio" }).click();
    await page.getByRole("option", { name: option, exact: true }).click();
    await dialog.getByRole("button", { name: "Salvar", exact: true }).click();
    await expect(dialog).toHaveCount(0);
  };
  const settings = "/financeiro/configuracoes#fazendas-dos-socios";

  const firstBalance = await shown(first.id, true);
  await checkAccessible(page);
  await picture(page, "sf-01-pelo-cpf");
  const secondBalance = await shown(second.id, false);

  await open(page, settings);
  await expect(page.getByText(`De ${FIRST}, pelo CPF.`)).toBeVisible();
  await choose(SECOND);
  await expect(page.getByText(new RegExp(`^De ${SECOND}\\. Escolha de .+ em .+\\.$`))).toBeVisible();
  await expect(page.getByText(`Pelo CPF seria de ${FIRST}.`)).toBeVisible();
  await checkAccessible(page);
  await picture(page, "sf-02-escolhido");

  expect(await shown(first.id, false)).toBe(firstBalance);
  expect(await shown(second.id, true)).toBe(secondBalance);
  await checkAccessible(page);
  await picture(page, "sf-03-na-posicao-do-escolhido");
  expect(await debts(first.id)).toEqual([]);
  expect(await debts(second.id)).toEqual(owed);
  expect({ first: await totals(first.id), second: await totals(second.id) }).toEqual(before);

  await open(page, settings);
  await choose(`Pelo CPF (${FIRST})`);
  await expect(page.getByText(`De ${FIRST}, pelo CPF.`)).toBeVisible();

  expect(await shown(first.id, true)).toBe(firstBalance);
  expect(await shown(second.id, false)).toBe(secondBalance);
  expect({ first: await totals(first.id), second: await totals(second.id) }).toEqual(before);
});
