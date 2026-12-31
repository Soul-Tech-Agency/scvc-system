import { expect, test, type Page } from "@playwright/test";

import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { BACKEND_LOG } from "./support/real-backend";
import {
  api,
  checkAccessible,
  dayInBrasilia,
  grain,
  monthsAgo,
  newPartner,
  newWorld,
  picture,
  sacks,
  type World,
} from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

type Allocation = { contract_id: string; quantity: number; title_amount: number | null };
type Sale = {
  id: string;
  status: string;
  title_id: string | null;
  title_amount: number | null;
  title_next_due_on: string | null;
  allocations: Allocation[];
};

async function open(page: Page, path: string) {
  await page.goto(path);
  await waitForHydration(page);
}

async function refusedCode(world: World, path: string, data: unknown): Promise<string | undefined> {
  const response = await world.request.post(`${API_URL}${path}`, {
    headers: { Origin: process.env.E2E_ORIGIN ?? "http://localhost:3100", "X-Company-Id": world.companyId },
    data,
  });
  return ((await response.json()) as { error?: { code: string } }).error?.code;
}

async function bought(world: World, purchase: Record<string, unknown>) {
  const { producer_id: owner_id, product_id, harvest_id, quantity } = purchase;
  await api(world, "post", "/movements", { kind: "entry", lines: [{ product_id, harvest_id, owner_id, quantity }] });
  const { id } = await api<{ id: string }>(world, "post", "/purchases", {
    purchased_on: dayInBrasilia(),
    ...purchase,
  });
  await expect
    .poll(
      async () =>
        (await api<{ stock_movement_id: string | null }>(world, "get", `/purchases/${id}`)).stock_movement_id !== null,
      { timeout: 30_000 },
    )
    .toBe(true);
}

async function pendingSale(world: World) {
  const soy = await grain(world);
  const buyer = await newPartner(world, "Compradora E2E", "customer");
  const line = { product_id: soy.productId, harvest_id: soy.harvestId };
  await api(world, "post", "/movements", { kind: "entry", lines: [{ ...line, quantity: sacks(1000) }] });
  await api(world, "post", "/movements", {
    kind: "exit",
    counterparty_id: buyer.id,
    lines: [{ ...line, quantity: sacks(100) }],
  });
  const list = () => api<Sale[]>(world, "get", `/sales?buyer_id=${buyer.id}`);
  await expect.poll(async () => (await list()).length, { timeout: 30_000 }).toBe(1);
  const [sale] = await list();
  return { soy, buyer, saleId: sale.id, read: () => api<Sale>(world, "get", `/sales/${sale.id}`) };
}

test("prices a sale and creates its receivable once, due by the company's term", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "venda");
  await api(world, "patch", "/finance/settings", { buyer_payment_business_days: 5 });
  const { saleId, read } = await pendingSale(world);
  const { sale: term } = await api<{ sale: { due_on: string } }>(
    world,
    "get",
    `/finance/default-due?on=${dayInBrasilia()}`,
  );

  await open(page, `/comercial/vendas/${saleId}`);
  await page
    .getByRole("status")
    .filter({ hasText: "A venda ainda não gerou conta a receber." })
    .getByRole("button", { name: "Definir comprador e preço", exact: true })
    .click();
  const dialog = page.getByRole("dialog", { name: "Definir o comprador e o preço" });
  await dialog.getByRole("textbox", { name: "Preço por saca" }).fill("130,00");
  await expect(dialog.getByRole("textbox", { name: "Vencimento" })).toHaveValue(term.due_on.split("-").reverse().join("/"));
  await checkAccessible(page);
  await dialog.getByRole("button", { name: "Definir comprador e preço", exact: true }).click();
  await expect(page.getByText("Venda precificada.").first()).toBeVisible();

  await expect.poll(async () => (await read()).title_amount, { timeout: 30_000 }).toBe(1_300_000);
  const priced = await read();
  expect(priced.status).toBe("priced");
  expect(priced.title_next_due_on).toBe(term.due_on);
  expect(await api<unknown[]>(world, "get", "/titles?kind=receivable")).toHaveLength(1);
  await picture(page, "venda-precificada");
});

