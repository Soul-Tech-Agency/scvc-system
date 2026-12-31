import { expect, test, type Page } from "@playwright/test";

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
} from "./support/real-backend";
import {
  api,
  checkAccessible,
  dayInBrasilia,
  grain,
  monthsAgo,
  newMember,
  newPartner,
  newWorld,
  picture,
  sacks,
  type World,
} from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3100";

type PurchaseRequest = { id: string; version: number; pending_expense: boolean; bought: unknown };
type Title = { id: string; amount: number; open_amount: number };
type Withdrawal = { movement_id: string; quantity: number; status: string };

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

const br = (day: string) => day.split("-").reverse().join("/");

const payables = (world: World, partnerId: string) =>
  api<Title[]>(world, "get", `/titles?kind=payable&partner_id=${partnerId}&per_page=100`);

async function quotedRequest(world: World, item: string): Promise<PurchaseRequest> {
  const { id, version } = await api<PurchaseRequest>(world, "post", "/purchase-requests", {
    item,
    quantity: "2",
    unit: "unit",
    requested_by: "Ana",
  });
  await api(world, "post", `/purchase-requests/${id}/quotes`, {
    store_name: "Loja E2E",
    product_unit_price: 20_500,
    service_unit_price: 0,
    version,
  });
  return api<PurchaseRequest>(world, "get", `/purchase-requests/${id}`);
}

async function buyDialog(page: Page, id: string) {
  await open(page, `/comercial/compras/pedidos/${id}`);
  await page.getByRole("button", { name: "Marcar compra (Loja E2E)" }).click();
  const dialog = page.getByRole("dialog", { name: "Marcar compra (Loja E2E)?" });
  await dialog.getByRole("combobox", { name: "Quem comprou" }).fill("Ana");
  await page.keyboard.press("Tab");
  return dialog;
}

test("creates one bill together with the purchase, and none when the three fields stay empty", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "pedidoconta");
  const supplier = await newPartner(world, "Loja Fornecedora E2E", "supplier");
  const billed = await quotedRequest(world, "Luva E2E");
  const plain = await quotedRequest(world, "Bota E2E");
  const due = dayInBrasilia(15);
  const read = (id: string) => api<PurchaseRequest>(world, "get", `/purchase-requests/${id}`);

  const dialog = await buyDialog(page, billed.id);
  await dialog.getByRole("combobox", { name: "Fornecedor" }).click();
  await page.getByRole("combobox", { name: "Buscar parceiro" }).fill("Loja Fornecedora E2E");
  await page.getByRole("option", { name: /^Loja Fornecedora E2E/ }).click();
  await dialog.getByRole("combobox", { name: "Categoria" }).click();
  await page.getByRole("option", { name: /^Energia/ }).click();
  await dialog.getByRole("textbox", { name: "Vencimento" }).fill(br(due));
  await expect(dialog).toContainText(/a conta a pagar de R\$\s410,00 é criada junto/);
  await checkAccessible(page);
  await dialog.getByRole("button", { name: "Marcar compra", exact: true }).click();
  await expect(dialog).toHaveCount(0);

  await expect.poll(async () => (await read(billed.id)).pending_expense, { timeout: 30_000 }).toBe(false);
  const bills = await payables(world, supplier.id);
  expect(bills.map((bill) => bill.amount)).toEqual([41_000]);
  const { installments } = await api<{ installments: { due_on: string }[] }>(world, "get", `/titles/${bills[0].id}`);
  expect(installments.map((installment) => installment.due_on)).toEqual([due]);
  await open(page, `/comercial/compras/pedidos/${billed.id}`);
  await expect(page.getByRole("link", { name: "Ver a conta a pagar" })).toBeVisible();
  await expect(page.getByRole("heading", { name: "Falta lançar" })).toHaveCount(0);
  await picture(page, "g10-01-compra-com-conta");

  const empty = await buyDialog(page, plain.id);
  await empty.getByRole("button", { name: "Marcar compra", exact: true }).click();
  await expect(empty).toHaveCount(0);
  await expect(page.getByRole("heading", { name: "Falta lançar" })).toBeVisible();
  expect((await read(plain.id)).pending_expense).toBe(true);
  expect(await api<Title[]>(world, "get", "/titles?kind=payable&per_page=100")).toHaveLength(1);

  await open(page, `/financeiro/contas-a-pagar/${bills[0].id}`);
  await expect(page.getByRole("link", { name: /^Pedido \d+\/\d{4}$/ })).toBeVisible();
  await page.getByRole("button", { name: "Mais ações" }).click();
  await page.getByRole("menuitem", { name: "Remover" }).click();
  const removal = page.getByRole("alertdialog");
  await expect(removal).toContainText(/O pedido \d+\/\d{4} volta para “Falta lançar”\./);
  await removal.getByRole("button", { name: "Remover" }).click();
  await expect(removal).toHaveCount(0);
  await expect.poll(async () => (await read(billed.id)).pending_expense, { timeout: 30_000 }).toBe(true);
});

