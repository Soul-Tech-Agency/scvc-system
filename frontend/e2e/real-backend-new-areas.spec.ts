import {
  expect,
  test,
  type APIRequestContext,
  type Page,
  type PlaywrightWorkerArgs,
} from "@playwright/test";

import { randomCpf, randomMobile } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import {
  BACKEND_LOG,
  logInViaApi,
  newPerson,
  registerViaApi,
  type Person,
} from "./support/real-backend";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3000";

type Workspace = { owner: Person; companyId: string; request: APIRequestContext };

function headers(companyId?: string): Record<string, string> {
  return companyId ? { Origin: ORIGIN, "X-Company-Id": companyId } : { Origin: ORIGIN };
}

async function workspace(page: Page): Promise<Workspace> {
  const request = page.context().request;
  const owner = await registerViaApi(request, newPerson("areas"));
  await logInViaApi(request, owner, owner.email, "sign_up");
  const document = randomCpf();
  let companyId = "";
  await expect
    .poll(
      async () => {
        const created = await request.post(`${API_URL}/companies`, {
          headers: headers(),
          data: { name: "Cerealista E2E Novas Telas", document, kind: "grain_merchant" },
        });
        if (created.status() === 201) {
          companyId = ((await created.json()) as { data: { id: string } }).data.id;
        }
        return created.status();
      },
      { timeout: 20_000, intervals: [500, 1_000, 2_000] },
    )
    .toBe(201);
  await page.addInitScript((id) => {
    window.localStorage.setItem("active_company_id", id);
    window.sessionStorage.setItem("active_company_id", id);
  }, companyId);
  return { owner, companyId, request };
}

async function post<T>(
  { request, companyId }: Workspace,
  path: string,
  data: unknown,
  expected = 201,
): Promise<T> {
  const response = await request.post(`${API_URL}${path}`, { headers: headers(companyId), data });
  expect(response.status(), await response.text()).toBe(expected);
  return ((await response.json()) as { data: T }).data;
}

function maskCpf(digits: string): string {
  return `${digits.slice(0, 3)}.${digits.slice(3, 6)}.${digits.slice(6, 9)}-${digits.slice(9)}`;
}

async function registerSecondUser(
  playwright: PlaywrightWorkerArgs["playwright"],
  name: string,
): Promise<Person> {
  const context = await playwright.request.newContext();
  try {
    const person = await registerViaApi(context, { ...newPerson("member"), name });
    await logInViaApi(context, person, person.email, "sign_up");
    return person;
  } finally {
    await context.dispose();
  }
}

