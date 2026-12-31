import { randomUUID } from "node:crypto";

import { expect, test, type Locator, type Page } from "@playwright/test";

import { randomCpf, randomMobile } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { answerNote } from "./support/producer-note";
import {
  BACKEND_LOG,
  codeFor,
  codesSent,
  hasNewCode,
  logInViaApi,
  newPerson,
  registerViaApi,
  typeCode,
  waitForAuthLimit,
  type Person,
} from "./support/real-backend";
import { checkTheCompanyLater } from "./support/session-ends";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3188";
const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
const ALREADY_SAVED = "Este registro já tinha sido salvo. Nada foi duplicado.";
const REUSED = "O registro anterior já foi salvo. Confira na lista antes de registrar outro.";
const ROUNDS = [
  { reload: false, saved: 1 },
  { reload: true, saved: 2 },
];

type Row = { id: string; name: string; balance: number };

async function setup(page: Page, kind: "grain_merchant" | "farm" = "grain_merchant") {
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
            data: { name, document: randomCpf(), kind },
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
    person,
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
  const combobox = scope.getByRole("combobox", { name: field, exact: field === "Produto" });
  await combobox.click();
  await page.getByRole("option", { name: option }).click();
  await expect(page.getByRole("listbox")).toHaveCount(0);
  await expect(combobox).toBeFocused();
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

const registerAsNew = (page: Page) => page.getByRole("button", { name: "Registrar outro" }).click();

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

async function signInAgain(page: Page, person: Person) {
  const signIn = page.url();
  const seen = codesSent(person.id, "login");
  for (let attempt = 0; ; attempt += 1) {
    await waitForAuthLimit();
    await open(page, signIn);
    await page.getByRole("textbox", { name: "E-mail ou celular" }).fill(person.email);
    const asked = page.waitForResponse(
      (response) => response.url().endsWith("/auth/codes") && response.request().method() === "POST",
    );
    await page.getByRole("button", { name: "Receber código" }).click();
    const status = (await asked).status();
    if (status !== 429) {
      expect(status).toBe(202);
      if (await hasNewCode(person.id, seen)) break;
    }
    expect(attempt, "the login code was held back on every attempt").toBeLessThan(2);
    await page.waitForTimeout(65_000);
  }
  await typeCode(page, await codeFor(person.id, "login", seen));
}

test("a bill sent again after the session ended during its save is saved once", async ({ page }) => {
  test.setTimeout(300_000);
  const world = await setup(page);
  const fill = async () => {
    await page.getByRole("textbox", { name: "Descrição" }).fill("Energia de setembro");
    await chooseEnergia(page);
    await page.getByRole("textbox", { name: "Valor total" }).fill("1.840,00");
  };
  const submit = page.getByRole("button", { name: "Registrar conta a pagar" });
  await open(page, "/financeiro/contas-a-pagar/nova");
  await fill();

  const answers: number[] = [];
  let lose = () => {};
  const lost = new Promise<void>((resolve) => (lose = resolve));
  await page.route(
    `${API_URL}/titles`,
    async (route) => {
      answers.push((await route.fetch()).status());
      await lost;
      await route.abort("connectionreset");
    },
    { times: 1 },
  );
  await submit.click();
  await expect.poll(() => answers).toEqual([201]);
  await waitForAuthLimit();
  const ended = await page.context().request.delete(`${API_URL}/auth/sessions/current`, { headers: { Origin: ORIGIN } });
  expect(ended.ok(), await ended.text()).toBe(true);
  await checkTheCompanyLater(page);
  await expect(page).toHaveURL(/\/entrar\?retorno=.*motivo=sessao$/);
  lose();
  await expect(page.getByText(LOST)).toBeVisible();

  await signInAgain(page, world.person);
  await expect(page).toHaveURL(/\/financeiro\/contas-a-pagar\/nova/, { timeout: 15_000 });
  await fill();
  await submit.click();
  await expect(page.getByRole("alert").filter({ hasText: ALREADY_SAVED })).toBeFocused();
  expect(await world.titles()).toBe(1);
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
        await expect(page.getByRole("combobox", { name: "Conta", exact: true })).toContainText("Caixa Reenvio");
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
        await page.getByRole("textbox", { name: "Valor total" }).fill(`1.84${saved},00`);
        return page.getByRole("button", { name: "Registrar conta a receber" });
      },
    });
    expect(await world.titles("receivable")).toBe(saved);
  }
  await registerAsNew(page);
  const warning = page.getByRole("alertdialog", { name: "Esta conta parece repetida" });
  await expect(warning).toContainText("Venda no balcão: R$ 1.842,00");
  expect(await world.titles("receivable")).toBe(2);
  await warning.getByRole("button", { name: "Salvar assim mesmo" }).click();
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
    await expect(dialog.getByText("pix.pdf", { exact: true })).toBeVisible();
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

