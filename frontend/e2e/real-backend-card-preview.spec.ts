import { execFileSync } from "node:child_process";

import { expect, test, type APIRequestContext, type Locator, type Page } from "@playwright/test";

import { formatMoney } from "@/lib/formatters";

import { randomCpf } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { BACKEND_LOG, logInViaApi, newPerson, registerViaApi } from "./support/real-backend";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");
test.skip(!process.env.E2E_PSQL, "Runs only with the database of the backend: set E2E_PSQL to its address.");

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3100";
const PSQL = process.env.E2E_PSQL ?? "";
const PREVIEW_PATH = "/financeiro/contas/conferir-cartoes";
const OLD = "Cartão antigo";
const CLEAN = "Cartão da oficina";

type World = { request: APIRequestContext; companyId: string };
type Account = { id: string; name: string; balance: number };
type Entry = { amount: number; direction: string; origin: string; occurred_on: string };

function headers(world: World) {
  return { Origin: ORIGIN, "X-Company-Id": world.companyId };
}

async function call<T>(world: World, method: "get" | "post" | "patch", path: string, data?: unknown): Promise<T> {
  const response = await world.request[method](`${API_URL}${path}`, { headers: headers(world), data });
  expect(response.ok(), `${method} ${path}: ${await response.text()}`).toBe(true);
  return ((await response.json()) as { data: T }).data;
}

async function signUp(request: APIRequestContext, label: string): Promise<string> {
  const person = await registerViaApi(request, newPerson(label));
  await logInViaApi(request, person, person.email, "sign_up");
  return person.email;
}

async function chooseCompany(page: Page, companyId: string): Promise<void> {
  await page.addInitScript((id) => {
    window.localStorage.setItem("active_company_id", id);
    window.sessionStorage.setItem("active_company_id", id);
  }, companyId);
}

async function createCompany(request: APIRequestContext): Promise<string> {
  let companyId = "";
  await expect
    .poll(
      async () => {
        const created = await request.post(`${API_URL}/companies`, {
          headers: { Origin: ORIGIN },
          data: { name: "Cerealista Prévia E2E", document: randomCpf(), kind: "grain_merchant" },
        });
        if (created.status() === 201) companyId = ((await created.json()) as { data: { id: string } }).data.id;
        return created.status();
      },
      { timeout: 20_000, intervals: [500, 1_000, 2_000] },
    )
    .toBe(201);
  return companyId;
}

function psql(query: string): string {
  return execFileSync("psql", [PSQL, "-v", "ON_ERROR_STOP=1", "-qAtc", query], { encoding: "utf8" }).trim();
}

/** An account of kind card, as those from before the credit cards: the API opens no new one. */
function openOldCard(world: World, name: string, balance: number): Promise<Account> {
  const id = psql(`INSERT INTO finance.accounts (id, company_id, name, kind, opening_balance, opening_on, created_at)
    VALUES (gen_random_uuid(), '${world.companyId}', '${name}', 'card', ${balance}, '2026-01-01', now()) RETURNING id`);
  return call<Account>(world, "get", `/accounts/${id}`);
}

async function setUpCards(world: World): Promise<{ old: Account; clean: Account }> {
  const register = (name: string, kind: string, opening_balance: number) =>
    call<Account>(world, "post", "/accounts", {
      name,
      kind,
      opening_balance,
      opening_on: "2026-01-01",
      bank: kind === "bank" ? { bank_code: "001", branch: "1", number: "10" } : null,
    });
  const bank = await register("Banco Exemplo", "bank", 1_000_000);
  const old = await openOldCard(world, OLD, -30_000);
  const clean = await openOldCard(world, CLEAN, 0);

  const categories = await call<{ id: string; name: string }[]>(world, "get", "/categories?per_page=100");
  const category = (name: string) => categories.find((row) => row.name === name)?.id;
  const move = (account: Account, direction: "in" | "out", amount: number, occurred_on: string) =>
    call(world, "post", "/transactions", {
      account_id: account.id,
      direction,
      amount,
      occurred_on,
      description: direction === "in" ? "Estorno da loja" : "Compra na loja",
      category_id: category(direction === "in" ? "Venda de grão" : "Energia"),
    });

  await move(old, "out", 20_000, "2026-01-20");
  await call(world, "patch", `/accounts/${old.id}/close-settings`, { first_close_month: "2026-01", version: 0 });
  await call(world, "post", `/accounts/${old.id}/period-closes`, { month: "2026-01", counted_balance_cents: -50_000 });

  await move(old, "out", 5_000, "2026-02-03");
  const title = await call<{ id: string }>(world, "post", "/titles", {
    kind: "payable",
    description: "Energia da oficina",
    category_id: category("Energia"),
    installments: [{ due_on: "2026-02-10", amount: 7_000 }],
  });
  await call(world, "post", "/settlements", {
    title_id: title.id,
    installment_number: 1,
    account_id: old.id,
    amount: 7_000,
    settled_on: "2026-02-10",
  });
  await call(world, "post", `/accounts/${bank.id}/transfer`, {
    to_account_id: old.id,
    amount: 50_000,
    occurred_on: "2026-02-15",
    description: "Pagamento do cartão",
  });
  await move(old, "in", 1_500, "2026-03-02");
  await move(clean, "out", 3_000, "2026-02-10");
  return { old, clean };
}

