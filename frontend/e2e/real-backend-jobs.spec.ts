import { execFileSync } from "node:child_process";

import { expect, test, type Browser, type Page } from "@playwright/test";

import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { BACKEND_LOG, logInViaApi, newPerson, registerViaApi, waitForAuthLimit } from "./support/real-backend";
import {
  api,
  checkAccessible,
  dayInBrasilia,
  grain,
  monthsAgo,
  newPartner,
  newWorld,
  picture,
  type World,
} from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const PSQL = process.env.E2E_PSQL;
const ALWAYS = ["/tarefas/hoje", "/tarefas/minhas", "/companhia", "/assistentes"];
const ACTIONS: Record<string, string> = { read: "Ver", create: "Criar", update: "Editar", delete: "Remover" };
const RESOURCES: Record<string, string> = {
  title: "Contas a pagar e a receber",
  settlement: "Baixas",
  account: "Contas e caixa",
  ticket: "Tickets",
  participant_alias: "Participantes da balança",
  product_alias: "Produtos da balança",
  discount_alias: "Descontos da balança",
  product: "Produtos",
  partner: "Parceiros",
  harvest: "Safras",
  stock_balance: "Saldos de estoque",
  movement: "Movimentos",
  stock_entry_exit: "Entradas e saídas de estoque",
  time_punch: "Ponto",
};

type Member = { page: Page; forbidden: string[] };
type Balance = { product_id: string; owner_id: string | null; harvest_id: string | null; quantity: number };
type Ticket = { id: string; scale_code: string; stock_status: string; harvest_id: string | null };

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
  await allowed(page);
}

async function allowed(page: Page): Promise<void> {
  await expect(page.getByRole("heading", { level: 1 }).first()).toBeVisible();
  await expect.soft(page.getByText(/Sem permissão|não tem permissão(?! para ver (os parceiros|as categorias))/i), `permission text at ${page.url()}`).toHaveCount(0);
}

async function tick(page: Page, codes: string[]): Promise<void> {
  for (const code of codes) {
    const [resource, action] = code.split(":");
    await page.getByRole("checkbox", { name: `${ACTIONS[action]} ${RESOURCES[resource]}`, exact: true }).check();
  }
}

async function hire(
  owner: Page,
  browser: Browser,
  world: World,
  mark: (form: Page) => Promise<void>,
  codes: string[],
): Promise<Member> {
  const context = await browser.newContext();
  const person = await registerViaApi(context.request, { ...newPerson("cargo"), name: "Membro E2E" });
  await logInViaApi(context.request, person, person.email, "sign_up");

  await open(owner, "/membros/novo");
  await owner.getByLabel("E-mail ou celular da pessoa").fill(person.email);
  await mark(owner);
  await waitForAuthLimit();
  await owner.getByRole("button", { name: "Adicionar membro", exact: true }).click();
  await expect(owner.getByText("Membro adicionado.").first()).toBeVisible();

  const members = await api<{ user_id: string; permissions: string[] }[]>(world, "get", "/members?per_page=100");
  const saved = members.find((each) => each.user_id === person.id);
  expect([...(saved?.permissions ?? [])].sort()).toEqual([...codes].sort());

  const page = await context.newPage();
  await page.addInitScript((id) => {
    window.localStorage.setItem("active_company_id", id);
    window.sessionStorage.setItem("active_company_id", id);
  }, world.companyId);
  const forbidden: string[] = [];
  page.on("response", (response) => {
    if (response.status() === 403 && response.url().startsWith(API_URL)) {
      forbidden.push(`${response.request().method()} ${new URL(response.url()).pathname} (at ${page.url()})`);
    }
  });
  return { page, forbidden };
}

async function menuIs(page: Page, expected: string[]): Promise<void> {
  const links = page.getByRole("navigation", { name: "Menu principal" }).getByRole("link");
  await expect
    .poll(async () => (await links.evaluateAll((all) => all.map((link) => link.getAttribute("href") ?? ""))).sort())
    .toEqual([...expected, ...ALWAYS].sort());
}

const balances = async (world: World, productId: string) =>
  (await api<Balance[]>(world, "get", "/stock-balances?per_page=100")).filter((row) => row.product_id === productId);

const balanceOf = async (world: World, productId: string, ownerId: string | null) =>
  (await balances(world, productId))
    .filter((row) => row.owner_id === ownerId)
    .reduce((sum, row) => sum + row.quantity, 0);

const ticketStatus = async (world: World, ticketId: string) =>
  (await api<Ticket>(world, "get", `/tickets/${ticketId}`)).stock_status;