test("divides a sale between two contracts, one receivable for each part", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "divisao");
  const { soy, buyer, saleId, read } = await pendingSale(world);
  const contract = async (count: number, price: number, from: number) =>
    (
      await api<{ id: string }>(world, "post", "/contracts", {
        kind: "sale",
        partner_id: buyer.id,
        product_id: soy.productId,
        harvest_id: soy.harvestId,
        quantity: sacks(count),
        pricing: "fixed",
        price_per_sack: price,
        payment_modality: "on_delivery",
        delivery_from: dayInBrasilia(from),
        delivery_until: dayInBrasilia(60),
      })
    ).id;
  const first = await contract(60, 13_000, -20);
  const second = await contract(80, 14_000, -10);

  await open(page, `/comercial/vendas/${saleId}/dividir`);
  await expect(page.getByRole("heading", { level: 1, name: "Dividir a venda entre contratos" })).toBeVisible();
  await expect(page.getByRole("textbox", { name: "Quantidade da linha 2, em kg" })).toBeVisible();
  await checkAccessible(page);
  await page.getByRole("button", { name: "Salvar divisão" }).click();
  await expect(page).toHaveURL(new RegExp(`/comercial/vendas/${saleId}$`));

  await expect
    .poll(
      async () =>
        (await read()).allocations.map(({ contract_id, quantity, title_amount }) => [contract_id, quantity, title_amount]),
      { timeout: 30_000 },
    )
    .toEqual([
      [first, sacks(60), 780_000],
      [second, sacks(40), 560_000],
    ]);
  await picture(page, "venda-dividida");
});

test("closes a short purchase contract and charges the difference once", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "diferenca");
  const soy = await grain(world);
  const producer = await newPartner(world, "Produtor E2E", "producer");
  const contract = await api<{ id: string }>(world, "post", "/contracts", {
    kind: "purchase",
    partner_id: producer.id,
    product_id: soy.productId,
    harvest_id: soy.harvestId,
    quantity: sacks(1000),
    pricing: "fixed",
    price_per_sack: 10_000,
    payment_modality: "on_delivery",
    delivery_from: dayInBrasilia(-20),
    delivery_until: dayInBrasilia(60),
  });
  await bought(world, {
    producer_id: producer.id,
    product_id: soy.productId,
    harvest_id: soy.harvestId,
    quantity: sacks(400),
    contract: { contract_id: contract.id },
  });
  await api(world, "post", "/board-prices", { product_id: soy.productId, price_per_sack: 12_000 });
  type Closed = { status: string; shortfall?: { amount: number; title_id: string | null } };
  const read = () => api<Closed>(world, "get", `/contracts/${contract.id}`);
  expect(await api<unknown[]>(world, "get", "/titles?kind=receivable")).toHaveLength(0);

  await open(page, `/comercial/contratos/${contract.id}`);
  await page.getByRole("button", { name: "Mais ações", exact: true }).click();
  await page.getByRole("menuitem", { name: "Encerrar contrato" }).click();
  const dialog = page.getByRole("alertdialog");
  const charge = dialog.getByRole("checkbox", { name: "Cobrar a diferença" });
  await expect(charge).not.toBeChecked();
  await charge.check();
  await expect(dialog.getByRole("textbox", { name: "Valor da diferença" })).toHaveValue("12.000,00");
  await checkAccessible(page);
  await picture(page, "contrato-cobrar-diferenca");
  await dialog.getByRole("button", { name: "Encerrar contrato" }).click();
  await expect(page.getByText(/Contrato encerrado\. Cobrança de R\$\s12\.000,00 criada\./).first()).toBeVisible();

  const closed = await read();
  expect(closed.status).toBe("closed");
  expect(closed.shortfall?.amount).toBe(1_200_000);
  const receivables = await api<{ id: string; amount: number; partner_id: string; next_due_on: string }[]>(
    world,
    "get",
    "/titles?kind=receivable",
  );
  expect(receivables).toEqual([
    expect.objectContaining({
      id: closed.shortfall?.title_id,
      amount: 1_200_000,
      partner_id: producer.id,
      next_due_on: dayInBrasilia(),
    }),
  ]);
});