test.describe("The new areas against the real API", () => {
  test("adds a member by e-mail and shows the member in the list", async ({ page, playwright }) => {
    test.setTimeout(120_000);
    await workspace(page);
    const member = await registerSecondUser(playwright, "Maria Membro E2E");

    await page.goto("/membros/novo");
    await waitForHydration(page);
    await expect(page.getByRole("heading", { level: 1, name: "Adicionar membro" })).toBeVisible();
    await page.getByRole("textbox", { name: "E-mail ou celular da pessoa" }).fill(member.email);
    await page.getByRole("checkbox", { name: "Ver Parceiros", exact: true }).click();
    await page.getByRole("button", { name: "Adicionar membro" }).click();

    await expect(page).toHaveURL(/\/membros$/);
    await expect(page.getByText("Membro adicionado.")).toBeVisible();
    await expect(page.getByText("Maria Membro E2E").first()).toBeVisible();
    await expect(page.getByText("Você").first()).toBeVisible();

    await page.getByText("Maria Membro E2E").first().click();
    await expect(page.getByRole("heading", { level: 1, name: "Maria Membro E2E" })).toBeVisible();
    await expect(page.getByRole("checkbox", { name: "Ver Parceiros", exact: true })).toBeChecked();
  });

  test("tells that a contact with no confirmed account is not a member candidate", async ({ page }) => {
    test.setTimeout(90_000);
    await workspace(page);

    await page.goto("/membros/novo");
    await waitForHydration(page);
    await page
      .getByRole("textbox", { name: "E-mail ou celular da pessoa" })
      .fill(`ninguem-${Date.now().toString(36)}@example.com`);
    await page.getByRole("button", { name: "Adicionar membro" }).click();

    await expect(
      page.getByText("Nenhuma conta confirmada com este e-mail ou telefone.", { exact: false }).first(),
    ).toBeVisible();
    await expect(page).toHaveURL(/\/membros\/novo$/);
  });

  test("registers a partner and finds it in the list, with the document and the phone masked", async ({
    page,
  }) => {
    test.setTimeout(90_000);
    await workspace(page);
    const document = randomCpf();
    const mobile = randomMobile();

    await page.goto("/parceiros/novo");
    await waitForHydration(page);
    await page.getByRole("textbox", { name: "Nome" }).fill("Parceiro E2E Real");
    await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill(document);
    await page.getByRole("button", { name: "Adicionar telefone" }).click();
    await page.getByRole("textbox", { name: "Telefone" }).fill(mobile);
    await page.getByRole("checkbox", { name: "Cliente" }).click();
    await page.getByRole("button", { name: "Cadastrar parceiro" }).click();

    await expect(page).toHaveURL(/\/parceiros$/);
    await expect(page.getByText("Parceiro cadastrado.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Parceiro E2E Real" })).toBeVisible();
    await expect(page.getByText(maskCpf(document)).first()).toBeVisible();
    await expect(
      page.getByText(`(${mobile.slice(0, 2)}) ${mobile.slice(2, 7)}-${mobile.slice(7)}`).first(),
    ).toBeVisible();

    await page.getByRole("textbox", { name: "Buscar parceiros" }).fill("real");
    await expect(page).toHaveURL(/busca=real/);
    await expect(page.getByRole("link", { name: "Parceiro E2E Real" })).toBeVisible();
  });

  test("refuses a second partner with the same document under the field", async ({ page }) => {
    test.setTimeout(90_000);
    const space = await workspace(page);
    const document = randomCpf();
    await post(space, "/partners", {
      name: "Primeiro Parceiro",
      phone: `+55${randomMobile()}`,
      document,
      types: ["customer"],
    });

    await page.goto("/parceiros/novo");
    await waitForHydration(page);
    await page.getByRole("textbox", { name: "Nome" }).fill("Segundo Parceiro");
    await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill(document);
    await page.getByRole("button", { name: "Adicionar telefone" }).click();
    await page.getByRole("textbox", { name: "Telefone" }).fill(randomMobile());
    await page.getByRole("checkbox", { name: "Cliente" }).click();
    await page.getByRole("button", { name: "Cadastrar parceiro" }).click();

    await expect(page.getByRole("textbox", { name: "CPF ou CNPJ" })).toHaveAccessibleDescription(
      /já está cadastrado|já existe/i,
    );
    await expect(page).toHaveURL(/\/parceiros\/novo$/);
  });

  test("registers a stock entry and shows the quantity, the value, and the average cost in the balances", async ({
    page,
  }) => {
    test.setTimeout(120_000);
    const space = await workspace(page);
    await post(space, "/products", {
      name: "Diesel S10 E2E",
      category: "fuel",
      subcategory: "diesel_s10",
      unit: "liter",
    });

    await page.goto("/estoque/movimentos/novo?tipo=entry");
    await waitForHydration(page);
    await page.getByRole("combobox", { name: "Produto", exact: true }).click();
    await page.getByRole("option", { name: /^Diesel S10 E2E/ }).click();
    await page.getByRole("textbox", { name: "Quantidade" }).fill("3000");
    await page.getByRole("textbox", { name: "Custo total" }).fill("1830000");
    await expect(page.getByText("Custo por L: R$ 6,10")).toBeVisible();
    await page.getByRole("button", { name: "Registrar entrada" }).click();

    await expect(page.getByText("Entrada registrada.")).toBeVisible();
    await expect(page).toHaveURL(/\/estoque\/movimentos$/);
    await expect(page.getByText("Diesel S10 E2E").first()).toBeVisible();

    await page.goto("/estoque/saldos");
    await expect(page.getByRole("heading", { level: 1, name: "Saldos" })).toBeVisible();
    await expect(page.getByText("Diesel S10 E2E").first()).toBeVisible();
    await expect(page.getByText("3.000 L").locator("visible=true").first()).toBeVisible();
    await expect(page.getByText("R$ 18.300,00").locator("visible=true").first()).toBeVisible();
    await expect(page.getByText("R$ 6,10 / L").locator("visible=true").first()).toBeVisible();
  });

  test("refuses an exit above the balance and keeps what was typed", async ({ page }) => {
    test.setTimeout(120_000);
    const space = await workspace(page);
    const product = await post<{ id: string }>(space, "/products", {
      name: "Diesel S10 E2E",
      category: "fuel",
      subcategory: "diesel_s10",
      unit: "liter",
    });
    await post(space, "/movements", {
      kind: "entry",
      lines: [{ product_id: product.id, quantity: 1_000_000, cost: 610_000 }],
    });

    await page.goto("/estoque/movimentos/novo?tipo=exit");
    await waitForHydration(page);
    await page.getByRole("combobox", { name: "Produto", exact: true }).click();
    await page.getByRole("option", { name: /^Diesel S10 E2E/ }).click();
    await expect(page.getByText("Disponível: 1.000 L")).toBeVisible();
    await page.getByRole("textbox", { name: "Quantidade" }).fill("5000");
    await page.getByRole("button", { name: "Registrar saída" }).click();

    await expect(page.getByText("Saldo insuficiente", { exact: false }).first()).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Quantidade" })).toHaveValue(/5\.?000/);
    await expect(page).toHaveURL(/\/estoque\/movimentos\/novo/);
  });

  test("lists the changes and the requests of what was done, in words", async ({ page }) => {
    test.setTimeout(150_000);
    const space = await workspace(page);
    await post(space, "/partners", {
      name: "Parceiro da Auditoria",
      phone: `+55${randomMobile()}`,
      document: randomCpf(),
      types: ["customer"],
    });
    const product = await post<{ id: string }>(space, "/products", {
      name: "Diesel S10 E2E",
      category: "fuel",
      subcategory: "diesel_s10",
      unit: "liter",
    });
    await post(space, "/movements", {
      kind: "entry",
      lines: [{ product_id: product.id, quantity: 500_000, cost: 305_000 }],
    });

    await page.goto("/auditoria/alteracoes");
    await waitForHydration(page);
    await expect(page.getByRole("heading", { level: 1, name: "Registro de alterações" })).toBeVisible();
    const partnerRow = page.getByRole("link", { name: "Cadastro de parceiro" });
    await expect(async () => {
      await page.reload();
      await expect(partnerRow).toBeVisible({ timeout: 4_000 });
    }).toPass({ timeout: 60_000 });
    await expect(page.getByRole("link", { name: "Registro de movimento" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Cadastro de produto" })).toBeVisible();
    await expect(page.getByText("Parceiro da Auditoria").locator("visible=true").first()).toBeVisible();
    await expect(page.getByText("Você").locator("visible=true").first()).toBeVisible();

    await partnerRow.click();
    await expect(page.getByRole("heading", { level: 1, name: "Cadastro de parceiro" })).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Dados cadastrados" })).toBeVisible();
    await expect(page.getByText("Parceiro da Auditoria").locator("visible=true").first()).toBeVisible();

    await page.goto("/auditoria/requisicoes?metodo=POST");
    await expect(page.getByRole("heading", { level: 1, name: "Registro de requisições" })).toBeVisible();
    const sent = page.getByRole("link", { name: "Envio" }).first();
    await expect(async () => {
      await page.reload();
      await expect(sent).toBeVisible({ timeout: 4_000 });
    }).toPass({ timeout: 60_000 });
    await sent.click();
    await expect(page.getByRole("heading", { level: 1, name: /^Envio de \// })).toBeVisible();
  });

  test("creates an integration key, shows it once, and revokes it", async ({ page, context }) => {
    test.setTimeout(120_000);
    await context.grantPermissions(["clipboard-read", "clipboard-write"]);
    await workspace(page);

    await page.goto("/chaves-de-integracao/nova");
    await waitForHydration(page);
    await page.getByRole("textbox", { name: "Nome da chave" }).fill("Automação E2E Real");
    await page.getByRole("checkbox", { name: "Ver Parceiros", exact: true }).click();
    await page.getByRole("button", { name: "Criar chave" }).click();

    const dialog = page.getByRole("dialog", { name: "Chave criada" });
    await expect(dialog).toBeVisible();
    const secret = dialog.getByRole("textbox", { name: "Chave de integração" });
    await expect(secret).toHaveValue(/^[0-9a-f-]{36}\.\S{20,}$/);
    const key = await secret.inputValue();
    expect(page.url()).not.toContain(key.split(".")[1]);
    await dialog.getByRole("checkbox", { name: "Guardei a chave em um lugar seguro" }).click();
    await dialog.getByRole("button", { name: "Concluir" }).click();

    await expect(page).toHaveURL(/\/chaves-de-integracao$/);
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(page.getByRole("link", { name: "Automação E2E Real" }).first()).toBeVisible();
    await expect(page.getByText(`••••${key.slice(-4)}`).first()).toBeVisible();
    expect(await page.content()).not.toContain(key.split(".")[1]);

    await page.getByRole("button", { name: "Ações de Automação E2E Real" }).click();
    await page.getByRole("menuitem", { name: "Revogar" }).click();
    const confirm = page.getByRole("alertdialog", { name: "Revogar a chave Automação E2E Real?" });
    await expect(confirm.getByRole("button", { name: "Cancelar" })).toBeFocused();
    await confirm.getByRole("button", { name: "Revogar" }).click();

    await expect(page.getByText("Chave revogada.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Automação E2E Real" })).toHaveCount(0);
  });
});

async function list<T>({ request, companyId }: Workspace, path: string): Promise<T[]> {
  const response = await request.get(`${API_URL}${path}`, { headers: headers(companyId) });
  expect(response.status(), await response.text()).toBe(200);
  return ((await response.json()) as { data: T[] }).data;
}

function today(): string {
  return new Date().toLocaleDateString("sv-SE", { timeZone: "America/Sao_Paulo" });
}

function inDays(days: number): string {
  const moment = new Date(Date.now() + days * 86_400_000);
  return moment.toLocaleDateString("sv-SE", { timeZone: "America/Sao_Paulo" });
}

test.describe("The weighing, finance, commercial, and purge areas against the real API", () => {
  test("registers a scale as a grain merchant, starts at the Dashboard, and lists the scale", async ({ page }) => {
    test.setTimeout(120_000);
    await workspace(page);

    await page.goto("/");
    await expect(page.getByRole("heading", { level: 1, name: "Dashboard" })).toBeVisible();
    await page.goto("/balanca/tickets");
    await expect(page.getByRole("heading", { level: 1, name: "Tickets" })).toBeVisible();

    await page.goto("/balanca/balancas/nova");
    await waitForHydration(page);
    await page.getByRole("textbox", { name: "Nome" }).fill("Balança E2E da matriz");
    await page.getByRole("button", { name: "Cadastrar balança" }).click();
    await expect(page.getByText("Balança cadastrada.", { exact: true })).toBeVisible();
    await expect(page).toHaveURL(/\/balanca\/balancas\/[0-9a-f-]{36}$/);
    await expect(page.getByRole("heading", { level: 1, name: "Balança E2E da matriz" })).toBeVisible();

    await page.goto("/balanca/balancas");
    await expect(page.getByRole("link", { name: "Balança E2E da matriz" })).toBeVisible();
  });

  test("registers a cash box and a transaction, then pays a payable with a baixa", async ({ page }) => {
    test.setTimeout(150_000);
    const space = await workspace(page);

    await page.goto("/financeiro/contas/nova");
    await waitForHydration(page);
    await page.getByText("Caixa", { exact: true }).click();
    await page.getByRole("textbox", { name: "Nome" }).fill("Caixa E2E");
    await page.getByRole("button", { name: "Cadastrar conta" }).click();
    await expect(page.getByText("Conta cadastrada.")).toBeVisible();
    await expect(page).toHaveURL(/\/financeiro\/contas$/);
    await expect(page.getByRole("link", { name: "Caixa E2E" })).toBeVisible();

    await page.goto("/financeiro/lancamentos/novo?tipo=saida");
    await waitForHydration(page);
    await page.getByRole("combobox", { name: "Conta" }).click();
    await page.getByRole("option", { name: /Caixa E2E/ }).click();
    await page.getByRole("textbox", { name: "Valor" }).fill("38,00");
    await page.getByRole("textbox", { name: "Descrição" }).fill("Tarifa E2E");
    await page.getByRole("combobox", { name: "Categoria" }).click();
    await page.getByRole("option", { name: "Energia" }).click();
    await page.getByRole("button", { name: "Registrar saída" }).click();
    await expect(page.getByText("Saída registrada.")).toBeVisible();
    await expect(page.getByText("Tarifa E2E").first()).toBeVisible();

    const partner = await post<{ id: string }>(space, "/partners", {
      name: "Fornecedor E2E",
      phone: `+55${randomMobile()}`,
      document: randomCpf(),
      types: ["carrier"],
    });
    const categories = await list<{ id: string; name: string }>(space, "/categories");
    const energy = categories.find((category) => category.name === "Energia");
    expect(energy).toBeDefined();
    const title = await post<{ id: string }>(space, "/titles", {
      kind: "payable",
      partner_id: partner.id,
      description: "Conta de energia E2E",
      category_id: energy?.id,
      installments: [{ due_on: inDays(5), amount: 150_000 }],
    });

    await page.goto("/financeiro/contas-a-pagar");
    await expect(page.getByRole("link", { name: "Conta de energia E2E" })).toBeVisible();
    await expect(page.getByText("R$ 1.500,00").first()).toBeVisible();

    await page.goto(`/financeiro/contas-a-pagar/${title.id}`);
    await waitForHydration(page);
    await expect(page.getByRole("heading", { level: 1, name: "Conta de energia E2E" })).toBeVisible();
    await page.getByRole("button", { name: "Dar baixa" }).first().click();
    const dialog = page.getByRole("dialog");
    await expect(dialog).toBeVisible();
    await dialog.getByRole("combobox", { name: "Pagar com" }).click();
    await page.getByRole("option", { name: /Caixa E2E/ }).click();
    await expect(dialog.getByRole("textbox", { name: "Valor pago" })).toHaveValue("1.500,00");
    await dialog.getByRole("button", { name: "Dar baixa" }).click();
    await expect(page.getByText("Baixa registrada.")).toBeVisible();

    const settlements = await list<{ title_id: string; amount: number }>(space, `/settlements?title_id=${title.id}`);
    expect(settlements.map((settlement) => settlement.amount)).toEqual([150_000]);
    await page.goto("/financeiro/lancamentos");
    await expect(page.getByText("R$ 1.500,00").first()).toBeVisible();
  });

  test("lets a lousa price be launched, and lists a purchase contract with its price in sacas", async ({
    page,
  }) => {
    test.setTimeout(150_000);
    const space = await workspace(page);
    const soy = await post<{ id: string }>(space, "/products", {
      name: "Soja E2E",
      category: "grain",
      subcategory: "soybean",
      unit: "kilogram",
    });

    await page.goto("/comercial/lousa");
    await waitForHydration(page);
    await expect(page.getByRole("heading", { level: 1, name: "Lousa" })).toBeVisible();
    await page.getByRole("button", { name: "Lançar lousa" }).first().click();
    const dialog = page.getByRole("dialog", { name: "Lançar lousa" });
    await dialog.getByRole("combobox", { name: "Produto" }).click();
    await page.getByRole("option", { name: /Soja E2E/ }).click();
    await dialog.getByRole("textbox", { name: "Preço por saca" }).fill("120,00");
    await dialog.getByRole("button", { name: "Lançar lousa", exact: true }).click();
    await expect(page.getByText("Lousa lançada.")).toBeVisible();
    await expect(page.getByText("R$ 120,00").first()).toBeVisible();
    const prices = await list<{ price_per_sack: number; product_id: string }>(space, "/board-prices");
    expect(prices.map((price) => [price.product_id, price.price_per_sack])).toEqual([[soy.id, 12_000]]);

    const producer = await post<{ id: string }>(space, "/partners", {
      name: "Produtor E2E",
      phone: `+55${randomMobile()}`,
      document: randomCpf(),
      types: ["producer"],
    });
    const harvest = await post<{ id: string }>(space, "/harvests", {
      name: "Soja E2E 2026",
      crop: "soybean",
      starts_on: "2026-01-01",
      ends_on: "2026-12-31",
    });
    const contract = await post<{ id: string }>(space, "/contracts", {
      kind: "purchase",
      harvest_id: harvest.id,
      partner_id: producer.id,
      product_id: soy.id,
      quantity: 30_000_000,
      pricing: "fixed",
      price_per_sack: 12_500,
      payment_modality: "on_delivery",
      delivery_from: today(),
      delivery_until: inDays(60),
    });

    await page.goto("/comercial/contratos");
    await expect(page.getByRole("heading", { level: 1, name: "Contratos" })).toBeVisible();
    await expect(page.getByText("Produtor E2E").first()).toBeVisible();
    await expect(page.getByText("Soja E2E").first()).toBeVisible();

    await page.goto(`/comercial/contratos/${contract.id}`);
    await expect(page.getByRole("heading", { level: 1, name: /^Contrato de compra (\d{3,}\/\d{4} )?· Produtor E2E$/ })).toBeVisible();
    await expect(page.getByText("R$ 125,00").first()).toBeVisible();
    await expect(page.getByText("500,00 sc (30.000 kg)").first()).toBeVisible();
  });

  test("opens the exports page with nothing to download and starts a purge request without confirming it", async ({
    page,
  }) => {
    test.setTimeout(120_000);
    const space = await workspace(page);

    await page.goto("/companhias/exportacoes");
    await expect(page.getByRole("heading", { level: 1, name: "Dados exportados" })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Nenhum arquivo de dados" })).toBeVisible();

    await page.goto("/companhia/apagar");
    await waitForHydration(page);
    await expect(page.getByText("Apagar é definitivo.")).toBeVisible();
    await expect(page.getByRole("radio")).toHaveCount(0);
    await expect(page.getByText(/O código vai por e-mail para .*Seu celular ainda não foi confirmado\./)).toBeVisible();
    await page.getByRole("button", { name: "Receber código" }).click();
    await expect(page.getByRole("heading", { name: "Confirme o pedido" })).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Código de 6 dígitos" })).toBeVisible();

    const company = await space.request.get(`${API_URL}/company`, { headers: headers(space.companyId) });
    expect(company.status()).toBe(200);
    const body = (await company.json()) as { data: { purge: unknown } };
    expect(body.data.purge).toBeNull();
    await page.goto("/companhia");
    await expect(page.getByText(/Esta companhia será apagada/)).toHaveCount(0);
  });
});