async function everythingRead(world: World, account: Account): Promise<unknown[]> {
  const answers: unknown[] = [];
  for (const path of [
    "/accounts?per_page=100",
    `/accounts/${account.id}`,
    "/transactions?per_page=100",
    "/titles?kind=payable&per_page=100",
    "/cards?per_page=100",
  ]) {
    answers.push(await call(world, "get", path));
  }
  return answers;
}

function financeFingerprint(): string {
  return psql(`SELECT count(*) || ' ' || md5(string_agg(query_to_xml(format('SELECT t::text FROM finance.%I t ORDER BY 1', tablename), true, false, '')::text, '' ORDER BY tablename)) FROM pg_tables WHERE schemaname = 'finance'`);
}

function sumOf(entries: Entry[]): number {
  return entries.reduce((sum, { amount }) => sum + amount, 0);
}

async function answerCredit(account: Locator, opening?: { month: string; cents: number }): Promise<void> {
  await account.getByRole("radio", { name: "Cartão de crédito da companhia" }).click();
  await expect(account.getByRole("combobox", { name: "Conta que paga a fatura" })).toContainText("Banco Exemplo");
  await account.getByLabel("Bandeira").fill("Bandeira Exemplo");
  await account.getByLabel("4 últimos dígitos").fill("0000");
  await account.getByLabel("Dia do fechamento").fill("25");
  await account.getByLabel("Dia do vencimento").fill("5");
  if (opening) {
    await account.getByLabel("Fatura que fecha em").fill(opening.month);
    await account.getByLabel("Valor", { exact: true }).fill(String(opening.cents));
    await expect(account.getByText("Tudo informado.").first()).toBeVisible();
  }
  await account.getByRole("button", { name: "Calcular" }).click();
}