async function salaryWorld(page: Page, label: string) {
  const world = await newWorld(page, label);
  const month = monthsAgo(1);
  const written = `${month.slice(5)}/${month.slice(0, 4)}`;
  await api(world, "post", "/accounts", {
    name: "Caixa E2E",
    kind: "cash",
    opening_balance: 1_000_000,
    opening_on: `${monthsAgo(2)}-01`,
  });
  const employee = await newPartner(world, "Ajudante Inventado", "employee");
  const categories = await api<{ id: string; name: string }[]>(world, "get", "/categories?per_page=100");
  await api(world, "post", "/employees", {
    partner_id: employee.id,
    kind: "registered",
    job_title: "Operador",
    admitted_on: `${monthsAgo(2)}-01`,
    salary: 300_000,
    salary_category_id: categories.find((each) => each.name === "Salários")?.id,
    previous_month_paid: false,
  });
  const salaries = () =>
    api<{ title_id: string; amount: number; open_amount: number }[]>(
      world,
      "get",
      `/employee-payments?employee_id=${employee.id}&kind=salary&from_month=${month}&to_month=${month}&per_page=100`,
    );
  await expect.poll(async () => (await salaries()).map((row) => row.open_amount), { timeout: 30_000 }).toEqual([
    300_000,
  ]);
  const [{ title_id }] = await salaries();

  const pay = async (amount: string) => {
    await open(page, "/financeiro/pagamentos-a-funcionarios/novo");
    await page.getByRole("combobox", { name: "Funcionário" }).click();
    await page.getByRole("option", { name: /Ajudante Inventado/ }).click();
    await expect(page.getByRole("combobox", { name: "Tipo" })).toContainText("Salário");
    await expect(page.getByRole("textbox", { name: /^Mês de referência/ })).toHaveValue(written);
    await page.getByRole("textbox", { name: "Valor" }).fill(amount);
    await page.getByRole("button", { name: "Continuar", exact: true }).click();
    await page.getByRole("radio", { name: "Já foi pago" }).check();
    await expect(page.getByRole("combobox", { name: "Pago com a conta" })).toContainText("Caixa E2E");
    await page.getByRole("button", { name: "Registrar pagamento", exact: true }).click();
  };
  return { world, written, title_id, salaries, pay };
}

test("pays a part of the automatic salary as a settlement of its bill, then the rest", async ({ page }) => {
  test.setTimeout(180_000);
  const { world, written, title_id, salaries, pay } = await salaryWorld(page, "parte");
  const question = page.getByRole("alertdialog", { name: new RegExp(`O salário de ${written} tem R\\$`) });
  const openBill = async () => (await api<Title>(world, "get", `/titles/${title_id}`)).open_amount;

  await pay("1000,00");
  await expect(question).toContainText(/3\.000,00 em aberto/);
  await checkAccessible(page);
  await picture(page, "g10-02-pergunta-da-parte");
  await question.getByRole("button", { name: "É uma parte", exact: true }).click();
  await expect(page.getByText(new RegExp(`Faltam R\\$\\s2\\.000,00 do salário de ${written}`)).first()).toBeVisible();
  await expect.poll(openBill).toBe(200_000);
  expect(await salaries()).toHaveLength(1);

  await pay("2000,00");
  await question.getByRole("button", { name: "É uma parte", exact: true }).click();
  await expect.poll(openBill).toBe(0);
  expect(await salaries()).toHaveLength(1);
});

