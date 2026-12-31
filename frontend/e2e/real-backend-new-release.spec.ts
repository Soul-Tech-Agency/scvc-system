import { expect, test, type Page } from "@playwright/test";

import { waitForHydration } from "./support/hydration";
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

type Category = { id: string; name: string; kind: string };
type Title = { id: string; status: string; open_amount: number; amount: number };
type Payment = { id: string; kind: string; amount: number; reference_month: string; deducted_amount: number | null };
type Launch = { reference_month: string; status: string; employee_payment_id: string | null };
type Balance = {
  product_id: string;
  owner_id: string | null;
  harvest_id: string | null;
  quantity: number;
  value: number;
};

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

async function choose(page: Page, field: string, option: string | RegExp): Promise<void> {
  await page.getByRole("combobox", { name: field }).click();
  await page.getByRole("option", { name: option }).click();
}

async function categoryId(world: World, name: string): Promise<string> {
  const all = await api<Category[]>(world, "get", "/categories?per_page=100");
  const found = all.find((category) => category.name === name);
  expect(found, `category ${name}`).toBeDefined();
  return found?.id ?? "";
}

const title = (world: World, id: string) => api<Title>(world, "get", `/titles/${id}`);

const balances = (world: World) => api<Balance[]>(world, "get", "/stock-balances?per_page=100");

async function salariedEmployee(world: World): Promise<string> {
  const partner = await newPartner(world, "Ajudante Inventado", "employee");
  const employee = await api<{ id: string }>(world, "post", "/employees", {
    partner_id: partner.id,
    kind: "registered",
    job_title: "Operador",
    admitted_on: `${monthsAgo(3)}-01`,
    salary: 250_000,
    salary_category_id: await categoryId(world, "Salários"),
    previous_month_paid: false,
  });
  return employee.id;
}

const launches = (world: World, employeeId: string) =>
  api<Launch[]>(world, "get", `/employees/${employeeId}/salary-launches?per_page=100`);

async function launchedThisMonth(world: World, employeeId: string): Promise<void> {
  await expect
    .poll(
      async () =>
        (await launches(world, employeeId)).find((launch) => launch.reference_month === monthsAgo(0))
          ?.employee_payment_id ?? null,
      { timeout: 60_000 },
    )
    .not.toBeNull();
}

test("offsets a payable against a receivable and reverses it with a reason", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "encontro");
  const partner = await newPartner(world, "Produtor E2E", "producer");
  const categories = await api<Category[]>(world, "get", "/categories?per_page=100");
  const bill = async (kind: "payable" | "receivable", description: string, amount: number) =>
    (
      await api<Title>(world, "post", "/titles", {
        kind,
        description,
        partner_id: partner.id,
        category_id: categories.find((category) => category.kind === (kind === "payable" ? "expense" : "income"))?.id,
        installments: [{ due_on: dayInBrasilia(), amount }],
      })
    ).id;
  const payable = await bill("payable", "Frete devido ao produtor", 40_000);
  const receivable = await bill("receivable", "Insumos vendidos ao produtor", 100_000);

  await open(page, `/financeiro/contas-a-receber/${receivable}`);
  await page.getByRole("button", { name: "Encontro de contas", exact: true }).click();
  const dialog = page.getByRole("dialog", { name: "Encontro de contas com Produtor E2E" });
  await dialog.getByRole("radio", { name: /Frete devido ao produtor/ }).check();
  await expect(dialog.getByRole("textbox", { name: "Valor" })).toHaveValue(/400,00/);
  await dialog
    .getByRole("textbox", { name: "Data do acordo" })
    .fill(dayInBrasilia().split("-").reverse().join("/"));
  await dialog.getByRole("textbox", { name: /^Motivo/ }).fill("Acerto combinado com o produtor");
  await dialog.getByRole("button", { name: "Conferir", exact: true }).click();
  await checkAccessible(page);
  await picture(page, "ge1-01-encontro-conferir");
  await dialog.getByRole("button", { name: "Registrar encontro", exact: true }).click();
  await expect(page.getByText("Encontro de contas registrado.").first()).toBeVisible();

  expect(await title(world, payable)).toMatchObject({ status: "settled", open_amount: 0 });
  expect((await title(world, receivable)).open_amount).toBe(60_000);
  await open(page, `/financeiro/contas-a-pagar/${payable}`);
  await expect(page.getByText("Pago por encontro de contas").filter({ visible: true }).first()).toBeVisible();

  await page.getByRole("button", { name: /^Estornar o encontro de contas de / }).filter({ visible: true }).click();
  const reverse = page.getByRole("dialog", { name: "Estornar o encontro de contas?" });
  await reverse.getByRole("textbox", { name: /^Motivo do estorno/ }).fill("Acordo desfeito pelas partes");
  await reverse.getByRole("button", { name: "Estornar", exact: true }).click();
  await expect(page.getByText(/^Encontro de contas estornado\./).first()).toBeVisible();
  expect((await title(world, payable)).open_amount).toBe(40_000);
  expect((await title(world, receivable)).open_amount).toBe(100_000);
});

