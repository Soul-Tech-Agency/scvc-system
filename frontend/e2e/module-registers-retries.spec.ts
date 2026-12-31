import { expect, test, type Page, type Request } from "@playwright/test";

import { PARTNER_CONTRACT_ID, aPartnerContract } from "@/features/finance/partner-contracts/test/factories";
import { ME_ID as BUYER_ID, aRequest, quoting } from "@/features/procurement/test/factories";
import {
  ANA,
  JOAO,
  ME_ID,
  SECTOR_ID,
  aSector,
  aTask,
  anArea,
  anObservation,
} from "@/features/tasks/test/factories";
import { aMovement, aPartner, aProduct, aUser, errorBody, pageOf } from "@/test/factories";

import { nextNumberReads } from "./finance-brokerage-world";
import { SHORT, baseHandlers, worldOf } from "./finance-commerce-world";
import { serviceHandlers, serviceState } from "./finance-service-contracts-world";
import { HARVEST_RECORD_ID, application, farmOwner, farming } from "./farming-mock";
import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers, type Reply } from "./support/mock-api";
import { posted, weighing } from "./weighing-mock";

const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
const ALREADY_SAVED = "Este registro já tinha sido salvo. Nada foi duplicado.";
const REUSED = "O registro anterior já foi salvo. Confira na lista antes de registrar outro.";