test("saves one more salary of a month already paid in part only after the second answer", async ({ page }) => {
  test.setTimeout(180_000);
  const { written, salaries, pay } = await salaryWorld(page, "japago");
  await pay("1000,00");
  await page
    .getByRole("alertdialog", { name: new RegExp(`O salário de ${written} tem R\\$`) })
    .getByRole("button", { name: "É uma parte", exact: true })
    .click();
  await expect(page.getByText(new RegExp(`Faltam R\\$\\s2\\.000,00 do salário de ${written}`)).first()).toBeVisible();

  await pay("2500,00");
  const again = page.getByRole("alertdialog", { name: `Registrar outro salário de ${written}?` });
  await expect(again).toContainText(/1\.000,00 pagos e R\$\s2\.000,00 em aberto/);
  const back = again.getByRole("button", { name: "Voltar", exact: true });
  await expect(back).toBeFocused();
  await checkAccessible(page);
  await picture(page, "g11-01-mes-ja-pago");
  await back.click();
  await expect(again).toHaveCount(0);
  await expect(page.getByRole("main").getByText(/seria mais um salário do mesmo mês/)).toBeVisible();
  await expect(page.getByRole("radio", { name: "Já foi pago" })).toBeChecked();
  expect(await salaries()).toHaveLength(1);

  await page.getByRole("button", { name: "Registrar pagamento", exact: true }).click();
  await again.getByRole("button", { name: "Registrar assim mesmo", exact: true }).click();
  await expect.poll(async () => (await salaries()).map((row) => row.amount).sort()).toEqual([250_000, 300_000]);
});