test("closes a month, refuses a payment dated inside it, and closes it again after reopening", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "mes");
  const month = monthsAgo(1);
  const account = await api<{ id: string; close_settings_version: number }>(world, "post", "/accounts", {
    name: "Caixa E2E",
    kind: "cash",
    opening_balance: 100_000,
    opening_on: `${month}-01`,
  });
  await api(world, "patch", `/accounts/${account.id}/close-settings`, {
    first_close_month: month,
    version: account.close_settings_version,
  });
  const categories = await api<{ id: string; name: string }[]>(world, "get", "/categories?per_page=100");
  const monthState = async () =>
    (await api<{ state: string }>(world, "get", `/period-closes/months/${month}`)).state;

  await open(page, `/financeiro/fechamento/${month}/${account.id}`);
  await page.getByRole("textbox", { name: /^Saldo contado em/ }).fill("1000,00");
  await page.getByRole("button", { name: /^Fechar Caixa E2E em/ }).click();
  await checkAccessible(page);
  await page.getByRole("alertdialog").getByRole("button", { name: "Fechar conta" }).click();
  await expect(page.getByText(/^Conta fechada\. O mês .* também foi fechado\./).first()).toBeVisible();
  expect(await monthState()).toBe("closed");

  const backdated = {
    account_id: account.id,
    direction: "out",
    amount: 5_000,
    occurred_on: `${month}-15`,
    description: "Compra na loja",
    category_id: categories.find((category) => category.name === "Energia")?.id,
  };
  expect(await refusedCode(world, "/transactions", backdated)).toBe("period_closed");

  await open(page, "/financeiro/contas");
  await expect(page.getByText(`Fechada até ${month.slice(5)}/${month.slice(0, 4)}`)).toBeVisible();
  await page.getByRole("link", { name: "Caixa E2E" }).click();
  await expect(
    page.getByText("Esta conta tem meses fechados. Um dono precisa reabrir a conta para mudar o saldo de abertura."),
  ).toBeVisible();
  await expect(page.getByRole("textbox", { name: "Saldo inicial" })).toHaveCount(0);

  await open(page, `/financeiro/fechamento/${month}`);
  await page.getByRole("button", { name: "Reabrir mês" }).click();
  const reopen = page.getByRole("dialog");
  await reopen.getByLabel("Motivo").fill("Nota atrasada do mês passado.");
  await reopen.getByRole("button", { name: "Reabrir mês" }).click();
  await expect(page.getByText("Mês reaberto.").first()).toBeVisible();
  await page.getByRole("button", { name: "Fechar mês", exact: true }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Fechar mês" }).click();
  await expect(page.getByText("Mês fechado.").first()).toBeVisible();
  expect(await monthState()).toBe("closed");
  await picture(page, "mes-fechado");
});

test("closes a harvest, refuses a purchase of it, and accepts it after reopening", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "safra");
  const soy = await grain(world);
  const producer = await newPartner(world, "Produtor E2E", "producer");
  const purchase = {
    producer_id: producer.id,
    product_id: soy.productId,
    harvest_id: soy.harvestId,
    spot_price: {},
    price_per_sack: 10_000,
  };
  await bought(world, { ...purchase, quantity: sacks(100) });

  await open(page, `/comercial/fechamentos-de-safra/novo?safra=${soy.harvestId}`);
  await page.getByRole("button", { name: "Fechar safra", exact: true }).click();
  await checkAccessible(page);
  await page.getByRole("alertdialog").getByRole("button", { name: "Fechar safra" }).click();
  await expect(page).toHaveURL(/\/comercial\/fechamentos-de-safra\/[0-9a-f-]{36}$/);
  await expect(page.getByRole("heading", { level: 1, name: "Fechamento da Safra E2E" })).toBeVisible();

  const typedAfter = { ...purchase, quantity: sacks(10), purchased_on: dayInBrasilia() };
  expect(await refusedCode(world, "/purchases", typedAfter)).toBe("harvest_closing_in_force");

  await page.getByRole("button", { name: "Mais ações do fechamento" }).click();
  await page.getByRole("menuitem", { name: "Reabrir safra" }).click();
  const dialog = page.getByRole("dialog", { name: "Reabrir a Safra E2E?" });
  await dialog.getByRole("textbox", { name: "Motivo da reabertura" }).fill("Compra registrada depois");
  await dialog.getByRole("button", { name: "Reabrir safra" }).click();
  await expect(page.getByText("Este fechamento foi reaberto")).toBeVisible();
  await bought(world, { ...purchase, quantity: sacks(10) });
  await picture(page, "safra-reaberta");
});

