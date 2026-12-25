import { randomUUID } from "node:crypto";

import { expect, test, type Locator, type Page } from "@playwright/test";

import { randomCpf } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { BACKEND_LOG, logInViaApi, newPerson, registerViaApi } from "./support/real-backend";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3188";
const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
const ALREADY_SAVED = "Este registro já tinha sido salvo. Nada foi duplicado.";
const REUSED = "A tentativa anterior já foi salva. Confira na lista antes de registrar outro.";
const ROUNDS = [
  { reload: false, saved: 1 },
  { reload: true, saved: 2 },
];

type Row = { id: string; name: string; balance: number };

async function setup(page: Page) {
  const request = page.context().request;
  const person = await registerViaApi(request, newPerson("retries"));
  await logInViaApi(request, person, person.email, "sign_up");
  const newCompany = async (name: string) => {
    let id = "";
    await expect
      .poll(
        async () => {
          const created = await request.post(`${API_URL}/companies`, {
            headers: { Origin: ORIGIN },
            data: { name, document: randomCpf(), kind: "grain_merchant" },
          });
          if (created.status() === 201) id = ((await created.json()) as { data: Row }).data.id;
          return created.status();
        },
        { timeout: 20_000, intervals: [500, 1_000, 2_000] },
      )
      .toBe(201);
    const headers = { Origin: ORIGIN, "X-Company-Id": id };
    const create = async (path: string, data: unknown): Promise<string> => {
      const response = await request.post(`${API_URL}${path}`, { headers, data });
      expect(response.status(), await response.text()).toBe(201);
      return ((await response.json()) as { data: Row }).data.id;
    };
    const read = async <T>(path: string): Promise<T> => {
      const response = await request.get(`${API_URL}${path}`, { headers });
      expect(response.status(), await response.text()).toBe(200);
      return ((await response.json()) as { data: T }).data;
    };
    const newAccount = (account: string) =>
      create("/accounts", { name: account, kind: "cash", opening_balance: 0, opening_on: "2026-01-01" });
    const balance = async (account: string) => (await read<Row>(`/accounts/${account}`)).balance;
    const movements = async () => (await read<Row[]>("/transactions?per_page=100")).length;
    return { id, create, read, newAccount, balance, movements };
  };

  const company = await newCompany("Cerealista Reenvio");
  const { id: companyId, create, read, newAccount, balance, movements } = company;
  const accountId = await newAccount("Caixa Reenvio");
  const categories = await read<Row[]>("/categories?per_page=100");
  const categoryId = categories.find((category) => category.name === "Energia")?.id;
  expect(categoryId).toBeTruthy();

  await page.addInitScript((id) => window.localStorage.setItem("active_company_id", id), companyId);
  page.on("dialog", (dialog) => void dialog.accept());
  return {
    accountId,
    companyId,
    newCompany,
    create,
    read,
    newAccount,
    balance,
    movements,
    newTitle: () =>
      create("/titles", {
        kind: "payable",
        description: "Energia de setembro",
        category_id: categoryId,
        installments: [{ due_on: "2026-12-10", amount: 184_000 }],
      }),
    titles: async (kind = "payable") => (await read<Row[]>(`/titles?kind=${kind}&per_page=100`)).length,
    money: async () => ({ movements: await movements(), balance: await balance(accountId) }),
  };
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

async function open(page: Page, path: string) {
  await page.goto(path);
  await waitForHydration(page);
}

async function choose(scope: Page | Locator, page: Page, field: string, option: string | RegExp) {
  await scope.getByRole("combobox", { name: field }).click();
  await page.getByRole("option", { name: option }).click();
}

const chooseEnergia = (page: Page) => choose(page, page, "Categoria", "Energia");

async function sendTwice(
  page: Page,
  { path, reload, fill, afterReload = ALREADY_SAVED }: { path: string; reload: boolean; fill: () => Promise<Locator>; afterReload?: string },
) {
  const submit = await fill();
  const answers = await loseNextAnswer(page, path);
  await submit.click();
  await expect(page.getByRole("alert").filter({ hasText: LOST })).toBeFocused();
  expect(answers).toEqual([201]);

  if (reload) {
    await page.reload();
    await waitForHydration(page);
    await fill();
  }
  await submit.click();
  await expect(page.getByText(reload ? afterReload : ALREADY_SAVED)).toBeVisible();
}

const registerAsNew = (page: Page) => page.getByRole("button", { name: "Registrar como novo" }).click();

async function fillSettlement(page: Page): Promise<Locator> {
  await page.getByRole("button", { name: "Dar baixa", exact: true }).first().click();
  const dialog = page.getByRole("dialog", { name: "Dar baixa em Energia de setembro" });
  await expect(dialog.getByRole("combobox", { name: "Pagar com" })).toContainText("Caixa Reenvio");
  await dialog.getByRole("textbox", { name: "Valor pago" }).fill("500,00");
  return dialog.getByRole("button", { name: "Dar baixa", exact: true });
}

test("a bill whose answer was lost is saved once, also after a reload", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await setup(page);
  for (const { reload, saved } of ROUNDS) {
    await open(page, "/financeiro/contas-a-pagar/nova");
    await sendTwice(page, {
      path: "/titles",
      reload,
      fill: async () => {
        await page.getByRole("textbox", { name: "Descrição" }).fill("Energia de setembro");
        await chooseEnergia(page);
        await page.getByRole("textbox", { name: "Valor total" }).fill("1.840,00");
        return page.getByRole("button", { name: "Registrar conta a pagar" });
      },
    });
    expect(await world.titles()).toBe(saved);
  }
  await expect(page.getByRole("link", { name: "Ver contas a pagar (abre em outra aba)" })).toBeVisible();
  await registerAsNew(page);
  await expect(page.getByText("Conta a pagar registrada.")).toBeVisible();
  expect(await world.titles()).toBe(3);
});