test("cancels a sale that waits for its price and keeps the company's withdrawal", async ({ page, browser }) => {
  test.setTimeout(120_000);
  const world = await newWorld(page, "retirada");
  const soy = await grain(world);
  const buyer = await newPartner(world, "Compradora E2E", "customer");
  await api(world, "post", "/movements", {
    kind: "entry",
    lines: [{ product_id: soy.productId, harvest_id: soy.harvestId, quantity: sacks(1000) }],
  });
  const { id: ticketId } = await api<{ id: string }>(world, "post", "/manual-tickets", {
    direction: "outbound",
    product_id: soy.productId,
    own_stock: true,
    partners: { customer: buyer.id },
    gross_weight_kg: 30_000,
    tare_weight_kg: 10_000,
    second_weighing_at: new Date(Date.now() - 60_000).toISOString(),
    tractor_plate: "ABC1D23",
  });
  const { manual } = await api<{ manual?: { approval?: { status: string; version: number } | null } | null }>(
    world,
    "get",
    `/tickets/${ticketId}`,
  );
  if (manual?.approval?.status === "waiting") {
    await api(world, "post", `/manual-tickets/${ticketId}/approve`, { version: manual.approval.version }, 200);
  }
  const sales = () => api<{ id: string; status: string }[]>(world, "get", `/sales?buyer_id=${buyer.id}`);
  await expect.poll(async () => (await sales()).length, { timeout: 30_000 }).toBe(1);
  const [{ id: saleId }] = await sales();

  await open(page, `/comercial/vendas/${saleId}`);
  await page.getByRole("button", { name: "Mais ações" }).click();
  await page.getByRole("menuitem", { name: "Cancelar venda" }).click();
  const dialog = page.getByRole("dialog", { name: "Cancelar esta venda?" });
  await dialog.getByRole("radio", { name: "Doação" }).check();
  await dialog.getByRole("textbox", { name: "Motivo" }).fill("Festa da comunidade");
  await checkAccessible(page);
  await dialog.getByRole("button", { name: "Cancelar venda", exact: true }).click();
  await expect(page.getByText("Venda cancelada.").first()).toBeVisible();

  const withdrawals = () => api<Withdrawal[]>(world, "get", "/company-withdrawals?per_page=100");
  await expect.poll(async () => (await withdrawals()).map((row) => row.status), { timeout: 30_000 }).toEqual([
    "answered",
  ]);
  const [withdrawal] = await withdrawals();
  const movement = await api<{ lines: { quantity: number }[] }>(world, "get", `/movements/${withdrawal.movement_id}`);
  expect(movement.lines.map((line) => Math.abs(line.quantity))).toEqual([withdrawal.quantity]);
  expect(withdrawal.quantity).toBe(20_000_000);

  await open(page, `/comercial/vendas/${saleId}`);
  await page.getByRole("link", { name: "Ver retirada da companhia" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Retiradas da companhia" })).toBeVisible();
  await expect(page.getByRole("main").getByText("Festa da comunidade").first()).toBeVisible();
  await checkAccessible(page);

  await open(page, "/comercial/vendas");
  await page.getByRole("link", { name: "Retiradas da companhia", exact: true }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Retiradas da companhia" })).toBeVisible();
  await expect(page.getByRole("main").getByText("Festa da comunidade").first()).toBeVisible();

  const member = await newMember(browser, world, ["movement:read"]);
  await open(member.page, "/comercial/vendas/retiradas");
  await expect(member.page.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeVisible();
  await expect(member.page.getByText("Festa da comunidade")).toHaveCount(0);
  const refused = await member.page.context().request.get(`${API_URL}/company-withdrawals`, {
    headers: { Origin: ORIGIN, "X-Company-Id": world.companyId },
  });
  expect(refused.status()).toBe(403);
  await member.page.context().close();

  await api(world, "post", `/tickets/${ticketId}/revert`, { reason: "Teste de navegador" }, 200);
  // The revert reaches finance through the stock event.
  await expect
    .poll(
      async () =>
        (await api<Withdrawal[]>(world, "get", "/company-withdrawals?status=undone&per_page=100")).map(
          (row) => row.movement_id,
        ),
      { timeout: 30_000 },
    )
    .toEqual([withdrawal.movement_id]);
});

test("logs in with both cookies, logs out, and keeps the same device cookie on the next login", async ({
  page,
  browser,
}) => {
  test.setTimeout(400_000);
  const signUp = await browser.newContext();
  const person = await registerViaApi(signUp.request, newPerson("aparelho"));
  await logInViaApi(signUp.request, person, person.email, "sign_up");
  await signUp.close();

  const cookie = async (name: string) => (await page.context().cookies()).find((each) => each.name === name);
  const signedIn = async () => (await page.context().request.get(`${API_URL}/companies`)).status();
  const logIn = async () => {
    const seen = codesSent(person.id, "login");
    for (let attempt = 0; ; attempt += 1) {
      await open(page, "/entrar");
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
      // The API sends one code a minute to a contact.
      await page.waitForTimeout(65_000);
    }
    await typeCode(page, await codeFor(person.id, "login", seen));
    await expect(page.getByRole("heading", { level: 1, name: "Escolha a companhia" })).toBeVisible({ timeout: 15_000 });
  };

  await logIn();
  expect(await cookie("session")).toBeTruthy();
  const device = (await cookie("device"))?.value;
  expect(device).toBeTruthy();
  expect(await signedIn()).toBe(200);

  await open(page, "/perfil/sessoes");
  await page.locator("header").getByRole("button", { name: "Pessoa" }).click();
  await page.getByRole("menuitem", { name: "Sair" }).click();
  await expect(page).toHaveURL(/\/entrar$/);
  expect(await signedIn()).toBe(401);
  expect((await cookie("device"))?.value).toBe(device);

  await logIn();
  expect(await signedIn()).toBe(200);
  expect((await cookie("device"))?.value).toBe(device);
});