async function approve(world: World, ticketId: string): Promise<void> {
  const { manual } = await api<{ manual: { approval: { version: number } } }>(world, "get", `/tickets/${ticketId}`);
  await api(world, "post", `/manual-tickets/${ticketId}/approve`, { version: manual.approval.version }, 200);
}

const bran = async (world: World) =>
  (await api<{ id: string }>(world, "post", "/products", { name: "Farelo E2E", category: "other", unit: "kilogram" })).id;

async function refusedLoad(world: World, productId: string): Promise<Ticket> {
  const sent = await api<Ticket>(world, "post", "/manual-tickets", {
    product_id: productId,
    direction: "outbound",
    own_stock: true,
    gross_weight_kg: 30_000,
    tare_weight_kg: 10_000,
    second_weighing_at: new Date(Date.now() - 60_000).toISOString(),
    tractor_plate: "XYZ9K88",
  });
  await approve(world, sent.id);
  await expect.poll(() => ticketStatus(world, sent.id), { timeout: 30_000 }).toBe("rejected");
  return api<Ticket>(world, "get", `/tickets/${sent.id}`);
}

test("pays bills: pays a payable, corrects the payment and removes it", async ({ page, browser }) => {
  test.setTimeout(240_000);
  const world = await newWorld(page, "paga");
  await api(world, "post", "/accounts", {
    name: "Caixa E2E",
    kind: "cash",
    opening_balance: 100_000,
    opening_on: `${monthsAgo(1)}-01`,
  });
  const categories = await api<{ id: string; name: string }[]>(world, "get", "/categories?per_page=100");
  const title = await api<{ id: string }>(world, "post", "/titles", {
    kind: "payable",
    description: "Energia da oficina",
    category_id: categories.find((category) => category.name === "Energia")?.id,
    installments: [{ due_on: dayInBrasilia(), amount: 7_000 }],
  });
  const status = async () => (await api<{ status: string }>(world, "get", `/titles/${title.id}`)).status;
  const codes = ["title:read", "settlement:create", "settlement:delete", "account:read"];
  const { page: member, forbidden } = await hire(page, browser, world, (form) => tick(form, codes), codes);

  await open(member, "/financeiro/contas-a-pagar");
  await menuIs(member, [
    "/painel",
    "/financeiro/contas-a-pagar",
    "/financeiro/contas-a-receber",
    "/financeiro/contas",
    "/financeiro/previsao",
    "/financeiro/fechamento",
  ]);
  await member.getByRole("link", { name: /Energia da oficina/ }).locator("visible=true").first().click();
  await expect(member).toHaveURL(new RegExp(`/financeiro/contas-a-pagar/${title.id}`));
  await allowed(member);

  await member.getByRole("button", { name: "Dar baixa na parcela 1" }).locator("visible=true").first().click();
  const settle = member.getByRole("dialog", { name: "Dar baixa em Energia da oficina" });
  await expect(settle.getByRole("combobox", { name: "Pagar com" })).toContainText("Caixa E2E");
  await settle.getByRole("textbox", { name: "Valor pago" }).fill("70,00");
  await checkAccessible(member);
  await settle.getByRole("button", { name: "Dar baixa", exact: true }).click();
  await expect(member.getByText("Baixa registrada.").first()).toBeVisible();
  await expect.poll(status).toBe("settled");

  await member.getByRole("button", { name: /^Corrigir a baixa de / }).locator("visible=true").first().click();
  const redo = member.getByRole("alertdialog", { name: /e lançar de novo\?$/ });
  await redo.getByRole("textbox", { name: "Motivo do estorno" }).fill("Conta errada na baixa");
  await redo.getByRole("button", { name: "Estornar e lançar de novo" }).click();
  await expect(settle).toBeVisible();
  await settle.getByRole("button", { name: "Dar baixa", exact: true }).click();
  await expect(settle).toBeHidden();
  await expect.poll(status).toBe("settled");

  await member.getByRole("button", { name: /^Estornar a baixa de / }).locator("visible=true").first().click();
  const remove = member.getByRole("alertdialog", { name: /^Estornar a baixa de / });
  await remove.getByRole("textbox", { name: "Motivo do estorno" }).fill("Pagamento não saiu do caixa");
  await remove.getByRole("button", { name: "Estornar baixa" }).click();
  await expect(member.getByText("Baixa estornada.").first()).toBeVisible();
  await expect.poll(status).not.toBe("settled");
  await allowed(member);
  await picture(member, "cargo-01-paga-contas");
  expect.soft(forbidden).toEqual([]);
});