test("takes an advance off the salary already launched, once", async ({ page }) => {
  test.setTimeout(180_000);
  const world = await newWorld(page, "vale");
  const account = await api<{ id: string }>(world, "post", "/accounts", {
    name: "Caixa E2E",
    kind: "cash",
    opening_balance: 500_000,
    opening_on: `${monthsAgo(3)}-01`,
  });
  const employeeId = await salariedEmployee(world);
  await launchedThisMonth(world, employeeId);

  await open(page, "/financeiro/pagamentos-a-funcionarios/novo");
  await choose(page, "Funcionário", /^Ajudante Inventado/);
  await expect(page.getByRole("combobox", { name: "Tipo" })).toContainText("Salário");
  await choose(page, "Tipo", "Adiantamento (vale)");
  await page.getByRole("textbox", { name: "Valor" }).fill("300,00");
  await page.getByRole("button", { name: "Continuar", exact: true }).click();
  await page.getByRole("radio", { name: "Já foi pago" }).check();
  await choose(page, "Pago com a conta", /^Caixa E2E/);
  await checkAccessible(page);
  await picture(page, "ge1-02-vale");
  await page.getByRole("button", { name: "Registrar pagamento", exact: true }).click();

  const payments = () => api<Payment[]>(world, "get", "/employee-payments?per_page=100");
  await expect.poll(async () => (await payments()).filter((each) => each.kind === "advance").length).toBe(1);
  const advance = (await payments()).find((each) => each.kind === "advance");
  const launch = (await launches(world, employeeId)).find((each) => each.reference_month === advance?.reference_month);
  const salaryId = launch?.employee_payment_id ?? "";
  expect(salaryId, `salary launched for ${advance?.reference_month}`).not.toBe("");
  expect((await payments()).find((each) => each.id === salaryId)?.amount).toBe(220_000);
  expect((await api<{ balance: number }>(world, "get", `/accounts/${account.id}`)).balance).toBe(470_000);

  await open(page, `/financeiro/pagamentos-a-funcionarios/${salaryId}`);
  await expect(page.getByText(/2\.200,00/).filter({ visible: true }).first()).toBeVisible();
  await expect(page.getByText(/R\$\s300,00/).filter({ visible: true }).first()).toBeVisible();
  await picture(page, "ge1-03-salario-com-vale");
});