async function grainRecords(world: Awaited<ReturnType<typeof setup>>, type: string) {
  const partnerId = await world.create("/partners", {
    name: "Parceiro do Grão",
    phone: `+55${randomMobile()}`,
    document: randomCpf(),
    types: [type],
  });
  const productId = await world.create("/products", {
    name: "Soja Reenvio",
    category: "grain",
    subcategory: "soybean",
    unit: "kilogram",
  });
  const harvestId = await world.create("/harvests", {
    name: "Soja Reenvio 2026",
    crop: "soybean",
    starts_on: "2026-01-01",
    ends_on: "2027-12-31",
  });
  return { partnerId, productId, harvestId };
}

test("a purchase whose answer was lost moves the grain once, also after a reload", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await setup(page);
  const { partnerId, productId, harvestId } = await grainRecords(world, "producer");
  await world.create("/movements", {
    kind: "entry",
    lines: [{ product_id: productId, harvest_id: harvestId, owner_id: partnerId, quantity: 36_000_000 }],
  });
  await world.create("/board-prices", { product_id: productId, price_per_sack: 12_000 });
  const count = async () => ({
    purchases: (await world.read<Row[]>("/purchases?per_page=100")).length,
    titles: await world.titles(),
  });
  const grain = async () =>
    (await world.read<{ quantity: number }[]>("/stock-balances?company_stock=true&per_page=100")).map((row) => row.quantity);
  const submit = page.getByRole("button", { name: "Registrar compra", exact: true });
  const fill = async () => {
    await choose(page, page, "Produtor", /^Parceiro do Grão/);
    await choose(page, page, "Produto", /^Soja Reenvio/);
    await choose(page, page, "Safra", /^Soja Reenvio 2026/);
    await page.getByRole("textbox", { name: "Quantidade" }).fill("200");
    await answerNote(page);
    await expect(page.getByText(/^Lousa usada: R\$/)).toBeVisible();
  };
  for (const { reload, saved } of ROUNDS) {
    await open(page, "/comercial/compras/nova");
    await fill();
    const answers = await loseNextAnswer(page, "/purchases");
    await submit.click();
    await expect(page.getByRole("alert").filter({ hasText: LOST })).toBeFocused();
    expect(answers).toEqual([201]);
    if (reload) {
      await page.reload();
      await waitForHydration(page);
      await fill();
    }
    await submit.click();
    await expect(page.getByText(reload ? REUSED : ALREADY_SAVED)).toBeVisible();
    expect(await count()).toEqual({ purchases: saved, titles: saved });
    await expect.poll(grain, { timeout: 30_000 }).toEqual([12_000_000 * saved]);
  }
  await registerAsNew(page);
  await expect(page.getByText("Compra registrada.")).toBeVisible();
  expect(await count()).toEqual({ purchases: 3, titles: 3 });
  await expect.poll(grain, { timeout: 30_000 }).toEqual([36_000_000]);
});

test("a fixation whose answer was lost fixes once, also when nothing is left and after a reload", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await setup(page);
  const { partnerId, productId, harvestId } = await grainRecords(world, "customer");
  const newContract = () =>
    world.create("/contracts", {
      kind: "sale",
      partner_id: partnerId,
      product_id: productId,
      harvest_id: harvestId,
      quantity: 60_000_000,
      pricing: "to_be_fixed",
      payment_modality: "on_fixation",
      payment_term_days: 10,
      delivery_from: "2026-01-01",
      delivery_until: "2027-12-31",
    });
  const fixed = async (id: string) => (await world.read<{ fixed: number }>(`/contracts/${id}`)).fixed;
  const send = async (id: string, reload: boolean, quantity: string) => {
    await open(page, `/comercial/contratos/${id}`);
    await sendTwice(page, {
      path: "/fixations",
      reload,
      fill: async () => {
        await page.getByRole("button", { name: "Registrar fixação" }).first().click();
        const dialog = page.getByRole("dialog", { name: "Registrar fixação" });
        await dialog.getByRole("textbox", { name: "Quantidade fixada" }).fill(quantity);
        await dialog.getByRole("textbox", { name: "Preço por saca (do comprador)" }).fill("130,00");
        return dialog.getByRole("button", { name: "Registrar fixação" });
      },
    });
  };
  const whole = await newContract();
  await send(whole, false, "1000");
  expect(await fixed(whole)).toBe(60_000_000);

  const parts = await newContract();
  await send(parts, true, "400");
  expect(await fixed(parts)).toBe(24_000_000);
  await registerAsNew(page);
  await expect(page.getByText("Fixação registrada.")).toBeVisible();
  expect(await fixed(parts)).toBe(48_000_000);
});