test("buys 400 sc on a contract with 300 sc left at two prices, R$ 45.000,00 in all", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "acima");
  const soy = await grain(world);
  const producer = await newPartner(world, "Produtor E2E", "producer");
  const contract = await api<{ id: string }>(world, "post", "/contracts", {
    kind: "purchase",
    partner_id: producer.id,
    product_id: soy.productId,
    harvest_id: soy.harvestId,
    quantity: sacks(300),
    pricing: "fixed",
    price_per_sack: 11_000,
    payment_modality: "on_delivery",
    delivery_from: dayInBrasilia(-20),
    delivery_until: dayInBrasilia(60),
  });
  await api(world, "post", "/movements", {
    kind: "entry",
    lines: [{ product_id: soy.productId, harvest_id: soy.harvestId, owner_id: producer.id, quantity: sacks(400) }],
  });

  await open(page, `/comercial/compras/nova?contrato=${contract.id}`);
  await page.getByRole("textbox", { name: "Quantidade", exact: true }).fill("400");
  await page.getByRole("radio", { name: "Sim, a nota já está aqui" }).check();
  const above = page.getByRole("textbox", { name: "Preço das sacas acima do contrato" });
  await expect(above).toHaveValue("110,00");
  await above.fill("120,00");
  await checkAccessible(page);
  await page.getByRole("button", { name: "Registrar compra", exact: true }).click();
  const question = page.getByRole("alertdialog", { name: "Lançar acima do contrato?" });
  await expect(question).toContainText(
    /300,00\ssc a R\$\s110,00 \(preço do contrato\) e 100,00\ssc a R\$\s120,00 \(acima do contrato\): total R\$\s45\.000,00\./,
  );
  await checkAccessible(page);
  await picture(page, "compra-acima-do-contrato");
  expect(await api<unknown[]>(world, "get", "/purchases")).toHaveLength(0);
  await question.getByRole("button", { name: "Lançar assim mesmo" }).click();
  await expect(page).toHaveURL(/\/comercial\/compras\/[0-9a-f-]{36}$/);

  const purchases = await api<{ value: number; over_contract?: Record<string, number> }[]>(world, "get", "/purchases");
  expect(purchases).toEqual([
    expect.objectContaining({
      value: 4_500_000,
      over_contract: expect.objectContaining({ quantity: sacks(100), price_per_sack: 12_000, value: 1_200_000 }),
    }),
  ]);
  await expect
    .poll(
      async () => (await api<{ amount: number }[]>(world, "get", "/titles?kind=payable")).map((title) => title.amount),
      { timeout: 30_000 },
    )
    .toEqual([4_500_000]);
  await expect(page.getByText(/R\$\s45\.000,00/).first()).toBeVisible();
});