test("the preview shows what the statement and the balance say, and changes nothing", async ({ page }) => {
  test.setTimeout(180_000);
  const request = page.context().request;
  await signUp(request, "card-preview");
  const world = { request, companyId: await createCompany(request) };
  await chooseCompany(page, world.companyId);
  const beforeTheCards = financeFingerprint();
  const cards = await setUpCards(world);

  const accounts = await call<Account[]>(world, "get", "/accounts?per_page=100");
  const balanceOf = (id: string) => accounts.find((row) => row.id === id)?.balance ?? Number.NaN;
  const statement = await call<Entry[]>(world, "get", `/transactions?account_id=${cards.old.id}&per_page=100`);
  const entries = statement.filter((entry) => entry.occurred_on >= "2026-02-01");
  const purchases = entries.filter((entry) => entry.direction === "out");
  const payments = entries.filter((entry) => entry.direction === "in" && entry.origin === "transfer");
  const undecided = entries.filter((entry) => entry.direction === "in" && entry.origin !== "transfer");
  const owedBefore = sumOf(payments) + sumOf(undecided) - sumOf(purchases) - balanceOf(cards.old.id);
  expect([sumOf(purchases), sumOf(payments), sumOf(undecided), owedBefore, balanceOf(cards.old.id)]).toEqual([
    12_000, 50_000, 1_500, 50_000, -10_500,
  ]);
  const total = accounts.reduce((sum, { balance }) => sum + balance, 0);

  const read = await everythingRead(world, cards.old);
  const stored = financeFingerprint();
  expect(stored).not.toBe(beforeTheCards);

  await page.goto(PREVIEW_PATH);
  await waitForHydration(page);
  await expect(
    page.getByText(`Hoje: Saldo das contas ${formatMoney(total)} · A pagar em aberto ${formatMoney(0)}`),
  ).toBeVisible();

  const old = page.getByRole("region", { name: OLD, exact: true });
  await expect(old.getByText(`Deve ${formatMoney(-balanceOf(cards.old.id))}`)).toHaveCount(2);
  await expect(old.getByText("01/2026", { exact: true })).toBeVisible();
  await expect(old.getByText("01/02/2026", { exact: true })).toBeVisible();
  await expect(old.getByText(`${purchases.length} compras · ${formatMoney(sumOf(purchases))}`)).toBeVisible();
  await expect(old.getByText(`${payments.length} pagamento de fatura · ${formatMoney(sumOf(payments))}`)).toBeVisible();
  await expect(
    old.getByText(`${undecided.length} movimento a decidir · ${formatMoney(sumOf(undecided))} (entradas menos saídas)`),
  ).toBeVisible();

  await old.getByRole("radio", { name: "Cartão de outra pessoa" }).click();
  await expect(old.getByText(`${entries.length} lançamentos desde 01/02/2026`)).toBeVisible();

  await answerCredit(old, { month: "01/2026", cents: owedBefore });
  await expect(old.getByRole("heading", { name: /^Este cartão ainda não pode ser convertido/ })).toBeFocused();
  await expect(old.getByText(`O que já era devido antes de 01/02/2026: ${formatMoney(owedBefore)}`)).toBeVisible();
  await expect(old.getByText("Há 1 movimento a decidir.")).toBeVisible();
  await expect(old.getByRole("table", { name: "Hoje e com faturas" })).toHaveCount(0);
  await expect(old.getByText("Pagaria a fatura de 01/2026")).toBeVisible();
  await old.getByRole("button", { name: "Ver movimentos", exact: true }).click();
  const movement = old.getByRole("table", { name: "Movimentos a decidir" }).getByRole("row").nth(1);
  await expect(movement).toContainText("02/03/2026");
  await expect(movement).toContainText("Receita lançada à mão");
  await expect(movement).toContainText(formatMoney(sumOf(undecided)));

  const clean = page.getByRole("region", { name: CLEAN, exact: true });
  await answerCredit(clean);
  await expect(clean.getByRole("heading", { name: /^Este cartão pode ser convertido/ })).toBeFocused();
  const owed = -balanceOf(cards.clean.id);
  const compare = clean.getByRole("table", { name: "Hoje e com faturas" });
  await expect(compare.getByRole("row", { name: /^Saldo das contas/ }).getByRole("cell")).toHaveText([
    formatMoney(total),
    formatMoney(total + owed),
  ]);
  await expect(compare.getByRole("row", { name: /^A pagar em aberto/ }).getByRole("cell")).toHaveText([
    formatMoney(0),
    formatMoney(owed),
  ]);
  await expect(page.getByText("Os dados mudaram. Calcule de novo.")).toHaveCount(0);

  expect(await everythingRead(world, cards.old)).toEqual(read);
  expect(financeFingerprint()).toBe(stored);

  await old.getByRole("link", { name: "Ver no extrato" }).click();
  await expect(page).toHaveURL(/\/financeiro\/lancamentos\?conta=/);
  await expect(page.getByText("Estorno da loja").filter({ visible: true }).first()).toBeVisible();
});

test("a member who is not an owner is refused, on the screen and by the server", async ({ page, browser }) => {
  test.setTimeout(180_000);
  const request = page.context().request;
  await signUp(request, "card-preview-owner");
  const world = { request, companyId: await createCompany(request) };

  const context = await browser.newContext({ locale: "pt-BR", timezoneId: "America/Sao_Paulo" });
  const other = await context.newPage();
  const contact = await signUp(context.request, "card-preview-member");
  await expect
    .poll(
      async () => {
        const added = await request.post(`${API_URL}/members`, {
          headers: headers(world),
          data: { contact, role: "restricted", permissions: ["account:read", "account:update", "transaction:read"] },
        });
        return added.status();
      },
      { timeout: 20_000, intervals: [500, 1_000, 2_000] },
    )
    .toBe(201);
  await chooseCompany(other, world.companyId);
  const asked: string[] = [];
  other.on("request", (sent) => {
    if (sent.url().endsWith("/card-accounts/preview")) asked.push(sent.method());
  });
  await other.goto(PREVIEW_PATH);
  await waitForHydration(other);
  await expect(other.getByText("Só o dono da companhia pode ver esta tela.")).toBeVisible();
  expect(asked).toEqual([]);

  const preview = (from: APIRequestContext) =>
    from.post(`${API_URL}/card-accounts/preview`, { headers: headers(world), data: {} });
  expect((await preview(request)).status()).toBe(200);
  const refused = await preview(context.request);
  expect(refused.status()).toBe(403);
  expect(((await refused.json()) as { error: { code: string } }).error.code).toBe("forbidden");
  await context.close();
});