test("puts the freight of the same note into the cost of each input", async ({ page }) => {
  test.setTimeout(180_000);
  const world = await newWorld(page, "insumo");
  await newPartner(world, "Fornecedor E2E", "supplier");
  const product = async (name: string) =>
    (await api<{ id: string }>(world, "post", "/products", { name, category: "fuel", subcategory: "diesel_s10", unit: "liter" })).id;
  const first = await product("Diesel da lavoura");
  const second = await product("Diesel do secador");

  await open(page, "/financeiro/compras-de-insumos/nova");
  await choose(page, "Fornecedor", /^Fornecedor E2E/);
  await choose(page, "Categoria", "Energia");
  const item = async (index: number, name: RegExp, cost: string) => {
    await choose(page, `Produto do item ${index}`, name);
    await page.getByRole("textbox", { name: `Quantidade do item ${index}` }).fill("1000");
    await page.getByRole("textbox", { name: `Custo total do item ${index}` }).fill(cost);
  };
  await item(1, /^Diesel da lavoura/, "6.000,00");
  await page.getByRole("button", { name: "Adicionar item", exact: true }).click();
  await item(2, /^Diesel do secador/, "4.000,00");
  await page.getByRole("radio", { name: "Na mesma nota" }).check();
  await page.getByRole("textbox", { name: "Valor do frete" }).fill("500,00");
  await checkAccessible(page);
  await picture(page, "ge1-04-frete-na-nota");
  await page.getByRole("button", { name: "Registrar compra de insumos", exact: true }).click();
  await expect(page.getByText("Compra de insumos registrada.").first()).toBeVisible();

  const valueOf = async (productId: string) =>
    (await balances(world)).find((row) => row.product_id === productId)?.value ?? 0;
  await expect.poll(() => valueOf(first), { timeout: 30_000 }).toBe(630_000);
  await expect.poll(() => valueOf(second), { timeout: 30_000 }).toBe(420_000);
  const payables = await api<Title[]>(world, "get", "/titles?kind=payable&per_page=100");
  expect(payables.map((each) => each.amount)).toEqual([1_050_000]);
  await open(page, "/estoque/saldos?safra=todas");
  await expect(page.getByText(/6\.300,00/).filter({ visible: true }).first()).toBeVisible();
  await expect(page.getByText(/4\.200,00/).filter({ visible: true }).first()).toBeVisible();
});

test("buys a seed by the package and by the kilo", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await newWorld(page, "semente");
  await newPartner(world, "Fornecedor E2E", "supplier");
  const seed = await api<{ id: string }>(world, "post", "/products", {
    name: "Semente Exemplo",
    category: "seed",
    subcategory: "soybean",
    unit: "kilogram",
    package_grams: 20_000,
  });
  const kilos = page.getByRole("textbox", { name: "Quantidade do item 1" });
  const packages = page.getByRole("textbox", { name: "Embalagens de 20 kg do item 1 (opcional)" });
  const start = async () => {
    await open(page, "/financeiro/compras-de-insumos/nova");
    await choose(page, "Fornecedor", /^Fornecedor E2E/);
    await choose(page, "Categoria", "Energia");
    await choose(page, "Produto do item 1", /^Semente Exemplo/);
  };
  const register = async (shown: RegExp, cost: RegExp) => {
    await page.getByRole("button", { name: "Registrar compra de insumos", exact: true }).click();
    await expect(page).toHaveURL(/\/financeiro\/compras-de-insumos\/[0-9a-f-]{36}$/);
    const row = page.getByRole("row").filter({ hasText: "Semente Exemplo" });
    await expect(row).toContainText(shown);
    await expect(row).toContainText(cost);
    await expect(row).toContainText(/5,50\s\/\skg/);
    const id = page.url().split("/").pop();
    return (await api<{ items: unknown[] }>(world, "get", `/input-purchases/${id}`)).items;
  };

  await start();
  await packages.fill("40");
  await expect(kilos).toHaveValue("800");
  await page.getByRole("textbox", { name: "Custo total do item 1" }).fill("4.400,00");
  await expect(page.getByText(/R\$\s110,00 por embalagem/)).toBeVisible();
  await checkAccessible(page);
  await picture(page, "ge1-semente-por-embalagem");
  expect(await register(/800\skg\s\(40 embalagens de 20\skg\)/, /4\.400,00/)).toMatchObject([
    { product_id: seed.id, package_grams: 20_000, quantity: 800_000, cost: 440_000, stock_cost: 440_000 },
  ]);

  await start();
  await kilos.fill("310");
  await expect(packages).toHaveValue("");
  await page.getByRole("textbox", { name: "Custo total do item 1" }).fill("1.705,00");
  await expect(page.getByText(/por embalagem/)).toHaveCount(0);
  expect(await register(/310\skg/, /1\.705,00/)).toMatchObject([
    { product_id: seed.id, package_grams: 20_000, quantity: 310_000, cost: 170_500, stock_cost: 170_500 },
  ]);
  await expect(page.getByRole("row").filter({ hasText: "Semente Exemplo" })).not.toContainText("embalage");
  await expect
    .poll(async () => (await balances(world)).filter((row) => row.product_id === seed.id), { timeout: 30_000 })
    .toMatchObject([{ quantity: 1_110_000, value: 610_500 }]);
});