test("a freight whose answer was lost is saved once, also after a reload", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await setup(page);
  await world.create("/partners", {
    name: "Transportadora Reenvio",
    phone: `+55${randomMobile()}`,
    document: randomCpf(),
    types: ["carrier"],
  });
  const count = async () => ({
    freights: (await world.read<Row[]>("/freights?per_page=100")).length,
    titles: await world.titles(),
  });
  for (const { reload, saved } of ROUNDS) {
    await open(page, "/financeiro/fretes/novo");
    await sendTwice(page, {
      path: "/freights",
      reload,
      fill: async () => {
        await choose(page, page, "Transportadora", /^Transportadora Reenvio/);
        await page.getByText("FOB", { exact: true }).click();
        await page.getByText("A companhia paga", { exact: true }).click();
        await choose(page, page, "Forma de cobrança", "Valor fixo");
        await page.getByRole("textbox", { name: "Valor do frete" }).fill("540,00");
        await page.getByRole("textbox", { name: "Vencimento da conta a pagar" }).fill("20/01/2027");
        return page.getByRole("button", { name: "Registrar frete" });
      },
    });
    expect(await count()).toEqual({ freights: saved, titles: saved });
  }
  await registerAsNew(page);
  await expect(page.getByText("Frete registrado.")).toBeVisible();
  expect(await count()).toEqual({ freights: 3, titles: 3 });
});

test("an input purchase whose answer was lost enters the stock once, also after a reload", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await setup(page);
  await world.create("/partners", {
    name: "Fornecedor Reenvio",
    phone: `+55${randomMobile()}`,
    document: randomCpf(),
    types: ["customer"],
  });
  await world.create("/products", { name: "Diesel Reenvio", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
  const count = async () => ({
    purchases: (await world.read<Row[]>("/input-purchases?per_page=100")).length,
    titles: await world.titles(),
  });
  const entries = async () => (await world.read<Row[]>("/movements?per_page=100")).length;
  for (const { reload, saved } of ROUNDS) {
    await open(page, "/financeiro/compras-de-insumos/nova");
    await sendTwice(page, {
      path: "/input-purchases",
      reload,
      fill: async () => {
        await choose(page, page, "Fornecedor", /^Fornecedor Reenvio/);
        await chooseEnergia(page);
        await choose(page, page, "Produto do item 1", /^Diesel Reenvio/);
        await page.getByRole("textbox", { name: "Quantidade do item 1" }).fill("2000");
        await page.getByRole("textbox", { name: "Custo total do item 1" }).fill("12.000,00");
        return page.getByRole("button", { name: "Registrar compra de insumos" });
      },
    });
    expect(await count()).toEqual({ purchases: saved, titles: saved });
    await expect.poll(entries, { timeout: 30_000 }).toBe(saved);
  }
  await registerAsNew(page);
  await expect(page.getByText("Compra de insumos registrada.")).toBeVisible();
  expect(await count()).toEqual({ purchases: 3, titles: 3 });
  await expect.poll(entries, { timeout: 30_000 }).toBe(3);
});

test("a payment to an employee whose answer was lost is saved once, also after a reload", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await setup(page);
  await world.create("/partners", {
    name: "Funcionário Reenvio",
    phone: `+55${randomMobile()}`,
    document: randomCpf(),
    types: ["employee"],
  });
  const count = async () => ({
    payments: (await world.read<Row[]>("/employee-payments?per_page=100")).length,
    titles: await world.titles(),
  });
  for (const { reload, saved } of ROUNDS) {
    await open(page, "/financeiro/pagamentos-a-funcionarios/novo");
    await sendTwice(page, {
      path: "/employee-payments",
      reload,
      fill: async () => {
        const next = page.getByRole("button", { name: "Continuar" });
        const submit = page.getByRole("button", { name: "Registrar pagamento", exact: true });
        await expect(next.or(submit)).toBeVisible();
        if (await next.isVisible()) {
          await choose(page, page, "Funcionário", /^Funcionário Reenvio/);
          await page.getByRole("textbox", { name: "Valor" }).fill("2.500,00");
          await next.click();
        }
        await expect(page.getByRole("combobox", { name: "Categoria" })).toContainText("Salários");
        return submit;
      },
    });
    expect(await count()).toEqual({ payments: saved, titles: saved });
  }
  await registerAsNew(page);
  await expect(page.getByText("Pagamento registrado.")).toBeVisible();
  expect(await count()).toEqual({ payments: 3, titles: 3 });
});