test("works at the scale: corrects a discount, links a name, relaunches a load and undoes a used entry", async ({
  page,
  browser,
}) => {
  test.setTimeout(360_000);
  const world = await newWorld(page, "balanca");
  const soy = await grain(world);
  const producer = await newPartner(world, "Produtor E2E", "producer");
  const scale = await api<{ id: string }>(world, "post", "/scales", {
    name: "Balança E2E",
    responsible_user_id: world.userId,
  });
  const weighed = new Date(Date.now() - 3_600_000).toISOString();
  const received = await api<{ id: string }>(world, "post", "/tickets", {
    scale_id: scale.id,
    external_id: "7001",
    scale_code: "7001",
    direction: "inbound",
    tare_weight_kg: 12_000,
    gross_weight_kg: 32_000,
    first_weighing_at: weighed,
    second_weighing_at: weighed,
    tractor_plate: "ABC1D23",
    product: { external_id: "10", name: "SOJA BAL" },
    participants: [{ partner_type: "producer", external_id: "77", name: "JOSE BALANCA" }],
    discounts: [{ external_id: "1", name: "Umidade", discount_percentage: "2.0", weight_kg: "400" }],
  });
  const products = await api<{ id: string }[]>(world, "get", "/product-aliases?per_page=100");
  await api(world, "patch", `/product-aliases/${products[0].id}`, { product_id: soy.productId });
  // The company's grain is no longer refused for lack of balance; its other products still are.
  const meal = await bran(world);
  const refused = await refusedLoad(world, meal);

  const codes = [
    "ticket:read",
    "ticket:update",
    "participant_alias:read",
    "participant_alias:update",
    "product_alias:read",
    "product_alias:update",
    "discount_alias:read",
    "discount_alias:update",
    "product:read",
    "partner:read",
    "harvest:read",
    "stock_balance:read",
    "movement:create",
  ];
  const { page: member, forbidden } = await hire(
    page,
    browser,
    world,
    (form) => tick(form, codes),
    codes,
  );

  await open(member, "/balanca/tickets");
  await menuIs(member, [
    "/painel",
    "/balanca/tickets",
    "/balanca/revisao",
    "/balanca/codigos",
    "/estoque/saldos",
    "/estoque/dividas-de-grao",
    "/estoque/produtos",
    "/estoque/residuo-da-limpeza",
    "/estoque/safras",
    "/parceiros",
  ]);

  await open(member, `/balanca/tickets/${received.id}`);
  await member.getByRole("link", { name: "Corrigir", exact: true }).click();
  await allowed(member);
  await member.getByRole("textbox", { name: /^Percentual/ }).fill("1");
  await member.getByRole("textbox", { name: /^Peso descontado/ }).fill("200");
  await member.getByRole("textbox", { name: /^Motivo da correção/ }).fill("Umidade lida errada na balança");
  await member.getByRole("button", { name: "Salvar correção" }).click();
  await expect(member).toHaveURL(new RegExp(`/balanca/tickets/${received.id}$`));

  await open(member, "/balanca/codigos/participantes");
  await member.getByRole("button", { name: "Vincular o código 77, JOSE BALANCA" }).locator("visible=true").click();
  const link = member.getByRole("dialog", { name: "Vincular “JOSE BALANCA”" });
  await link.getByRole("combobox", { name: "Parceiro" }).click();
  await member.getByRole("option", { name: /^Produtor E2E/ }).click();
  await checkAccessible(member);
  await link.getByRole("button", { name: "Vincular", exact: true }).click();
  await expect(member.getByText("Código vinculado.").first()).toBeVisible();
  await expect.poll(() => ticketStatus(world, received.id), { timeout: 120_000 }).toBe("posted");
  expect(await balanceOf(world, soy.productId, producer.id)).toBe(19_800_000);

  await api(world, "post", "/movements", {
    kind: "entry",
    reason: "Teste de navegador",
    lines: [{ product_id: meal, quantity: 25_000_000, cost: 100_000 }],
  });
  await open(member, "/balanca/tickets/recusados");
  await member.getByRole("button", { name: `Relançar o ticket ${refused.scale_code}`, exact: true }).click();
  const relaunch = member.getByRole("alertdialog", { name: `Relançar o ticket ${refused.scale_code} no estoque?` });
  await relaunch.getByRole("button", { name: "Relançar", exact: true }).click();
  await expect.poll(() => ticketStatus(world, refused.id), { timeout: 30_000 }).toBe("posted");

  const held = (await balances(world, soy.productId)).find((row) => row.owner_id === producer.id);
  await api(world, "post", "/movements", {
    kind: "exit",
    reason: "Teste de navegador",
    lines: [{ product_id: soy.productId, harvest_id: held?.harvest_id, owner_id: producer.id, quantity: 10_000_000 }],
  });
  await open(member, `/balanca/tickets/${received.id}`);
  await member.getByRole("button", { name: "Desfazer lançamento" }).first().click();
  await member
    .getByRole("alertdialog", { name: "Desfazer o lançamento do ticket 7001?" })
    .getByRole("button", { name: "Ver o que acontece se desfizer" })
    .click();
  await expect(member.getByRole("heading", { level: 1, name: "Desfazer a entrada do ticket 7001" })).toBeVisible();
  await allowed(member);
  await member.getByRole("textbox", { name: "Motivo" }).fill("Ticket lançado no produtor errado");
  await checkAccessible(member);
  await member.getByRole("button", { name: "Aceitar", exact: true }).click();
  await expect.poll(() => ticketStatus(world, received.id), { timeout: 60_000 }).not.toBe("posted");
  await expect.poll(() => balanceOf(world, soy.productId, producer.id), { timeout: 30_000 }).toBeLessThanOrEqual(0);
  await allowed(member);
  await picture(member, "cargo-02-balanca");
  expect.soft(forbidden).toEqual([]);
});