const diesel = aProduct({ id: "d1", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
const joao = aPartner({ id: "pj", name: "João da Silva", types: ["producer"] });

const merchant = weighing({
  "GET /products": () => ({ status: 200, body: pageOf([diesel, aProduct({ id: "k1", name: "Adubo", category: "fertilizer", subcategory: "npk" })]) }),
  "GET /products/*": (_request, [id]) => ({
    status: 200,
    body: { data: id === "d1" ? diesel : aProduct({ id: "k1", name: "Adubo", category: "fertilizer", subcategory: "npk" }) },
  }),
  "GET /partners": () => ({ status: 200, body: pageOf([joao]) }),
  "GET /partners/*": () => ({ status: 200, body: { data: joao } }),
  "GET /movements": () => ({ status: 200, body: pageOf([]) }),
  "POST /manual-tickets/duplicate-check": () => ({ status: 200, body: { data: { count: 0 } } }),
});

type Register = {
  path: string;
  api: string;
  company: string;
  handlers: Handlers;
  data: object;
  submit: string;
  done: string;
  link: RegExp;
  fill: (page: Page) => Promise<void>;
};

type Confirmation = { flag: RegExp; code: string };

async function openPage(page: Page, form: Pick<Register, "path" | "api" | "company" | "handlers" | "data">, confirmation?: Confirmation) {
  const world = { saved: new Map<string, string>(), sent: [] as string[] };
  const save = (request: Request): Reply => {
    const key = request.headers()["idempotency-key"] ?? "";
    const body = request.postData() ?? "";
    world.sent.push(body);
    const earlier = world.saved.get(key);
    if (earlier === body) return { status: 200, body: form.data };
    if (earlier !== undefined) return { status: 422, body: errorBody("idempotency_key_reused", REUSED) };
    if (confirmation && !confirmation.flag.test(body)) {
      return { status: 422, body: errorBody(confirmation.code, "Confirme para registrar.") };
    }
    world.saved.set(key, body);
    return { status: 201, body: form.data };
  };
  await storeActiveCompany(page, form.company);
  await mockApi(page, { ...form.handlers, [`POST ${form.api}`]: save });
  let dropped = false;
  await page.route(
    (url) => url.pathname.endsWith(form.api),
    async (route) => {
      const request = route.request();
      const unconfirmed = confirmation && !confirmation.flag.test(request.postData() ?? "");
      if (request.method() !== "POST" || dropped || unconfirmed) {
        await route.fallback();
        return;
      }
      dropped = true;
      save(request);
      await route.abort("connectionreset");
    },
  );
  page.on("dialog", (dialog) => void dialog.accept());
  await page.goto(form.path);
  await waitForHydration(page);
  return world;
}

async function expectFocusedAlert(page: Page, text: string) {
  await expect(page.getByRole("alert").filter({ hasText: text })).toBeFocused();
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

async function choose(page: Page, field: string, option: RegExp) {
  const combobox = page.getByRole("combobox", { name: field, exact: true });
  await combobox.click();
  await page.getByRole("option", { name: option }).click();
  await expect(page.getByRole("listbox")).toHaveCount(0);
  await expect(combobox).toBeFocused();
}

const submitOf = (page: Page, form: { submit: string }) => page.getByRole("button", { name: form.submit, exact: true });

async function next(page: Page, heading: string) {
  await page.getByRole("button", { name: "Continuar" }).click();
  await expect(page.getByRole("heading", { level: 2, name: heading })).toBeVisible();
}

async function atLastStep(page: Page, submit: string) {
  const last = submitOf(page, { submit });
  await expect(page.getByRole("button", { name: "Continuar" }).or(last)).toBeVisible();
  return last.isVisible();
}

const movement: Register = {
  path: "/estoque/movimentos/novo",
  api: "/movements",
  company: owner.id,
  handlers: merchant,
  data: { negative_balances: [], data: aMovement() },
  submit: "Registrar saída",
  done: "Saída registrada.",
  link: /^Ver movimentos/,
  fill: async (page) => {
    if (await atLastStep(page, "Registrar saída")) return;
    await page.getByRole("radio", { name: "Saída" }).click();
    await next(page, "Produto e quantidade");
    await choose(page, "Produto", /^Diesel S10/);
    await page.getByRole("textbox", { name: "Quantidade" }).fill("1200");
  },
};

const ticket: Register = {
  path: "/balanca/tickets/novo",
  api: "/manual-tickets",
  company: owner.id,
  handlers: merchant,
  data: { data: posted },
  submit: "Registrar ticket",
  done: `Ticket manual ${posted.scale_code} registrado.`,
  link: /^Ver tickets/,
  fill: async (page) => {
    const plate = page.getByRole("textbox", { name: "Placa do cavalo" });
    if (await atLastStep(page, "Registrar ticket")) {
      await page.getByRole("button", { name: "Editar etapa O ticket" }).click();
      await plate.fill("ABC1D23");
      await page.getByRole("button", { name: "Voltar à conferência" }).click();
      return;
    }
    await page.getByRole("radio", { name: "Entrada" }).click();
    await choose(page, "Produto", /^Adubo/);
    await choose(page, "Produtor", /^João da Silva/);
    await plate.fill("ABC1D23");
    await next(page, "As pesagens");
    await page.getByRole("textbox", { name: "Peso bruto" }).fill("32500");
    await page.getByRole("textbox", { name: "Tara" }).fill("14500");
    await page.getByRole("textbox", { name: "Hora da 2ª pesagem" }).fill("00:01");
    await next(page, "Conferir");
  },
};

const commerce = worldOf(SHORT);
const service = serviceState();
const trading = baseHandlers(commerce, {
  ...serviceHandlers(service),
  ...nextNumberReads(commerce, "012/2026"),
  "GET /input-purchases": () => ({ status: 200, body: pageOf([]) }),
  "GET /partner-contracts": () => ({ status: 200, body: pageOf([]) }),
  "GET /partner-contracts/next-number": () => ({ status: 200, body: { data: { number: "004/2026" } } }),
  "GET /partner-contracts/seller-balance": () => ({ status: 200, body: { data: null } }),
  "GET /partner-contracts/sellers": () => ({ status: 200, body: { data: [] } }),
  "GET /partner-contracts/eligible-sellers": () => ({
    status: 200,
    body: { data: [{ partner_id: "01960000-0000-7000-8000-0000000009e1", name: "Sócio A" }] },
  }),
  "GET /partner-contracts/*": () => ({ status: 200, body: { data: aPartnerContract() } }),
});
const HARVEST = commerce.harvest.name;

const FORMS: (Register & { name: string })[] = [
  { name: "movement", ...movement },
  { name: "manual ticket", ...ticket },
  {
    name: "field application",
    path: "/lavoura/aplicacoes/nova",
    api: "/field-applications",
    company: farmOwner.id,
    handlers: farming(),
    data: { data: application },
    submit: "Registrar aplicação",
    done: "Aplicação registrada.",
    link: /^Ver aplicações/,
    fill: async (page) => {
      if (await atLastStep(page, "Registrar aplicação")) return;
      await choose(page, "Talhão", /^Talhão A/);
      await next(page, "Produtos");
      await choose(page, "Produto do item 1", /^Disperse/);
      await page.getByRole("textbox", { name: "Dose do item 1" }).fill("100");
      await expect(page.getByRole("textbox", { name: "Quantidade usada do item 1" })).toHaveValue("10");
    },
  },
  {
    name: "harvest record",
    path: "/lavoura/colheitas/nova",
    api: "/harvest-records",
    company: farmOwner.id,
    handlers: farming(),
    data: { data: { id: HARVEST_RECORD_ID } },
    submit: "Registrar colheita",
    done: "Colheita registrada.",
    link: /^Ver colheitas/,
    fill: async (page) => {
      if (await atLastStep(page, "Registrar colheita")) return;
      await choose(page, "Talhão", /^Talhão A/);
      await next(page, "A carga");
      await page.getByRole("textbox", { name: "Peso líquido" }).fill("18000");
      await page.getByRole("textbox", { name: "Peso final" }).fill("17460");
    },
  },
  {
    name: "contract",
    path: "/comercial/contratos/novo",
    api: "/contracts",
    company: owner.id,
    handlers: trading,
    data: { data: { ...commerce.purchaseFixed, number: "012/2026" } },
    submit: "Cadastrar contrato",
    done: "Contrato 012/2026 cadastrado.",
    link: /^Ver contratos/,
    fill: async (page) => {
      if (await atLastStep(page, "Cadastrar contrato")) return;
      await page.getByRole("radio", { name: "Compra" }).click();
      await choose(page, "Produtor", /^Ana(?! Filial)/);
      await choose(page, "Produto", /^Soja/);
      await expect(page.getByRole("combobox", { name: "Safra" })).toContainText(HARVEST);
      await next(page, "Quantidade e preço");
      await page.getByRole("textbox", { name: "Quantidade" }).fill("500");
      await page.getByRole("textbox", { name: /^Preço por saca/ }).fill("65,00");
      await next(page, "Pagamento");
      await page.getByRole("radio", { name: "Sobre rodas" }).click();
      await next(page, "Entrega");
      await next(page, "Corretor (opcional)");
    },
  },
  {
    name: "partner contract",
    path: "/comercial/contratos-de-socios/novo",
    api: "/partner-contracts",
    company: owner.id,
    handlers: trading,
    data: { data: aPartnerContract({ id: PARTNER_CONTRACT_ID, number: "004/2026" }) },
    submit: "Cadastrar contrato de sócio",
    done: "Contrato de sócio 004/2026 cadastrado.",
    link: /^Ver contratos de sócios/,
    fill: async (page) => {
      await choose(page, "Vendedor (sócio)", /^Sócio A/);
      await choose(page, "Comprador", /^Ana Filial/);
      await choose(page, "Produto", /^Soja/);
      await expect(page.getByRole("combobox", { name: "Safra" })).toContainText(HARVEST);
      await page.getByRole("textbox", { name: "Quantidade" }).fill("500");
      await page.getByRole("textbox", { name: "Preço por saca" }).fill("65,00");
      await page.getByRole("textbox", { name: "De", exact: true }).fill("01/02/2026");
      await page.getByRole("textbox", { name: "Até", exact: true }).fill("30/06/2026");
    },
  },
  {
    name: "service contract",
    path: "/comercial/contratos/servico/novo",
    api: "/service-contracts",
    company: owner.id,
    handlers: trading,
    data: { data: service.contract },
    submit: "Cadastrar contrato de serviço",
    done: `Contrato de serviço ${service.contract.number} cadastrado.`,
    link: /^Ver contratos de serviço/,
    fill: async (page) => {
      if (await atLastStep(page, "Cadastrar contrato de serviço")) return;
      await choose(page, "Cliente", /^Ana(?! Filial)/);
      await choose(page, "Produto", /^Soja/);
      await expect(page.getByRole("combobox", { name: "Safra" })).toContainText(HARVEST);
      await next(page, "Serviços e preços");
      await page.getByRole("checkbox", { name: "Limpeza" }).click();
      await page.getByRole("radio", { name: "Por saca" }).click();
      await page.getByRole("textbox", { name: /Preço da limpeza/ }).fill("1,50");
      await next(page, "Período e pagamento");
      await page.getByRole("radio", { name: /No dia da medição/ }).click();
      await next(page, "Estimativa e observações (opcional)");
      await next(page, "Conferir");
    },
  },
  {
    name: "partner",
    path: "/parceiros/novo",
    api: "/partners",
    company: owner.id,
    handlers: trading,
    data: { data: aPartner({ id: "p3", name: "Maria Souza" }) },
    submit: "Cadastrar parceiro",
    done: "Parceiro cadastrado.",
    link: /^Ver parceiros/,
    fill: async (page) => {
      await page.getByRole("textbox", { name: "Nome" }).fill("Maria Souza");
      await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill("11144477735");
      await page.getByRole("button", { name: "Adicionar telefone" }).click();
      await page.getByRole("textbox", { name: "Telefone" }).fill("14988887777");
      await page.getByRole("checkbox", { name: "Cliente" }).click();
    },
  },
];

for (const form of FORMS) {
  test.describe(`Sending a ${form.name} again after the answer was lost`, () => {
    test("says it was already saved and saves one", async ({ page }) => {
      const world = await openPage(page, form);
      await form.fill(page);
      await submitOf(page, form).click();
      await expectFocusedAlert(page, LOST);

      await submitOf(page, form).click();
      await expect(page.getByText(ALREADY_SAVED)).toBeVisible();
      await expect(page).not.toHaveURL(new RegExp(`${form.path}(\\?|$)`));
      expect(world.sent).toHaveLength(2);
      expect(world.saved.size).toBe(1);
    });

    test("asks before a second one when the page was reloaded", async ({ page }) => {
      const world = await openPage(page, form);
      await form.fill(page);
      await submitOf(page, form).click();
      await expectFocusedAlert(page, LOST);

      await page.reload();
      await waitForHydration(page);
      await form.fill(page);
      await submitOf(page, form).click();
      await expectFocusedAlert(page, ALREADY_SAVED);
      await expect(page.getByRole("link", { name: form.link })).toBeVisible();
      expect(world.saved.size).toBe(1);

      await page.getByRole("button", { name: "Registrar outro" }).click();
      await expect(page.getByText(form.done).first()).toBeVisible();
      expect(world.saved.size).toBe(2);
    });
  });
}

const bareRequest = quoting({ quotes: [] });
const buying: Handlers = {
  ...signedIn({ user: aUser({ id: BUYER_ID, name: "Ana Souza" }) }),
  "GET /procurement/settings": () => ({ status: 200, body: { data: { approval_required: false, version: 1 } } }),
  "GET /purchase-requests/store-names": () => ({ status: 200, body: { data: [] } }),
  "GET /purchase-requests/person-names": () => ({ status: 200, body: { data: [] } }),
  "GET /purchase-requests/*": () => ({ status: 200, body: { data: bareRequest } }),
};
const task = aTask({ id: "new-task", responsibles: [JOAO] });
const observation = anObservation({ situation: "ok", opened_task: null });
const working: Handlers = {
  ...signedIn({ user: aUser({ id: ME_ID, name: "Ana Souza" }) }),
  "GET /areas": () => ({ status: 200, body: pageOf([anArea()]) }),
  "GET /areas/*": () => ({ status: 200, body: { data: anArea() } }),
  "GET /sectors": () => ({ status: 200, body: pageOf([aSector()]) }),
  "GET /sectors/*": () => ({ status: 200, body: { data: aSector() } }),
  "GET /member-names": () => ({
    status: 200,
    body: pageOf([ANA, JOAO].map((person) => ({ user_id: person.user_id, name: person.name ?? "" }))),
  }),
  "GET /tasks/people": () => ({
    status: 200,
    body: { data: [ANA, JOAO].map((person) => ({ kind: "member", id: person.user_id, name: person.name, access: true })) },
  }),
  "GET /tasks/*": () => ({ status: 200, body: { data: task } }),
  "GET /tasks/*/files": () => ({ status: 200, body: { data: [] } }),
  "GET /tasks/*/steps": () => ({ status: 200, body: { data: [] } }),
  "GET /observations/*": () => ({ status: 200, body: { data: observation } }),
  "GET /daily-reports/*": (_request, [date]) => ({
    status: 200,
    body: { data: { date, inspected_by: [], areas: [], not_visited: [], routines: [] } },
  }),
};

const OFFICE: (Omit<Register, "done" | "link"> & { name: string; saved: (page: Page) => Promise<void> })[] = [
  {
    name: "purchase request",
    path: "/comercial/compras/pedidos/novo",
    api: "/purchase-requests",
    company: owner.id,
    handlers: buying,
    data: { data: aRequest() },
    submit: "Registrar pedido",
    fill: async (page) => {
      await page.getByRole("textbox", { name: "Item ou serviço" }).fill("Cimento CP-II 50 kg");
      await page.getByRole("textbox", { name: "Quantidade" }).fill("10");
      await choose(page, "Unidade", /^Saco/);
    },
    saved: (page) => expect(page).toHaveURL(/\/comercial\/compras\/pedidos\/request-12$/),
  },
  {
    name: "quote",
    path: "/comercial/compras/pedidos/request-12",
    api: "/purchase-requests/request-12/quotes",
    company: owner.id,
    handlers: buying,
    data: { data: quoting() },
    submit: "Salvar cotação",
    fill: async (page) => {
      await page.getByRole("button", { name: "Adicionar cotação" }).first().click();
      const dialog = page.getByRole("dialog", { name: "Adicionar cotação" });
      await dialog.getByRole("combobox", { name: "Loja" }).fill("Loja B");
      await page.keyboard.press("Tab");
      await dialog.getByRole("textbox", { name: /^Preço por unidade/ }).fill("41,00");
    },
    saved: (page) => expect(page.getByRole("dialog")).toHaveCount(0),
  },
  {
    name: "task",
    path: "/tarefas/nova",
    api: "/tasks",
    company: owner.id,
    handlers: working,
    data: { data: task },
    submit: "Registrar tarefa",
    fill: async (page) => {
      await page.getByRole("textbox", { name: "Tarefa" }).fill("Limpar a moega");
      await expect(page.getByRole("combobox", { name: "Área" })).toHaveText(/Silos e Armazenagem/);
      await page.getByRole("button", { name: "Continuar" }).click();
      await page.getByRole("combobox", { name: "Responsáveis" }).click();
      await page.getByRole("option", { name: "João Silva" }).click();
      await page.keyboard.press("Escape");
    },
    saved: (page) => expect(page).toHaveURL(/\/tarefas\/new-task$/),
  },
  {
    name: "observation",
    path: `/tarefas/observacoes/nova?setor=${SECTOR_ID}&situacao=ok`,
    api: "/observations",
    company: owner.id,
    handlers: working,
    data: { data: observation },
    submit: "Registrar observação",
    fill: async (page) => {
      await page.getByLabel("O que você viu ou fez").fill("Tudo em ordem");
      await page.getByRole("button", { name: "Continuar" }).click();
    },
    saved: (page) => expect(page).toHaveURL(new RegExp(`/tarefas/vistoria\\?setor=${SECTOR_ID}$`)),
  },
];

for (const form of OFFICE) {
  test(`a ${form.name} sent again after the answer was lost says it was already saved and saves one`, async ({ page }) => {
    const world = await openPage(page, form);
    await form.fill(page);
    await submitOf(page, form).click();
    await expectFocusedAlert(page, LOST);

    await submitOf(page, form).click();
    await expect(page.getByText(ALREADY_SAVED)).toBeVisible();
    await form.saved(page);
    expect(world.sent).toHaveLength(2);
    expect(world.saved.size).toBe(1);
  });
}

const CONFIRMED = [
  {
    name: "movement",
    form: movement,
    button: "Lançar assim",
    confirmation: { flag: /"confirm_negative_balance":true/, code: "negative_balance_unconfirmed" },
  },
  {
    name: "manual ticket",
    form: ticket,
    button: "Confirmar e registrar",
    confirmation: { flag: /"weight_confirmed":true/, code: "weight_confirmation_required" },
  },
];

for (const { name, form, button, confirmation } of CONFIRMED) {
  test(`a confirmed ${name} whose answer was lost goes again without asking twice`, async ({ page }) => {
    const world = await openPage(page, form, confirmation);
    await form.fill(page);
    await submitOf(page, form).click();
    await page.getByRole("button", { name: button }).click();
    await expect(page.getByRole("alertdialog")).toHaveCount(0);
    await expectFocusedAlert(page, LOST);
    await expect(page.getByRole("alert").filter({ hasText: LOST })).toBeFocused();

    await submitOf(page, form).click();
    await expect(page.getByText(ALREADY_SAVED)).toBeVisible();
    expect(world.sent).toHaveLength(3);
    expect(world.saved.size).toBe(1);
  });
}