test("a baixa whose answer was lost pays once, also after a reload", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await setup(page);
  const titleId = await world.newTitle();
  for (const { reload, saved } of ROUNDS) {
    await open(page, `/financeiro/contas-a-pagar/${titleId}`);
    await sendTwice(page, { path: "/settlements", reload, fill: () => fillSettlement(page), afterReload: REUSED });
    expect(await world.money()).toEqual({ movements: saved, balance: -50_000 * saved });
  }
  await registerAsNew(page);
  await expect(page.getByText("Baixa registrada.")).toBeVisible();
  expect(await world.money()).toEqual({ movements: 3, balance: -150_000 });
});

test("a manual transaction whose answer was lost moves the balance once, also after a reload", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await setup(page);
  for (const { reload, saved } of ROUNDS) {
    await open(page, `/financeiro/lancamentos/novo?tipo=saida&conta=${world.accountId}`);
    await sendTwice(page, {
      path: "/transactions",
      reload,
      fill: async () => {
        await page.getByRole("textbox", { name: "Valor" }).fill("38,00");
        await page.getByRole("textbox", { name: "Descrição" }).fill("Tarifa bancária");
        await chooseEnergia(page);
        return page.getByRole("button", { name: "Registrar saída" });
      },
    });
    expect(await world.money()).toEqual({ movements: saved, balance: -3_800 * saved });
  }
  await registerAsNew(page);
  await expect(page.getByText("Saída registrada.")).toBeVisible();
  expect(await world.money()).toEqual({ movements: 3, balance: -11_400 });
});

test("two equal parts paid on purpose are both saved", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await setup(page);
  await open(page, `/financeiro/contas-a-pagar/${await world.newTitle()}`);
  for (const saved of [1, 2]) {
    const submit = await fillSettlement(page);
    await submit.click();
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(page.getByText(ALREADY_SAVED)).toHaveCount(0);
    expect(await world.money()).toEqual({ movements: saved, balance: -50_000 * saved });
  }
});

test("a conta a receber whose answer was lost is saved once, also after a reload", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await setup(page);
  const partnerId = await world.create("/partners", {
    name: "Cliente Reenvio",
    document: randomCpf(),
    types: ["customer"],
  });
  for (const { reload, saved } of ROUNDS) {
    await open(page, `/financeiro/contas-a-receber/nova?parceiro=${partnerId}`);
    await sendTwice(page, {
      path: "/titles",
      reload,
      fill: async () => {
        await expect(page.getByRole("combobox", { name: "Receber de" })).toContainText("Cliente Reenvio");
        await page.getByRole("textbox", { name: "Descrição" }).fill("Venda no balcão");
        await choose(page, page, "Categoria", "Venda de grão");
        await page.getByRole("textbox", { name: "Valor total" }).fill("1.840,00");
        return page.getByRole("button", { name: "Registrar conta a receber" });
      },
    });
    expect(await world.titles("receivable")).toBe(saved);
  }
  await registerAsNew(page);
  await expect(page.getByText("Conta a receber registrada.")).toBeVisible();
  expect(await world.titles("receivable")).toBe(3);
});

test("a transfer whose answer was lost moves both balances once, also after a reload", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await setup(page);
  const toId = await world.newAccount("Banco Reenvio");
  const money = async () => ({
    movements: await world.movements(),
    from: await world.balance(world.accountId),
    to: await world.balance(toId),
  });
  const after = (count: number) => ({ movements: 2 * count, from: -3_800 * count, to: 3_800 * count });
  for (const { reload, saved } of ROUNDS) {
    await open(page, `/financeiro/lancamentos/novo?tipo=transferencia&conta=${world.accountId}`);
    await sendTwice(page, {
      path: `/accounts/${world.accountId}/transfer`,
      reload,
      fill: async () => {
        await expect(page.getByRole("combobox", { name: "Sai da conta" })).toContainText("Caixa Reenvio");
        await choose(page, page, "Entra na conta", /^Banco Reenvio/);
        await page.getByRole("textbox", { name: "Valor" }).fill("38,00");
        return page.getByRole("button", { name: "Transferir" });
      },
    });
    expect(await money()).toEqual(after(saved));
  }
  await registerAsNew(page);
  await expect(page.getByText("Transferência registrada.")).toBeVisible();
  expect(await money()).toEqual(after(3));
});