test("posts entries and exits: posts the entry a refused load was missing", async ({ page, browser }) => {
  test.setTimeout(240_000);
  const world = await newWorld(page, "lanca");
  const meal = await bran(world);
  await refusedLoad(world, meal);
  const codes = ["stock_entry_exit:create", "movement:read", "product:read", "harvest:read", "partner:read"];
  const { page: member, forbidden } = await hire(page, browser, world, (form) => tick(form, codes), codes);

  await open(member, "/estoque/movimentos");
  await menuIs(member, [
    "/estoque/movimentos",
    "/estoque/produtos",
    "/estoque/residuo-da-limpeza",
    "/estoque/safras",
    "/parceiros",
  ]);
  await member.getByRole("link", { name: "Registrar movimento" }).first().click();
  await allowed(member);
  await member.getByRole("radio", { name: /^Entrada/ }).check();
  await member.getByRole("button", { name: "Continuar", exact: true }).click();
  await member.getByRole("combobox", { name: "Produto", exact: true }).click();
  await member.getByRole("option", { name: /^Farelo E2E/ }).click();
  await member.getByRole("textbox", { name: "Quantidade" }).fill("25000");
  await member.getByRole("textbox", { name: "Custo total" }).fill("1000,00");
  await checkAccessible(member);
  await member.getByRole("button", { name: "Registrar entrada", exact: true }).click();
  await expect(member.getByText("Entrada registrada.").first()).toBeVisible();
  await expect.poll(() => balanceOf(world, meal, null)).toBe(25_000_000);
  await allowed(member);
  await picture(member, "cargo-03-entradas");
  expect.soft(forbidden).toEqual([]);
});