async function atLastStep(page: Page, submit: Locator) {
  await expect(page.getByRole("button", { name: "Continuar" }).or(submit)).toBeVisible();
  return submit.isVisible();
}

const nextStep = (page: Page) => page.getByRole("button", { name: "Continuar" }).click();

type World = Awaited<ReturnType<typeof setup>>;

const quantities = async (world: World) =>
  (await world.read<{ quantity: number }[]>("/stock-balances?per_page=100")).map((row) => row.quantity);

test("a movement whose answer was lost leaves the stock once, also after a reload", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await setup(page);
  const productId = await world.create("/products", {
    name: "Diesel Reenvio",
    category: "fuel",
    subcategory: "diesel_s10",
    unit: "liter",
  });
  await world.create("/movements", {
    kind: "entry",
    lines: [{ product_id: productId, quantity: 10_000_000, cost: 6_000_000 }],
  });
  const exits = async () => (await world.read<Row[]>("/movements?kind=exit&per_page=100")).length;
  for (const { reload, saved } of ROUNDS) {
    await open(page, "/estoque/movimentos/novo");
    await sendTwice(page, {
      path: "/movements",
      reload,
      fill: async () => {
        const submit = page.getByRole("button", { name: "Registrar saída", exact: true });
        if (await atLastStep(page, submit)) return submit;
        await page.getByRole("radio", { name: "Saída" }).click();
        await nextStep(page);
        await choose(page, page, "Produto", /^Diesel Reenvio/);
        await page.getByRole("textbox", { name: "Quantidade" }).fill("1000");
        return submit;
      },
    });
    expect(await exits()).toBe(saved);
    expect(await quantities(world)).toEqual([10_000_000 - 1_000_000 * saved]);
  }
  await registerAsNew(page);
  await expect(page.getByText("Saída registrada.")).toBeVisible();
  expect(await exits()).toBe(3);
  expect(await quantities(world)).toEqual([7_000_000]);
});

test("a confirmed movement whose answer was lost leaves the partner's balance once, also after a reload", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await setup(page);
  await grainRecords(world, "producer");
  const submit = page.getByRole("button", { name: "Registrar saída", exact: true });
  const confirm = page.getByRole("button", { name: "Lançar assim" });
  const fill = async () => {
    if (await atLastStep(page, submit)) return;
    await page.getByRole("radio", { name: "Saída" }).click();
    await nextStep(page);
    await choose(page, page, "Produto", /^Soja Reenvio/);
    await choose(page, page, "De quem é o estoque", /^Parceiro do Grão/);
    await choose(page, page, "Safra", /^Soja Reenvio 2026/);
    await page.getByRole("textbox", { name: "Quantidade" }).fill("1000");
  };
  for (const { reload, saved } of ROUNDS) {
    await open(page, "/estoque/movimentos/novo");
    await fill();
    await submit.click();
    await expect(confirm).toBeVisible();
    const answers = await loseNextAnswer(page, "/movements");
    await confirm.click();
    await expect(page.getByRole("alert").filter({ hasText: LOST })).toBeFocused();
    expect(answers).toEqual([201]);
    if (reload) {
      await page.reload();
      await waitForHydration(page);
      await fill();
    }
    await submit.click();
    await expect(page.getByText(reload ? REUSED : ALREADY_SAVED)).toBeVisible();
    expect(await quantities(world)).toEqual([-1_000_000 * saved]);
  }
});

