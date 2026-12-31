import { randomUUID } from "node:crypto";
import { readdirSync } from "node:fs";
import { join } from "node:path";

import { expect, test, type Browser, type Page } from "@playwright/test";

import { randomCpf, randomMobile } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { BACKEND_LOG } from "./support/real-backend";
import {
  api,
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
test.describe.configure({ retries: 0 });

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3100";
const headers = (world: World) => ({ Origin: ORIGIN, "X-Company-Id": world.companyId });

type Kind = "grain_merchant" | "farm";
type Ids = Partial<Record<string, string>>;

const APP = join(__dirname, "..", "src", "app");
const PAGES = readdirSync(APP, { recursive: true, encoding: "utf8" })
  .filter((file) => file.endsWith("page.tsx"))
  .map((file) => `/${file.split("/").slice(0, -1).filter((part) => !part.startsWith("(")).join("/")}`)
  .sort();

const EXCLUDED: Record<string, string> = {
  "/cameras/[id]": "no camera server in the job, so no camera can be made",
  "/cameras/[id]/configuracao": "no camera server in the job, so no camera can be made",
  "/entrar": "login",
  "/cadastro": "sign up",
  "/confirmar": "needs the state of a login or sign up",
  "/conectar-assistente": "opened by an assistant's link",
  "/assistente/aprovar": "opened by an assistant's link",
  "/funcionarios/[id]/ponto/[mes]/folha": "print sheet",
  "/comercial/contratos/servico/[id]/medicoes/[medicao]": "needs a statement of tickets stored for service",
  "/financeiro/contas-a-pagar/faturas/[id]": "needs a closed card bill",
  "/folha/[id]": "needs a payroll run typed line by line",
  "/formularios/emitidos/[id]": "needs a published template",
  "/formularios/modelos/[id]/emitir": "needs a published template",
  "/formularios/modelos/[id]/preencher": "needs a published template",
};

const ONLY: Record<Kind, RegExp> = {
  grain_merchant: new RegExp(
    "^/(balanca|estoque/residuo-da-limpeza|estoque/safras/saidas-antigas|financeiro/configuracoes|" +
      "financeiro/impostos-retidos|financeiro/posicao-de-socios|comercial/lousa|comercial/fechamentos-de-safra|" +
      "comercial/contratos-de-socios|comercial/contratos/servico|comercial/compras(?!/pedidos)|" +
      "parceiros/[^/]+/(posicao|impostos-retidos))(/|$)",
  ),
  farm: /^\/(lavoura|estoque\/saidas-na-cerealista)(\/|$)/,
};

const RECORDS: [string, string][] = [
  ["/auditoria/alteracoes/", "change"],
  ["/auditoria/requisicoes/", "request"],
  ["/balanca/balancas/", "scale"],
  ["/balanca/tickets/", "ticket"],
  ["/chaves-de-integracao/", "integrationKey"],
  ["/comercial/compras/pedidos/", "purchaseRequest"],
  ["/comercial/compras/", "purchase"],
  ["/comercial/contratos-de-socios/", "partnerContract"],
  ["/comercial/contratos/servico/", "serviceContract"],
  ["/comercial/contratos/", "contract"],
  ["/comercial/fechamentos-de-safra/", "closing"],
  ["/comercial/retiradas/", "withdrawal"],
  ["/comercial/vendas/", "sale"],
  ["/companhias/removidas/", "removedCompany"],
  ["/estoque/movimentos/", "movement"],
  ["/estoque/produtos/", "product"],
  ["/estoque/safras/", "harvest"],
  ["/financeiro/compras-de-insumos/", "inputPurchase"],
  ["/financeiro/contas-a-pagar/", "payable"],
  ["/financeiro/contas-a-receber/", "receivable"],
  ["/financeiro/contas/cartoes/", "card"],
  ["/financeiro/contas/", "account"],
  ["/financeiro/fechamento/", "account"],
  ["/financeiro/fretes/", "freight"],
  ["/financeiro/impostos-retidos/impostos/", "tax"],
  ["/financeiro/lancamentos/", "transaction"],
  ["/financeiro/pagamentos-a-funcionarios/", "payment"],
  ["/fiscal/importar/", "invoiceImport"],
  ["/fiscal/notas/", "note"],
  ["/fiscal/regras/", "taxRule"],
  ["/formularios/modelos/", "template"],
  ["/funcionarios/", "employee"],
  ["/lavoura/aplicacoes/", "application"],
  ["/lavoura/colheitas/", "harvestRecord"],
  ["/lavoura/plantios/", "planting"],
  ["/lavoura/talhoes/", "field"],
  ["/membros/", "member"],
  ["/painel/", "card_of_dashboard"],
  ["/parceiros/", "partner"],
  ["/tarefas/observacoes/", "observation"],
  ["/tarefas/setores/", "sector"],
  ["/tarefas/", "task"],
];

const PICTURED = new Set([
  "/balanca/tickets/recusados",
  "/balanca/tickets/[id]/desfazer",
  "/comercial/vendas/[id]/dividir",
  "/comercial/vendas/retiradas",
  "/estoque/residuo-da-limpeza",
  "/estoque/safras/saidas-antigas",
  "/estoque/saidas-na-cerealista",
  "/financeiro/encontros-de-contas",
  "/financeiro/pagamentos-a-funcionarios/salarios",
  "/financeiro/previsao",
  "/fiscal/notas/inutilizacoes",
  "/folha/conciliacao",
  "/folha/configuracoes/setores",
  "/folha/rateio",
  "/folha/relatorios/centros-de-custo",
  "/lavoura/maquinas",
  "/parceiros/[id]/posicao",
  "/financeiro/impostos-retidos",
]);

// A company without a fiscal profile, and an owner who isn't an employee, are answered 404.
const EXPECTED = [/ 404 \/fiscal-profile$/, / 404 \/employees\/me$/];

const REFUSED = "Esta área não existe para a sua companhia";
const NOT_FOUND_PAGE = 'heading "Página não encontrada"';

// Problems that are not defects, each with its reason.
const ACCEPTED: Record<string, RegExp[]> = {
  // The job's API has no camera server, so the cameras don't exist in it.
  "/cameras": [new RegExp(NOT_FOUND_PAGE)],
  "/cameras/nova": [new RegExp(NOT_FOUND_PAGE)],
  // The assistant is off in the job's API: the list of connections answers 404 and the page says it failed.
  "/assistentes": [/ 404 \/assistant-connections$/, /: error block: /],
  // A farm is refused by the form, after the contract was already asked for.
  "/comercial/contratos-de-socios/[id]/editar": [/ 404 \/partner-contracts\/[^/]+$/],
};

// Records that only some pages of their kind need.
const OWN_RECORD: Record<string, string> = {
  "/balanca/tickets/[id]/desfazer": "entryTicket",
  "/parceiros/[id]/posicao": "shareholder",
};

function note(issuer: string, recipient: string) {
  const day = dayInBrasilia(-1);
  const number = 4821;
  const serial = String(number).padStart(9, "0");
  const body = `41${day.slice(2, 4)}${day.slice(5, 7)}${issuer.padStart(14, "0")}55001${serial}1${serial.slice(1)}`;
  const sum = [...body].reverse().reduce((total, digit, index) => total + Number(digit) * ((index % 8) + 2), 0);
  const key = `${body}${11 - (sum % 11) >= 10 ? 0 : 11 - (sum % 11)}`;
  const tag = recipient.length === 11 ? "CPF" : "CNPJ";
  const xml = `<?xml version="1.0" encoding="UTF-8"?>
<nfeProc xmlns="http://www.portalfiscal.inf.br/nfe" versao="4.00"><NFe><infNFe Id="NFe${key}" versao="4.00">
<ide><cUF>41</cUF><mod>55</mod><serie>1</serie><nNF>${number}</nNF><dhEmi>${day}T10:30:00-03:00</dhEmi><tpNF>1</tpNF><tpAmb>1</tpAmb></ide>
<emit><CPF>${issuer}</CPF><xNome>Produtor E2E</xNome><enderEmit><xLgr>Rua A</xLgr><nro>10</nro><xBairro>Centro</xBairro><cMun>4106902</cMun><xMun>Curitiba</xMun><UF>PR</UF><CEP>80000000</CEP></enderEmit><IE>9087654321</IE></emit>
<dest><${tag}>${recipient}</${tag}><xNome>Cerealista Exemplo</xNome></dest>
<total><ICMSTot><vNF>24000.00</vNF></ICMSTot></total>
</infNFe></NFe></nfeProc>`;
  return { name: "nota-4821.xml", mimeType: "text/xml", buffer: Buffer.from(xml) };
}

async function company(page: Page, kind: Kind): Promise<World> {
  const world = await newWorld(page, kind === "farm" ? "voltafazenda" : "voltacerealista");
  if (kind === "grain_merchant") return world;
  const farm = await api<{ id: string }>(world, "post", "/companies", {
    name: "Fazenda E2E",
    document: randomCpf(),
    kind: "farm",
  });
  await page.addInitScript((id) => {
    window.localStorage.setItem("active_company_id", id);
    window.sessionStorage.setItem("active_company_id", id);
  }, farm.id);
  return { ...world, companyId: farm.id };
}

// A record that can't be created is one problem in the list, and the tour goes on.
async function records(world: World, browser: Browser, kind: Kind, problems: string[]): Promise<Ids> {
  const ids: Ids = {};
  const grainMerchant = kind === "grain_merchant";
  const made = async (name: string, run: () => Promise<string | undefined>) => {
    try {
      ids[name] = await run();
      if (!ids[name]) problems.push(`record ${name}: no id`);
    } catch (error) {
      problems.push(`record ${name}: ${String(error).split("\n").slice(0, 3).join(" ")}`);
    }
  };
  const create = async (path: string, data?: unknown) => (await api<{ id: string }>(world, "post", path, data)).id;
  const firstOf = async (path: string) => {
    let id: string | undefined;
    await expect
      .poll(async () => (id = (await api<{ id: string }[]>(world, "get", path))[0]?.id), { timeout: 30_000 })
      .toBeTruthy();
    return id;
  };

  const soy = await grain(world);
  ids.product = soy.productId;
  ids.harvest = soy.harvestId;
  const line = { product_id: soy.productId, harvest_id: soy.harvestId };
  const customer = (await newPartner(world, "Compradora E2E", "customer")).id;
  const supplier = (await newPartner(world, "Fornecedora E2E", "supplier")).id;
  const document = randomCpf();
  const producer = await create("/partners", {
    name: "Produtor E2E",
    document,
    phone: `+55${randomMobile()}`,
    types: ["producer"],
  });
  ids.partner = producer;
  const categories = await api<{ id: string; name: string }[]>(world, "get", "/categories?per_page=100");
  const category = (name: string) => categories.find((each) => each.name === name)?.id;

  await made("movement", () =>
    create("/movements", { kind: "entry", lines: [{ ...line, quantity: sacks(1000) }] }),
  );
  await made("paymentAccount", () => create(`/partners/${producer}/payment-accounts`, { method: "cash" }));
  await made("account", () =>
    create("/accounts", {
      kind: "bank",
      bank: { bank_code: "001", branch: "1", number: "10" },
      name: "Banco E2E",
      opening_balance: 1_000_000,
      opening_on: `${monthsAgo(2)}-01`,
    }),
  );
  await made("card", () =>
    create("/cards", {
      kind: "debit",
      name: "Cartão Exemplo",
      brand: "Bandeira Exemplo",
      last_digits: "0000",
      bank_account_id: ids.account,
    }),
  );
  const title = (of: "payable" | "receivable", partner_id: string, name: string) =>
    create("/titles", {
      kind: of,
      description: "Conta E2E",
      partner_id,
      category_id: category(name),
      installments: [{ due_on: dayInBrasilia(10), amount: 50_000 }],
    });
  await made("payable", () => title("payable", supplier, "Energia"));
  await made("receivable", () => title("receivable", customer, "Outras receitas"));
  await made("transaction", () =>
    create("/transactions", {
      account_id: ids.account,
      amount: 32_000,
      category_id: category("Energia"),
      description: "Luz E2E",
      direction: "out",
      occurred_on: dayInBrasilia(),
    }),
  );
  await made("inputPurchase", async () => {
    const diesel = await create("/products", {
      name: "Diesel E2E",
      category: "fuel",
      subcategory: "diesel_s10",
      unit: "liter",
    });
    return create("/input-purchases", {
      supplier_id: supplier,
      category_id: category("Energia"),
      purchased_on: dayInBrasilia(),
      items: [{ product_id: diesel, quantity: 1_000_000, cost: 600_000 }],
      installments: [{ due_on: dayInBrasilia(20), amount: 600_000 }],
    });
  });
  await made("employee", async () => {
    const partner = await newPartner(world, "Ajudante Inventado", "employee");
    return create("/employees", {
      partner_id: partner.id,
      kind: "registered",
      job_title: "Operador",
      admitted_on: `${monthsAgo(2)}-01`,
      salary: 300_000,
      salary_category_id: category("Salários"),
      previous_month_paid: false,
    });
  });
  await made("payment", () => firstOf("/employee-payments?per_page=1"));
  await made("purchaseRequest", () =>
    create("/purchase-requests", { item: "Luva E2E", quantity: "2", unit: "unit", requested_by: "Ana" }),
  );
  await made("contract", () =>
    create("/contracts", {
      kind: grainMerchant ? "purchase" : "sale",
      partner_id: grainMerchant ? producer : customer,
      ...line,
      quantity: sacks(100),
      pricing: "fixed",
      price_per_sack: 12_000,
      delivery_from: dayInBrasilia(1),
      delivery_until: dayInBrasilia(60),
      payment_modality: "term",
      payment_due_on: dayInBrasilia(70),
    }),
  );
  await made("integrationKey", async () => {
    const data = await api<{ id?: string; integration_key?: { id: string } }>(world, "post", "/integration-keys", {
      name: "Chave E2E",
      permissions: ["partner:read"],
    });
    return data.id ?? data.integration_key?.id;
  });
  await made("member", async () => {
    const member = await newMember(browser, world, ["partner:read"]);
    await member.page.context().close();
    return member.memberId;
  });
  await made("card_of_dashboard", async () => {
    const { version } = await api<{ version: number }>(world, "get", "/dashboard");
    const id = randomUUID();
    await api(world, "put", "/dashboard", {
      version,
      cards: [{ id, kind: "number", title: "Um E2E", width: 1, format: "auto", formula: { const: "1" } }],
    });
    return id;
  });
  await made("template", () => create("/printable-forms/templates", { kind: "document", name: "Modelo E2E" }));
  await made("invoiceImport", () => create("/invoice-imports"));
  await made("task", async () => {
    const area = await create("/areas", { name: "Área E2E" });
    await made("sector", () => create("/sectors", { area_id: area, name: "Setor E2E", frequency_days: 7 }));
    return create("/tasks", { title: "Tarefa E2E", area_id: area, responsible_ids: [world.userId] });
  });
  await made("observation", () => create("/observations", { sector_id: ids.sector, text: "Observação E2E", situation: "ok" }));
  await made("taxRule", async () => {
    const profile = await create("/tax-profiles", { name: "Atacadista E2E" });
    return create("/tax-rules", {
      name: "Venda E2E",
      operation: "sale",
      profile_id: profile,
      destination: "in_state",
      nature: "Venda de produção do estabelecimento",
      cfop: "5101",
      taxes: { icms: { cst: "41", origin: "0" }, pis: { cst: "07" }, cofins: { cst: "07" } },
    });
  });
  await made("removedCompany", async () => {
    const id = await create("/companies", { name: "Companhia Removida E2E", document: randomCpf(), kind });
    const removed = await world.request.delete(`${API_URL}/company`, {
      headers: { Origin: ORIGIN, "X-Company-Id": id },
    });
    expect(removed.ok(), await removed.text()).toBe(true);
    return id;
  });

  if (grainMerchant) {
    await made("scale", () => create("/scales", { name: "Balança E2E", responsible_user_id: world.userId }));
    await made("tax", () =>
      create("/withholding-taxes", {
        name: "Funrural",
        rate: "1.63",
        withheld_by_default: false,
        active: true,
        payee_id: supplier,
        due_day: 20,
      }),
    );
    await made("freight", async () => {
      const carrier = await newPartner(world, "Transportadora E2E", "carrier");
      return create("/freights", { terms: "cif", company_pays: false, carrier_id: carrier.id });
    });
    const posted = async (direction: "inbound" | "outbound", partners: Record<string, string>) => {
      const id = await create("/manual-tickets", {
        direction,
        product_id: soy.productId,
        own_stock: "customer" in partners,
        partners,
        gross_weight_kg: 30_000,
        tare_weight_kg: 10_000,
        second_weighing_at: new Date(Date.now() - 60_000).toISOString(),
        tractor_plate: "ABC1D23",
      });
      const ticket = () =>
        api<{ stock_status: string; manual?: { approval?: { status: string; version: number } | null } | null }>(
          world,
          "get",
          `/tickets/${id}`,
        );
      const { manual } = await ticket();
      if (manual?.approval?.status === "waiting") {
        await api(world, "post", `/manual-tickets/${id}/approve`, { version: manual.approval.version }, 200);
      }
      await expect.poll(async () => (await ticket()).stock_status, { timeout: 30_000 }).toBe("posted");
      return id;
    };
    await made("ticket", async () => {
      await create("/movements", { kind: "entry", lines: [{ ...line, owner_id: producer, quantity: sacks(1000) }] });
      const first = await posted("outbound", { customer });
      await posted("outbound", { producer });
      return first;
    });
    await made("entryTicket", () => posted("inbound", { producer }));
    await made("sale", () => firstOf("/sales?per_page=1"));
    await made("withdrawal", () => firstOf("/withdrawals?per_page=1"));
    await made("purchase", async () => {
      await api(world, "post", "/board-prices", { product_id: soy.productId, price_per_sack: 12_000 });
      return create("/purchases", {
        ...line,
        producer_id: producer,
        quantity: sacks(200),
        purchased_on: dayInBrasilia(),
        producer_note: "without_note",
        spot_price: {},
      });
    });
    await made("note", async () => {
      const companies = await api<{ id: string; document: string }[]>(world, "get", "/companies");
      const own = companies.find((each) => each.id === world.companyId)?.document.replace(/\D/g, "") ?? "";
      const response = await world.request.post(`${API_URL}/invoices`, {
        headers: headers(world),
        multipart: { operation: "purchase", operation_id: ids.purchase ?? "", xml: note(document, own) },
      });
      expect(response.status(), await response.text()).toBe(201);
      return ((await response.json()) as { data: { id: string } }).data.id;
    });
    await made("partnerContract", async () => {
      await api(world, "patch", "/finance/settings", { shareholder_ids: [customer] });
      ids.shareholder = customer;
      return create("/partner-contracts", {
        seller_id: customer,
        buyer_id: supplier,
        ...line,
        quantity: sacks(100),
        price_per_sack: 13_000,
        delivery_from: dayInBrasilia(1),
        delivery_until: dayInBrasilia(60),
      });
    });
    await made("serviceContract", () =>
      create("/service-contracts", {
        partner_id: producer,
        ...line,
        delivery_from: dayInBrasilia(1),
        delivery_until: dayInBrasilia(60),
        payment_modality: "term",
        payment_due_on: dayInBrasilia(70),
        lines: [{ service_type: "cleaning", pricing: "per_sack", price: 150 }],
      }),
    );
    await made("closing", async () => {
      const ended = await create("/harvests", {
        name: "Safra Encerrada E2E",
        crop: "soybean",
        starts_on: dayInBrasilia(-600),
        ends_on: dayInBrasilia(-400),
      });
      return create("/harvest-closings", { harvest_id: ended });
    });
  } else {
    await made("field", async () => {
      const property = await create("/properties", { name: "Sítio E2E" });
      return create("/fields", { name: "Talhão E2E", property_id: property, area_m2: 242_000 });
    });
    await made("planting", () =>
      create("/plantings", { field_id: ids.field, harvest_id: soy.harvestId, planted_area_m2: 242_000 }),
    );
    await made("application", async () => {
      const herbicide = await create("/products", {
        name: "Herbicida E2E",
        category: "agrochemical",
        subcategory: "herbicide",
        unit: "liter",
      });
      await create("/movements", {
        kind: "entry",
        lines: [{ product_id: herbicide, quantity: 100_000, cost: 500_000 }],
        occurred_at: new Date(Date.now() - 2 * 86_400_000).toISOString(),
      });
      return create("/field-applications", {
        planting_id: ids.planting,
        started_on: dayInBrasilia(-1),
        items: [{ product_id: herbicide, dose_per_area: 100, dose_area_unit: "hectare", quantity: 2_420 }],
      });
    });
    await made("harvestRecord", () =>
      create("/harvest-records", {
        planting_id: ids.planting,
        harvested_on: dayInBrasilia(),
        net_grams: 30_000_000,
        final_grams: 28_500_000,
      }),
    );
  }
  await made("change", () => firstOf("/change-records?per_page=1"));
  await made("request", () => firstOf("/request-records?per_page=1"));
  return ids;
}

function watch(page: Page) {
  const seen: string[] = [];
  page.on("pageerror", (error) => seen.push(`pageerror ${error.message}`));
  page.on("console", (message) => {
    // A failed request is judged by its status, below.
    if (message.type() === "error" && !message.text().startsWith("Failed to load resource")) {
      seen.push(`console ${message.text().slice(0, 300)}`);
    }
  });
  page.on("response", (response) => {
    const status = response.status();
    const fromApi = response.url().startsWith(API_URL);
    if (status < 500 && !(fromApi && (status === 403 || status === 404))) return;
    const line = `${response.request().method()} ${status} ${new URL(response.url()).pathname}`;
    if (!EXPECTED.some((expected) => expected.test(line))) seen.push(line);
  });
  return seen;
}

const WIDTHS = [1280, 390];

async function resize(page: Page, width: number): Promise<void> {
  await page.setViewportSize({ width, height: 844 });
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  // The phone's menu asks the server again when it mounts, and has no items until the answer.
  const bar = page.locator('[data-slot="bottom-bar"]').filter({ visible: true });
  if ((await bar.count()) > 0) {
    await expect(bar.getByRole("listitem"), "bottom menu without items").not.toHaveCount(0);
  }
}

function measure(page: Page, width: number): Promise<string[]> {
  return page.evaluate((width) => {
    const found: string[] = [];
    const shown = (element: Element) =>
      element.checkVisibility({ visibilityProperty: true }) && !element.closest('[aria-hidden="true"], .sr-only');
    for (const alert of document.querySelectorAll('[data-slot="alert"]')) {
      const text = alert.textContent?.trim() ?? "";
      const wide = alert.getBoundingClientRect().width;
      if (shown(alert) && text && wide < 160) {
        found.push(`at ${width} px, a notice ${Math.round(wide)} px wide: "${text.slice(0, 60)}"`);
      }
    }
    for (const input of document.querySelectorAll("input")) {
      if (!["text", "search", "tel", "email", "url", "number"].includes(input.type)) continue;
      if (!input.value || !shown(input) || getComputedStyle(input).textOverflow === "ellipsis") continue;
      if (input.scrollWidth > input.clientWidth) {
        const name = input.labels?.[0]?.textContent ?? input.getAttribute("aria-label") ?? input.name;
        found.push(`at ${width} px, the field "${name}" cuts "${input.value}"`);
      }
    }
    const root = document.documentElement;
    if (width === 390 && root.scrollWidth > root.clientWidth) {
      found.push(`at 390 px, the page is ${root.scrollWidth} px wide`);
    }
    return found;
  }, width);
}

async function visit(page: Page, seen: string[], route: string, path: string, refused: boolean): Promise<string[]> {
  const found: string[] = [];
  seen.length = 0;
  try {
    await page.goto(path, { timeout: 20_000 });
    await waitForHydration(page);
    const heading = page.getByRole("heading", { level: 1 }).first();
    await heading.waitFor({ timeout: 15_000 });
    // A page that keeps asking the server never goes idle.
    await page.waitForLoadState("networkidle", { timeout: 5_000 }).catch(() => undefined);
    // A page that redirects stays hidden in the document, with its skeleton.
    await expect(page.locator('main [aria-busy="true"]').filter({ visible: true }), "still loading").toHaveCount(0);
    const title = (await heading.innerText()).trim();
    if (refused && title !== REFUSED) found.push(`expected the refusal of the company's kind, got "${title}"`);
    if (!refused && (title === REFUSED || /não encontrad|Não foi possível|Sem permissão/i.test(title))) {
      found.push(`heading "${title}"`);
    }
    const failed = page.getByText(/Não foi possível carregar/).filter({ visible: true });
    const retry = page.getByRole("button", { name: "Tentar de novo" });
    if ((await failed.count()) + (await retry.count()) > 0) {
      found.push(`error block: ${(await page.getByRole("main").innerText()).replace(/\s+/g, " ").slice(0, 200)}`);
    }
    const size = page.viewportSize()!;
    const layout: string[] = [];
    for (const width of WIDTHS) {
      await resize(page, width);
      layout.push(...(await measure(page, width)));
    }
    found.push(...layout);
    if ((PICTURED.has(route) && !refused) || layout.length > 0) {
      const name = `volta-${route.slice(1).replace(/\//g, "-").replace(/[[\]]/g, "")}`;
      for (const width of WIDTHS) {
        await resize(page, width);
        await picture(page, `${name}-${width}`);
      }
    }
    await page.setViewportSize(size);
  } catch (error) {
    found.push(String(error).split("\n").slice(0, 3).join(" "));
  }
  return [...found, ...seen]
    .map((problem) => `${path}: ${problem}`)
    .filter((problem) => !ACCEPTED[route]?.some((accepted) => accepted.test(problem)));
}

for (const kind of ["grain_merchant", "farm"] as const) {
  const other: Kind = kind === "farm" ? "grain_merchant" : "farm";
  const fixed = PAGES.filter((route) => !route.includes("[") && !(route in EXCLUDED));

  for (const half of [0, 1]) {
    test(`every fixed page opens for a ${kind}, half ${half + 1}`, async ({ page }) => {
      test.setTimeout(900_000);
      await company(page, kind);
      const seen = watch(page);
      const problems: string[] = [];
      for (const route of fixed.filter((_, index) => index % 2 === half)) {
        problems.push(...(await visit(page, seen, route, route, ONLY[other].test(route))));
      }
      expect(problems).toEqual([]);
    });
  }

  test(`every record page opens for a ${kind}`, async ({ page, browser }) => {
    test.setTimeout(900_000);
    const world = await company(page, kind);
    const problems: string[] = [];
    const ids = await records(world, browser, kind, problems);
    const seen = watch(page);
    for (const route of PAGES.filter((each) => each.includes("[") && !(each in EXCLUDED))) {
      const refused = ONLY[other].test(route);
      const record = OWN_RECORD[route] ?? RECORDS.find(([prefix]) => route.startsWith(prefix))?.[1];
      if (!refused && !record) problems.push(`${route}: a new page with no record in this tour`);
      const id = refused ? randomUUID() : ids[record ?? ""];
      if (!id) continue;
      const path = route
        .replace("[mes]", monthsAgo(1))
        .replace("[conta]", id)
        .replace("[accountId]", ids.paymentAccount ?? randomUUID())
        .replace("[card_id]", id)
        .replace("[id]", id);
      problems.push(...(await visit(page, seen, route, path, refused)));
    }
    expect(problems).toEqual([]);
  });
}