test("the comprovante of a baixa whose answer was lost goes once, to the baixa saved first", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await setup(page);
  const titleId = await world.newTitle();
  const receipts = async () => {
    const { settlements } = await world.read<{ settlements: { documents: unknown[] }[] }>(
      `/titles/${titleId}/documents`,
    );
    return settlements.map((settlement) => settlement.documents.length).sort();
  };
  const fill = async () => {
    const submit = await fillSettlement(page);
    const dialog = page.getByRole("dialog");
    await dialog.getByRole("button", { name: /Comprovante \(opcional\)/ }).click();
    await dialog
      .locator("input[type=file]")
      .first()
      .setInputFiles({
        name: "pix.pdf",
        mimeType: "application/pdf",
        buffer: Buffer.from(`%PDF-1.4\n${randomUUID()}\n`),
      });
    await expect(dialog.getByText("pix.pdf")).toBeVisible();
    return submit;
  };
  await open(page, `/financeiro/contas-a-pagar/${titleId}`);
  await sendTwice(page, { path: "/settlements", reload: false, fill });
  await expect(page.getByText("Baixa registrada. Comprovante anexado.")).toBeVisible();
  expect(await receipts()).toEqual([1]);

  await open(page, `/financeiro/contas-a-pagar/${titleId}`);
  await sendTwice(page, { path: "/settlements", reload: true, fill, afterReload: REUSED });
  expect(await receipts()).toEqual([0, 1]);
  await registerAsNew(page);
  await expect(page.getByText("Baixa registrada. Comprovante anexado.")).toBeVisible();
  expect(await receipts()).toEqual([0, 1, 1]);
  expect(await world.money()).toEqual({ movements: 3, balance: -150_000 });
});

test("a baixa paid with a card whose answer was lost pays once, also after a reload", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await setup(page);
  const bankId = await world.create("/accounts", {
    name: "Banco do cartão",
    kind: "bank",
    opening_balance: 0,
    opening_on: "2026-01-01",
    bank: { bank_code: "001", branch: "0001", number: "0000-0" },
  });
  const cardId = await world.create("/cards", {
    kind: "debit",
    name: "Cartão da oficina",
    brand: "Bandeira Exemplo",
    last_digits: "0042",
    bank_account_id: bankId,
  });
  const titleId = await world.newTitle();
  const paid = async () => ({
    cards: (await world.read<{ card: Row | null }[]>("/transactions?per_page=100")).map(({ card }) => card?.id),
    balance: await world.balance(bankId),
  });
  const after = (count: number) => ({ cards: Array(count).fill(cardId), balance: -50_000 * count });
  for (const { reload, saved } of ROUNDS) {
    await open(page, `/financeiro/contas-a-pagar/${titleId}`);
    await sendTwice(page, {
      path: "/settlements",
      reload,
      afterReload: REUSED,
      fill: async () => {
        await page.getByRole("button", { name: "Dar baixa", exact: true }).first().click();
        const dialog = page.getByRole("dialog", { name: "Dar baixa em Energia de setembro" });
        await choose(dialog, page, "Pagar com", /^Cartão da oficina/);
        await dialog.getByRole("textbox", { name: "Valor pago" }).fill("500,00");
        return dialog.getByRole("button", { name: "Dar baixa", exact: true });
      },
    });
    expect(await paid()).toEqual(after(saved));
  }
  await registerAsNew(page);
  await expect(page.getByText("Baixa registrada.")).toBeVisible();
  expect(await paid()).toEqual(after(3));
});

test("a payment from another company's account whose answer was lost pays once, also after a reload", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await setup(page);
  const other = await world.newCompany("Fazenda Parceira");
  const offeredId = await other.newAccount("Cartão Parceira");
  const linkId = await other.create("/sharing-links", { company_id: world.companyId });
  await other.create(`/sharing-links/${linkId}/offers`, { account_id: offeredId });
  const titleId = await world.newTitle();
  const paid = async () => ({
    own: await world.movements(),
    other: await other.movements(),
    balance: await other.balance(offeredId),
    toReceive: (await other.read<Row[]>("/titles?kind=receivable&per_page=100")).length,
  });
  const after = (count: number) => ({ own: 0, other: count, balance: -50_000 * count, toReceive: count });
  for (const { reload, saved } of ROUNDS) {
    await open(page, `/financeiro/contas-a-pagar/${titleId}`);
    await sendTwice(page, {
      path: "/intercompany-payments",
      reload,
      afterReload: REUSED,
      fill: async () => {
        const submit = await fillSettlement(page);
        await choose(page.getByRole("dialog"), page, "Pagar com", /Cartão Parceira/);
        return submit;
      },
    });
    expect(await paid()).toEqual(after(saved));
  }
  await registerAsNew(page);
  await expect(page.getByText("Baixa registrada. A conta a pagar à Fazenda Parceira foi criada.")).toBeVisible();
  expect(await paid()).toEqual(after(3));
});