async function approveWaiting(page: Page, world: World): Promise<void> {
  type Waiting = { manual: { approval: { version: number } } };
  for (const { id } of await world.read<Row[]>("/tickets?manual_approval=waiting&per_page=100")) {
    const { manual } = await world.read<Waiting>(`/tickets/${id}`);
    const approved = await page.context().request.post(`${API_URL}/manual-tickets/${id}/approve`, {
      headers: { Origin: ORIGIN, "X-Company-Id": world.companyId },
      data: { version: manual.approval.version },
    });
    expect(approved.status(), await approved.text()).toBe(200);
  }
}

test("a manual ticket whose answer was lost enters the stock once, also after a reload", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await setup(page);
  await grainRecords(world, "producer");
  const tickets = async () => (await world.read<Row[]>("/tickets?per_page=100")).length;
  for (const { reload, saved } of ROUNDS) {
    await open(page, "/balanca/tickets/novo");
    await sendTwice(page, {
      path: "/manual-tickets",
      reload,
      fill: async () => {
        const submit = page.getByRole("button", { name: "Registrar ticket", exact: true });
        const plate = page.getByRole("textbox", { name: "Placa do cavalo" });
        if (await atLastStep(page, submit)) {
          await page.getByRole("button", { name: "Editar etapa O ticket" }).click();
          await plate.fill("ABC1D23");
          await page.getByRole("button", { name: "Voltar à conferência" }).click();
          return submit;
        }
        await page.getByRole("radio", { name: "Entrada" }).click();
        await choose(page, page, "Produto", /^Soja Reenvio/);
        await choose(page, page, "Produtor", /^Parceiro do Grão/);
        await plate.fill("ABC1D23");
        await nextStep(page);
        await page.getByRole("textbox", { name: "Peso bruto" }).fill("32500");
        await page.getByRole("textbox", { name: "Tara" }).fill("14500");
        await page.getByRole("textbox", { name: "Hora da 2ª pesagem" }).fill("00:01");
        await page.getByRole("button", { name: /^Mais dados/ }).click();
        await page.getByRole("radio", { name: "Pesado em outra balança" }).click();
        await nextStep(page);
        return submit;
      },
    });
    expect(await tickets()).toBe(saved);
    await approveWaiting(page, world);
    await expect.poll(() => quantities(world), { timeout: 30_000 }).toEqual([18_000_000 * saved]);
  }
  await registerAsNew(page);
  await expect(page.getByText(/^Ticket manual .+ registrado\.$/).first()).toBeVisible();
  expect(await tickets()).toBe(3);
  await approveWaiting(page, world);
  await expect.poll(() => quantities(world), { timeout: 30_000 }).toEqual([54_000_000]);
});

async function plantingRecords(world: World) {
  const propertyId = await world.create("/properties", { name: "Fazenda Reenvio" });
  const fieldId = await world.create("/fields", { name: "Talhão Reenvio", property_id: propertyId, area_m2: 2_420_000 });
  const harvestId = await world.create("/harvests", {
    name: "Soja Reenvio 2026",
    crop: "soybean",
    starts_on: "2026-01-01",
    ends_on: "2027-12-31",
  });
  await world.create("/plantings", { field_id: fieldId, harvest_id: harvestId, planted_area_m2: 2_420_000 });
}

test("a field application whose answer was lost leaves the stock once, also after a reload", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await setup(page, "farm");
  await plantingRecords(world);
  const productId = await world.create("/products", {
    name: "Herbicida Reenvio",
    category: "agrochemical",
    subcategory: "herbicide",
    unit: "liter",
  });
  await world.create("/movements", {
    kind: "entry",
    lines: [{ product_id: productId, quantity: 100_000, cost: 500_000 }],
    occurred_at: "2026-01-02T12:00:00Z",
  });
  const applications = async () => (await world.read<Row[]>("/field-applications?per_page=100")).length;
  for (const { reload, saved } of ROUNDS) {
    await open(page, "/lavoura/aplicacoes/nova");
    await sendTwice(page, {
      path: "/field-applications",
      reload,
      fill: async () => {
        const submit = page.getByRole("button", { name: "Registrar aplicação", exact: true });
        if (await atLastStep(page, submit)) return submit;
        await choose(page, page, "Talhão", /^Talhão Reenvio/);
        await nextStep(page);
        await choose(page, page, "Produto do item 1", /^Herbicida Reenvio/);
        await page.getByRole("textbox", { name: "Dose do item 1" }).fill("100");
        await expect(page.getByRole("textbox", { name: "Quantidade usada do item 1" })).toHaveValue("10");
        return submit;
      },
    });
    expect(await applications()).toBe(saved);
    await expect.poll(() => quantities(world), { timeout: 30_000 }).toEqual([100_000 - 10_000 * saved]);
  }
  await registerAsNew(page);
  await expect(page.getByText("Aplicação registrada.")).toBeVisible();
  expect(await applications()).toBe(3);
  await expect.poll(() => quantities(world), { timeout: 30_000 }).toEqual([70_000]);
});