test("refuses a purchase above what the producer has and accepts what he has", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "saldo");
  const soy = await grain(world);
  const producer = await newPartner(world, "Produtor E2E", "producer");
  const reads557And38 = 33_442_500;
  const entry = (harvest_id: string | null, quantity: number) =>
    api(world, "post", "/movements", {
      kind: "entry",
      lines: [{ product_id: soy.productId, harvest_id, owner_id: producer.id, quantity }],
    });
  await entry(soy.harvestId, sacks(100));
  await entry(null, reads557And38);
  const purchases = async () => {
    const saved = await api<{ quantity: number }[]>(world, "get", "/purchases");
    return saved.map((purchase) => purchase.quantity).sort((a, b) => a - b);
  };
  const quantity = page.getByRole("textbox", { name: "Quantidade", exact: true });
  const submit = page.getByRole("button", { name: "Registrar compra", exact: true });
  const start = async (harvest: string) => {
    await open(page, `/comercial/compras/nova?produtor=${producer.id}&produto=${soy.productId}&safra=${harvest}`);
    await page.getByRole("radio", { name: "Definir depois" }).check();
    await page.getByRole("radio", { name: "Sim, a nota já está aqui" }).check();
  };

  await start(soy.harvestId);
  await quantity.fill("150");
  await submit.click();
  await expect(
    page.getByText("O produtor tem 100,00 sc (6.000 kg) nesta safra. A compra não pode passar disso.").first(),
  ).toBeVisible();
  await expect(
    page.getByText(/^Ele também tem 557,38\ssc sem safra\. Faça uma compra para cada saldo\.$/),
  ).toBeVisible();
  expect(await purchases()).toEqual([]);
  await checkAccessible(page);
  await picture(page, "compra-acima-do-saldo");

  await page.getByRole("button", { name: /^Comprar 100,00\ssc$/ }).click();
  await expect(quantity).toHaveValue("100,00");
  await submit.click();
  await expect(page).toHaveURL(/\/comercial\/compras\/[0-9a-f-]{36}$/);
  expect(await purchases()).toEqual([sacks(100)]);

  await start("sem");
  await expect(page.getByText(/^Disponível: 557,38\ssc$/)).toBeVisible();
  await quantity.fill("557,38");
  await submit.click();
  await expect(page).toHaveURL(/\/comercial\/compras\/[0-9a-f-]{36}$/);
  expect(await purchases()).toEqual([sacks(100), reads557And38]);
});

test("reverses an entry and a payment with their reasons: the balance goes back and both stay, marked", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "estorno");
  const today = dayInBrasilia();
  const account = await api<{ id: string }>(world, "post", "/accounts", {
    name: "Caixa E2E",
    kind: "cash",
    opening_balance: 100_000,
    opening_on: dayInBrasilia(-30),
  });
  const categories = await api<{ id: string; name: string }[]>(world, "get", "/categories?per_page=100");
  const category_id = categories.find((category) => category.name === "Energia")?.id;
  await api(world, "post", "/transactions", {
    account_id: account.id,
    direction: "out",
    amount: 3_800,
    occurred_on: today,
    description: "Tarifa bancária",
    category_id,
  });
  const title = await api<{ id: string }>(world, "post", "/titles", {
    kind: "payable",
    description: "Energia da oficina",
    category_id,
    installments: [{ due_on: today, amount: 7_000 }],
  });
  await api(world, "post", "/settlements", {
    title_id: title.id,
    installment_number: 1,
    account_id: account.id,
    amount: 7_000,
    settled_on: today,
  });
  const balance = async () => (await api<{ balance: number }>(world, "get", `/accounts/${account.id}`)).balance;
  expect(await balance()).toBe(89_200);

  const shownDay = today.split("-").reverse().join("/");
  const why = `em ${shownDay}. Motivo: Digitado duas vezes.`;
  const confirmReversal = async (label: string) => {
    const dialog = page.getByRole("alertdialog");
    await dialog.getByRole("textbox", { name: "Motivo do estorno" }).fill("Digitado duas vezes.");
    await checkAccessible(page);
    await dialog.getByRole("button", { name: label }).click();
    await expect(dialog).toHaveCount(0);
  };

  await open(page, `/financeiro/lancamentos?conta=${account.id}`);
  await page.getByRole("button", { name: "Ações do lançamento Tarifa bancária" }).click();
  await page.getByRole("menuitem", { name: "Estornar", exact: true }).click();
  await confirmReversal("Estornar");
  await expect(page.getByText(why)).toBeVisible();
  expect(await balance()).toBe(93_000);
  await checkAccessible(page);
  await picture(page, "lancamento-estornado");

  await open(page, `/financeiro/contas-a-pagar/${title.id}`);
  await page.getByRole("button", { name: `Estornar a baixa de ${shownDay}` }).click();
  await confirmReversal("Estornar baixa");
  await expect(page.getByRole("list", { name: "Baixas estornadas" })).toContainText(why);
  expect(await balance()).toBe(100_000);
  await checkAccessible(page);
  await picture(page, "baixa-estornada");
});