test("accountant: informs an NCM and registers a tax rule, with no partner, bill or salary in the menu", async ({
  page,
  browser,
}) => {
  test.setTimeout(240_000);
  const world = await newWorld(page, "contador");
  const soy = await grain(world);
  await api(world, "post", "/tax-profiles", { name: "Atacadista E2E" });
  const codes = [
    "tax_rule:read",
    "tax_rule:create",
    "tax_rule:update",
    "tax_profile:read",
    "tax_profile:create",
    "tax_profile:update",
    "product_tax:read",
    "product_tax:update",
    "fiscal_profile:read",
    "product:read",
  ];
  const { page: member, forbidden } = await hire(
    page,
    browser,
    world,
    (form) => form.getByRole("button", { name: "Contador", exact: true }).click(),
    codes,
  );

  await open(member, "/fiscal/produtos");
  await menuIs(member, [
    "/estoque/produtos",
    "/estoque/residuo-da-limpeza",
    "/fiscal/regras",
    "/fiscal/perfis",
    "/fiscal/produtos",
    "/fiscal/perfil",
  ]);
  await member.getByRole("button", { name: "Ações de Soja E2E" }).locator("visible=true").click();
  await member.getByRole("menuitem", { name: "Informar NCM" }).click();
  const tax = member.getByRole("dialog");
  await tax.getByRole("textbox", { name: /^NCM/ }).fill("12019000");
  await checkAccessible(member);
  await tax.getByRole("button", { name: "Salvar", exact: true }).click();
  await expect(member.getByText("Alterações salvas.").first()).toBeVisible();
  await expect
    .poll(async () => (await api<{ product_id: string; ncm: string | null }[]>(world, "get", "/product-taxes")))
    .toContainEqual(expect.objectContaining({ product_id: soy.productId, ncm: "12019000" }));

  await open(member, "/fiscal/regras");
  await member
    .getByRole("link", { name: "Cadastrar regra para Atacadista E2E, dentro do estado" })
    .locator("visible=true")
    .click();
  await allowed(member);
  const pick = async (field: string, option: RegExp) => {
    await member.getByRole("combobox", { name: field }).click();
    await member.getByRole("option", { name: option }).click();
  };
  await member.getByRole("textbox", { name: "Natureza da operação" }).fill("Venda de produção do estabelecimento");
  await member.getByRole("textbox", { name: "CFOP" }).fill("5101");
  await pick("CST do ICMS", /^51 · /);
  await pick("Origem da mercadoria", /^0 · /);
  await pick("Modalidade da base de cálculo do ICMS", /^3 · /);
  await member.getByRole("textbox", { name: "Alíquota do ICMS" }).fill("12");
  await member.getByRole("textbox", { name: "Diferimento do ICMS" }).fill("100");
  await pick("CST do PIS", /^01 · /);
  await member.getByRole("textbox", { name: "Alíquota do PIS" }).fill("1,65");
  await pick("CST da COFINS", /^06 · /);
  await checkAccessible(member);
  await member.getByRole("button", { name: "Cadastrar regra" }).click();
  await expect(member.getByText("Regra cadastrada.").first()).toBeVisible();
  await allowed(member);
  await picture(member, "cargo-04-contador");
  expect.soft(forbidden).toEqual([]);
});

test("checks the time clock: accepts a pick and closes the month", async ({ page, browser }) => {
  test.skip(!PSQL, "Needs E2E_PSQL to date the punches in the month before.");
  test.setTimeout(240_000);
  const world = await newWorld(page, "confere");
  const partner = await newPartner(world, "Ajudante Inventado", "employee");
  const employee = await api<{ id: string }>(world, "post", "/employees", {
    partner_id: partner.id,
    kind: "day_laborer",
    job_title: "Ajudante",
    admitted_on: `${monthsAgo(2)}-01`,
    user_id: world.userId,
  });
  const punch = async (data: Record<string, unknown>) =>
    (await api<{ id: string }>(world, "post", "/time-punches", data)).id;
  const openEntry = await punch({});
  const picked = await punch({ role: "entrada" });
  const out = await punch({});
  await api(world, "post", `/time-punches/${openEntry}/disregard`, { reason: "Marcação feita por engano" }, 200);
  const month = monthsAgo(1);
  for (const [punchId, time] of [
    [picked, "08:00"],
    [out, "17:00"],
  ]) {
    const updated = execFileSync(
      "psql",
      [PSQL ?? "", "-Atc", `UPDATE staff.time_punches SET punched_at = '${month}-10T${time}:00-03:00' WHERE id = '${punchId}' RETURNING id`],
      { encoding: "utf8" },
    );
    expect(updated).toContain(punchId);
  }
  const [year, number] = month.split("-");
  const day = `10/${number}/${year}`;
  const codes = ["time_punch:read", "time_punch:update"];
  const { page: member, forbidden } = await hire(page, browser, world, (form) => tick(form, codes), codes);

  await open(member, "/ponto");
  await menuIs(member, ["/ponto"]);
  await expect(member.getByRole("status").filter({ hasText: "Marcações para conferir (1)" })).toBeVisible();

  await open(member, `/funcionarios/${employee.id}/ponto?mes=${month}`);
  await member.getByRole("button", { name: `Ver o dia ${day}` }).locator("visible=true").click();
  await member.getByRole("button", { name: "Aceitar a escolha da marcação das 08:00" }).click();
  await expect(member.getByRole("button", { name: "Aceitar a escolha da marcação das 08:00" })).toHaveCount(0);
  await checkAccessible(member);
  await member.keyboard.press("Escape");
  await member.getByRole("button", { name: /^Fechar o mês de / }).click();
  const closing = member.getByRole("dialog", { name: /^Fechar o mês de / });
  await closing.getByRole("button", { name: "Fechar mês", exact: true }).click();
  await expect(member.getByText("Mês fechado.").first()).toBeVisible();
  await expect(member.getByRole("button", { name: /^Fechar o mês de / })).toHaveCount(0);
  await allowed(member);
  await picture(member, "cargo-05-ponto");
  expect.soft(forbidden).toEqual([]);
});