test("a harvest record whose answer was lost is saved once, also after a reload", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await setup(page, "farm");
  await plantingRecords(world);
  const records = async () => (await world.read<Row[]>("/harvest-records?per_page=100")).length;
  for (const { reload, saved } of ROUNDS) {
    await open(page, "/lavoura/colheitas/nova");
    await sendTwice(page, {
      path: "/harvest-records",
      reload,
      fill: async () => {
        const submit = page.getByRole("button", { name: "Registrar colheita", exact: true });
        if (await atLastStep(page, submit)) return submit;
        await choose(page, page, "Talhão", /^Talhão Reenvio/);
        await nextStep(page);
        await page.getByRole("textbox", { name: "Peso líquido" }).fill("18000");
        await page.getByRole("textbox", { name: "Peso final" }).fill("17460");
        return submit;
      },
    });
    expect(await records()).toBe(saved);
  }
  await registerAsNew(page);
  await expect(page.getByText("Colheita registrada.")).toBeVisible();
  expect(await records()).toBe(3);
  expect(await quantities(world)).toEqual([]);
});

async function shareholderRecords(page: Page, world: World) {
  const records = await grainRecords(world, "customer");
  const shareholderId = await world.create("/partners", {
    name: "Sócio Reenvio",
    phone: `+55${randomMobile()}`,
    document: randomCpf(),
    types: ["producer"],
  });
  const settings = await page.context().request.patch(`${API_URL}/finance/settings`, {
    headers: { Origin: ORIGIN, "X-Company-Id": world.companyId },
    data: { shareholder_ids: [shareholderId] },
  });
  expect(settings.status(), await settings.text()).toBe(200);
  return { ...records, shareholderId };
}

test("a contract whose answer was lost is saved once, with one number and one commission, also after a reload", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await setup(page);
  await grainRecords(world, "customer");
  await world.create("/partners", {
    name: "Corretor Reenvio",
    phone: `+55${randomMobile()}`,
    document: randomCpf(),
    types: ["broker"],
  });
  const count = async () => {
    const contracts = await world.read<{ number: string }[]>("/contracts?per_page=100");
    return { contracts: contracts.length, numbers: new Set(contracts.map((row) => row.number)).size, titles: await world.titles() };
  };
  for (const { reload, saved } of ROUNDS) {
    await open(page, "/comercial/contratos/novo");
    await sendTwice(page, {
      path: "/contracts",
      reload,
      fill: async () => {
        const submit = page.getByRole("button", { name: "Cadastrar contrato", exact: true });
        if (await atLastStep(page, submit)) return submit;
        await page.getByRole("radio", { name: "Venda" }).click();
        await choose(page, page, "Comprador", /^Parceiro do Grão/);
        await choose(page, page, "Produto", /^Soja Reenvio/);
        await expect(page.getByRole("combobox", { name: "Safra" })).toContainText("Soja Reenvio 2026");
        await nextStep(page);
        await page.getByRole("textbox", { name: "Quantidade" }).fill("500");
        await page.getByRole("textbox", { name: /^Preço por saca/ }).fill("130,00");
        await nextStep(page);
        await page.getByRole("radio", { name: "Sobre rodas" }).click();
        await nextStep(page);
        await expect(page.getByRole("heading", { level: 2, name: "Troca por insumos (opcional)" })).toBeVisible();
        await nextStep(page);
        await expect(page.getByRole("heading", { level: 2, name: "Entrega" })).toBeVisible();
        await nextStep(page);
        await page.getByRole("button", { name: "Corretor (opcional)" }).click();
        await page.getByRole("combobox", { name: /^Corretor/ }).click();
        await page.getByRole("option", { name: /^Corretor Reenvio/ }).click();
        await page.getByRole("radio", { name: "Valor fixo" }).click();
        await page.getByRole("textbox", { name: "Valor da comissão" }).fill("500,00");
        await page.getByRole("textbox", { name: /Data de pagamento ao corretor/ }).fill("10/12/2026");
        return submit;
      },
    });
    expect(await count()).toEqual({ contracts: saved, numbers: saved, titles: saved });
  }
  await registerAsNew(page);
  await expect(page.getByText(/^Contrato .+ cadastrado\.$/).first()).toBeVisible();
  expect(await count()).toEqual({ contracts: 3, numbers: 3, titles: 3 });
});