test("pays a grain debt with the producer's balance of another harvest", async ({ page }) => {
  test.setTimeout(180_000);
  const world = await newWorld(page, "abate");
  const soy = await grain(world);
  const producer = await newPartner(world, "Produtor E2E", "producer");
  const older = await api<{ id: string }>(world, "post", "/harvests", {
    name: "Safra Anterior",
    crop: "soybean",
    season: "second",
    starts_on: dayInBrasilia(-400),
    ends_on: dayInBrasilia(-101),
  });
  const move = (kind: "entry" | "exit", harvest: string, count: number, owner?: string) =>
    api(world, "post", "/movements", {
      kind,
      reason: "Teste de navegador",
      confirm_negative_balance: kind === "exit" ? true : undefined,
      lines: [{ product_id: soy.productId, harvest_id: harvest, owner_id: owner, quantity: sacks(count) }],
    });
  await move("entry", soy.harvestId, 500);
  await move("entry", older.id, 80, producer.id);
  await move("exit", soy.harvestId, 50, producer.id);

  const held = async (harvest: string) =>
    (await balances(world))
      .filter((row) => row.owner_id === producer.id && row.harvest_id === harvest)
      .reduce((sum, row) => sum + row.quantity, 0);

  await open(page, "/estoque/dividas-de-grao");
  await page.getByRole("button", { name: /^Abater com o saldo: Produtor E2E/ }).filter({ visible: true }).first().click();
  const dialog = page.getByRole("alertdialog", { name: "Abater com o saldo" });
  await checkAccessible(page);
  await picture(page, "ge1-05-abater");
  await dialog.getByRole("button", { name: "Abater", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Nenhuma dívida de grão em aberto" })).toBeVisible();

  await expect.poll(() => held(soy.harvestId)).toBe(0);
  expect(await held(older.id)).toBe(sacks(30));
  expect(await api<unknown[]>(world, "get", "/titles?kind=receivable&per_page=100")).toEqual([]);
});

test("stops launching a salary from this month on and keeps the earlier months", async ({ page }) => {
  test.setTimeout(180_000);
  const world = await newWorld(page, "parar");
  const employeeId = await salariedEmployee(world);
  await launchedThisMonth(world, employeeId);
  const current = monthsAgo(0);
  const earlier = async () =>
    (await launches(world, employeeId))
      .filter((each) => each.reference_month < current)
      .map((each) => `${each.reference_month} ${each.status}`)
      .sort();
  const before = await earlier();

  await open(page, `/funcionarios/${employeeId}`);
  await page.getByRole("button", { name: "Parar de lançar", exact: true }).click();
  const dialog = page.getByRole("dialog", { name: "Parar de lançar o salário" });
  await expect(dialog.getByRole("radio", { name: /^Deste mês em diante/ })).toBeChecked();
  await dialog.getByRole("textbox", { name: /^Motivo/ }).fill("Afastado sem salário");
  await expect(dialog.getByText("Saem de Contas a pagar:")).toBeVisible();
  await checkAccessible(page);
  await picture(page, "ge1-06-parar-salario");
  await dialog.getByRole("button", { name: "Parar de lançar", exact: true }).click();

  await expect
    .poll(
      async () =>
        (await launches(world, employeeId))
          .filter((each) => each.reference_month >= current && each.status !== "canceled")
          .map((each) => `${each.reference_month} ${each.status}`),
      { timeout: 60_000 },
    )
    .toEqual([]);
  expect(await earlier()).toEqual(before);
  await expect(page.getByRole("button", { name: "Voltar a lançar", exact: true })).toBeVisible();
});
