import { randomUUID } from "node:crypto";

import { expect, test, type Locator, type Page } from "@playwright/test";

import { randomCpf, randomMobile } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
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

test("a purchase that leaves the balance negative and whose answer was lost moves the grain once, also after a reload", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await setup(page);
  const { productId } = await grainRecords(world, "producer");
  await world.create("/board-prices", { product_id: productId, price_per_sack: 12_000 });
  const count = async () => ({
    purchases: (await world.read<Row[]>("/purchases?per_page=100")).length,
    titles: await world.titles(),
  });
  const grain = async () =>
    (await world.read<{ quantity: number }[]>("/stock-balances?company_stock=true&per_page=100")).map((row) => row.quantity);
  const submit = page.getByRole("button", { name: "Registrar compra", exact: true });
  const confirm = page.getByRole("button", { name: "Lançar assim" });
  const fill = async () => {
    await choose(page, page, "Produtor", /^Parceiro do Grão/);
    await choose(page, page, "Produto", /^Soja Reenvio/);
    await choose(page, page, "Safra", /^Soja Reenvio 2026/);
    await page.getByRole("textbox", { name: "Quantidade" }).fill("200");
    await expect(page.getByText(/^Lousa usada: R\$/)).toBeVisible();
  };
  for (const { reload, saved } of ROUNDS) {
    await open(page, "/comercial/compras/nova");
    await fill();
    await submit.click();
    await expect(confirm).toBeVisible();
    const answers = await loseNextAnswer(page, "/purchases");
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
    expect(await count()).toEqual({ purchases: saved, titles: saved });
    await expect.poll(grain, { timeout: 30_000 }).toEqual([12_000_000 * saved]);
  }
  await registerAsNew(page);
  await confirm.click();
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