test("a partner contract whose answer was lost is saved once, also after a reload", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await setup(page);
  await shareholderRecords(page, world);
  const contracts = async () => (await world.read<Row[]>("/partner-contracts?per_page=100")).length;
  for (const { reload, saved } of ROUNDS) {
    await open(page, "/comercial/contratos-de-socios/novo");
    await sendTwice(page, {
      path: "/partner-contracts",
      reload,
      fill: async () => {
        await choose(page, page, "Vendedor (sócio)", /^Sócio Reenvio/);
        await choose(page, page, "Comprador", /^Parceiro do Grão/);
        await choose(page, page, "Produto", /^Soja Reenvio/);
        await expect(page.getByRole("combobox", { name: "Safra" })).toContainText("Soja Reenvio 2026");
        await page.getByRole("textbox", { name: "Quantidade" }).fill("500");
        await page.getByRole("textbox", { name: "Preço por saca" }).fill("130,00");
        await page.getByRole("textbox", { name: "De", exact: true }).fill("01/02/2026");
        await page.getByRole("textbox", { name: "Até", exact: true }).fill("30/06/2027");
        return page.getByRole("button", { name: "Cadastrar contrato de sócio", exact: true });
      },
    });
    expect(await contracts()).toBe(saved);
  }
  await registerAsNew(page);
  await expect(page.getByText(/^Contrato de sócio .+ cadastrado\.$/).first()).toBeVisible();
  expect(await contracts()).toBe(3);
});

test("a service contract whose answer was lost is saved once, also after a reload", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await setup(page);
  await grainRecords(world, "customer");
  const count = async () => ({
    contracts: (await world.read<Row[]>("/service-contracts?per_page=100")).length,
    categories: (await world.read<Row[]>("/categories?per_page=100")).filter((row) => /^Receita de (limpeza|secagem)$/.test(row.name)).length,
  });
  for (const { reload, saved } of ROUNDS) {
    await open(page, "/comercial/contratos/servico/novo");
    await sendTwice(page, {
      path: "/service-contracts",
      reload,
      fill: async () => {
        const submit = page.getByRole("button", { name: "Cadastrar contrato de serviço", exact: true });
        if (await atLastStep(page, submit)) return submit;
        await choose(page, page, "Cliente", /^Parceiro do Grão/);
        await choose(page, page, "Produto", /^Soja Reenvio/);
        await expect(page.getByRole("combobox", { name: "Safra" })).toContainText("Soja Reenvio 2026");
        await nextStep(page);
        await page.getByRole("checkbox", { name: "Limpeza" }).click();
        await page.getByRole("radio", { name: "Por saca" }).click();
        await page.getByRole("textbox", { name: /Preço da limpeza/ }).fill("1,50");
        await nextStep(page);
        await page.getByRole("radio", { name: /No dia da medição/ }).click();
        await nextStep(page);
        await expect(page.getByRole("heading", { level: 2, name: /^Estimativa e observações/ })).toBeVisible();
        await nextStep(page);
        return submit;
      },
    });
    expect(await count()).toEqual({ contracts: saved, categories: 2 });
  }
  await registerAsNew(page);
  await expect(page.getByText(/^Contrato de serviço .+ cadastrado\.$/).first()).toBeVisible();
  expect(await count()).toEqual({ contracts: 3, categories: 2 });
});