test("calls who chooses the contract of a load until it is split, and not for a customer without one", async ({
  page,
}) => {
  test.setTimeout(180_000);
  const world = await newWorld(page, "escolha");
  const soy = await grain(world);
  const line = { product_id: soy.productId, harvest_id: soy.harvestId };
  const buyer = await newPartner(world, "Compradora E2E", "customer");
  const other = await newPartner(world, "Sem Contrato E2E", "customer");
  for (const [count, price, from] of [
    [60, 13_000, -20],
    [80, 14_000, -10],
  ] as const) {
    await api(world, "post", "/contracts", {
      kind: "sale",
      partner_id: buyer.id,
      product_id: soy.productId,
      harvest_id: soy.harvestId,
      quantity: sacks(count),
      pricing: "fixed",
      price_per_sack: price,
      payment_modality: "on_delivery",
      delivery_from: dayInBrasilia(from),
      delivery_until: dayInBrasilia(60),
    });
  }
  await api(world, "post", "/movements", { kind: "entry", lines: [{ ...line, quantity: sacks(1000) }] });
  for (const customer of [other, buyer]) {
    await api(world, "post", "/movements", {
      kind: "exit",
      counterparty_id: customer.id,
      lines: [{ ...line, quantity: sacks(100) }],
    });
  }
  const all = () => api<{ id: string }[]>(world, "get", "/sales?per_page=100");
  await expect.poll(async () => (await all()).length, { timeout: 30_000 }).toBe(2);
  const waiting = () => api<{ id: string }[]>(world, "get", "/sales?awaiting_contract=true&per_page=100");
  await expect.poll(async () => (await waiting()).length, { timeout: 30_000 }).toBe(1);
  const [{ id: saleId }] = await waiting();

  const bell = page.getByRole("banner").getByRole("button", { name: /^Avisos/ });
  const notices = page.getByRole("dialog", { name: "Avisos" });
  const notice = notices.getByRole("link", { name: /Cargas para escolher o contrato ?, 1\./ });
  for (const [width, height] of [[390, 844], [1280, 720]] as const) {
    await page.setViewportSize({ width, height });
    await open(page, "/");
    await bell.click();
    await expect(notice).toBeVisible({ timeout: 30_000 });
    await checkAccessible(page);
    await picture(page, `escolha-01-sino-${width}`);
    if (width === 390) await page.keyboard.press("Escape");
  }
  await notice.click();
  await expect(page).toHaveURL(/\/comercial\/vendas\?escolher_contrato=1/);

  const choose = page.getByRole("link", { name: /^Escolher o contrato/ }).filter({ visible: true });
  for (const [width, height] of [[390, 844], [1280, 720]] as const) {
    await page.setViewportSize({ width, height });
    await expect(choose).toHaveCount(1);
    await expect(page.getByRole("main").getByText("Compradora E2E").filter({ visible: true }).first()).toBeVisible();
    await expect(page.getByRole("main").getByText("Sem Contrato E2E")).toHaveCount(0);
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth),
    ).toBeLessThanOrEqual(1);
    await checkAccessible(page);
    await picture(page, `escolha-02-vendas-${width}`);
  }

  await page.evaluate(() => Object.assign(window, { notReloaded: true }));
  await choose.click();
  await expect(page.getByText("A divisão entre contratos é feita por você. Confira as quantidades.")).toBeVisible();
  await page.getByRole("button", { name: "Salvar divisão" }).click();
  await expect(page).toHaveURL(new RegExp(`/comercial/vendas/${saleId}$`));
  await bell.click();
  await expect(notices).toBeVisible();
  await expect(notices.getByRole("link", { name: /Cargas para escolher o contrato/ })).toHaveCount(0);
  await picture(page, "escolha-03-sino-sem-o-cartao");
  expect(await page.evaluate(() => "notReloaded" in window)).toBe(true);
});