test("a reference price whose answer was lost is saved once, also after a newer one and a reload", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await setup(page);
  const { shareholderId, productId, harvestId } = await shareholderRecords(page, world);
  await world.create("/movements", {
    kind: "exit",
    confirm_negative_balance: true,
    lines: [{ product_id: productId, owner_id: shareholderId, harvest_id: harvestId, quantity: 6_000_000 }],
  });
  type Price = { price_per_sack: number; set_at: string } | null;
  const current = async (): Promise<Price> =>
    (
      await world.read<{ shareholder_owes: { grain_debts: { items: { reference_price: Price }[] } } }>(
        `/shareholder-positions/${shareholderId}`,
      )
    ).shareholder_owes.grain_debts.items[0]?.reference_price ?? null;
  const submit = page.getByRole("button", { name: "Salvar preço" });
  const fill = async (price: string) => {
    await page.getByRole("button", { name: /preço de referência do Soja Reenvio$/ }).click();
    await page.getByRole("textbox", { name: "Preço de referência" }).fill(price);
  };
  await open(page, `/financeiro/posicao-de-socios/${shareholderId}`);
  await fill("60,00");
  const answers = await loseNextAnswer(page, "/shareholder-reference-prices");
  await submit.click();
  await expect(page.getByRole("alert").filter({ hasText: LOST })).toBeFocused();
  expect(answers).toEqual([201]);

  await world.create("/shareholder-reference-prices", {
    partner_id: shareholderId,
    product_id: productId,
    price_per_sack: 7_000,
  });
  const newest = await current();
  expect(newest?.price_per_sack).toBe(7_000);
  await page.reload();
  await waitForHydration(page);
  await fill("60,00");
  await submit.click();
  await expect(page.getByText(ALREADY_SAVED)).toBeVisible();
  await expect(page.getByText(/^Preço atual: R\$\s70,00\/sc/)).toBeVisible();
  expect(await current()).toEqual(newest);

  await registerAsNew(page);
  await expect(page.getByText("Preço de referência salvo.")).toBeVisible();
  expect((await current())?.price_per_sack).toBe(6_000);
});

test("a partner whose answer was lost is saved once, also after a reload", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await setup(page);
  const partners = async () => (await world.read<Row[]>("/partners?per_page=100")).length;
  const goOn = page.getByRole("alertdialog").getByRole("button", { name: "Continuar" });
  const submit = page.getByRole("button", { name: "Cadastrar parceiro", exact: true });
  const fill = async (name: string) => {
    await page.getByRole("textbox", { name: "Nome" }).fill(name);
    await page.getByRole("radio", { name: "Pessoa física" }).click();
    await page.getByRole("checkbox", { name: "Cliente" }).click();
    return submit;
  };
  await open(page, "/parceiros/novo");
  await sendTwice(page, { path: "/partners", reload: false, fill: () => fill("Maria Reenvio") });
  expect(await partners()).toBe(1);

  await open(page, "/parceiros/novo");
  await fill("José Reenvio");
  const answers = await loseNextAnswer(page, "/partners");
  await submit.click();
  await expect(page.getByRole("alert").filter({ hasText: LOST })).toBeFocused();
  expect(answers).toEqual([201]);
  await page.reload();
  await waitForHydration(page);
  await fill("José Reenvio");
  await submit.click();
  await goOn.click();
  await expect(page.getByText(ALREADY_SAVED)).toBeVisible();
  expect(await partners()).toBe(2);
  await registerAsNew(page);
  await goOn.click();
  await expect(page.getByText("Parceiro cadastrado.")).toBeVisible();
  expect(await partners()).toBe(3);
});

test("a new employee whose person's answer was lost is registered once, with one person", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await setup(page);
  const submit = page.getByRole("button", { name: "Cadastrar funcionário", exact: true });
  await open(page, "/funcionarios/novo");
  await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill(randomCpf());
  await page.getByRole("textbox", { name: "Nome" }).fill("José Reenvio");
  await nextStep(page);
  await page.getByRole("radio", { name: /^Diarista/ }).click();
  await page.getByRole("textbox", { name: "Função" }).fill("Operador");
  const answers = await loseNextAnswer(page, "/partners");
  await submit.click();
  await expect(page.getByRole("alert").filter({ hasText: LOST })).toBeFocused();
  expect(answers).toEqual([201]);
  await submit.click();
  await expect(page.getByText("Funcionário cadastrado.")).toBeVisible();
  expect((await world.read<Row[]>("/partners?per_page=100")).length).toBe(1);
  expect((await world.read<Row[]>("/employees?status=all&per_page=100")).length).toBe(1);
});
