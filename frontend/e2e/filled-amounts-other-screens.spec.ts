import { expect, test, type Locator, type Page, type Request } from "@playwright/test";

import { PARTNER_ID as SHAREHOLDER_ID, aGrainLine, aPosition } from "@/features/finance/test/shareholder";
import {
  ACCOUNT_ID,
  CARRIER_ID,
  EXPENSE_ID,
  SALE_CONTRACT_ID,
  aCategory,
  aFreight,
  aTicket as aFreightTicket,
  aTitle,
  anAccount,
  anInstallment,
} from "@/features/finance/test/factories";
import { anEmployee } from "@/features/staff/test/factories";
import { aTicket, aTicketDiscount } from "@/features/weighing/test/factories";
import { aPartner, pageOf } from "@/test/factories";

import { PLANTING_ID, farmOwner, farming, planting } from "./farming-mock";
import { brokerageHandlers } from "./finance-brokerage-world";
import { SHORT, TITLE_ID, id, open, today, worldOf } from "./finance-commerce-world";
import { BASE, CONTRACT_ID, serviceHandlers, serviceState } from "./finance-service-contracts-world";
import { FUNRURAL_ID, openWithholdings } from "./finance-withholdings-world";
import { RUN_ID, aChargeProfile, aDraftEmployee, aRubric, aRunData, json, openPayroll } from "./payroll-world";
import { chooseFirstOption } from "./support/combobox";
import { waitForHydration } from "./support/hydration";
import { mockApi, owner, signedIn, storeActiveCompany, type Handlers, type Reply } from "./support/mock-api";
import { answerNote } from "./support/producer-note";
import { openAs, weighing } from "./weighing-mock";

const POINTERS = [
  { name: "click", hasTouch: false, press: (field: Locator) => field.click() },
  { name: "click before the text", hasTouch: false, press: (field: Locator) => field.click({ position: { x: 4, y: 12 } }) },
  { name: "tap", hasTouch: true, press: (field: Locator) => field.tap() },
];

type Keep = (request: Request) => Reply;
type FieldCase = {
  title: string;
  label: string | RegExp;
  filled: string;
  typed: string;
  shown?: string;
  start: (page: Page, keep: Keep) => Promise<unknown>;
  save: (page: Page) => Promise<unknown>;
  sent: string;
  inDialog?: boolean;
};

const world = worldOf(SHORT);

async function enter(page: Page, path: string, handlers: Handlers, companyId = owner.id) {
  await storeActiveCompany(page, companyId);
  await mockApi(page, handlers);
  await page.goto(path);
  await waitForHydration(page);
}

const save = (name: string | RegExp) => (page: Page) => page.getByRole("button", { name, exact: true }).first().click();

const FIXED = { method: "fixed" as const, rate: 540_000, measure: null, value: 540_000, due_on: "2026-11-20" };
const openFreight = (freight: ReturnType<typeof aFreight>) => (page: Page, keep: Keep) =>
  enter(page, `/financeiro/fretes/${freight.id}`, {
    ...signedIn(),
    "GET /freights/*": () => ({ status: 200, body: { data: freight } }),
    "GET /partners": () => ({ status: 200, body: pageOf([aPartner({ id: CARRIER_ID, types: ["carrier"] })]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: aPartner({ id: CARRIER_ID, types: ["carrier"] }) } }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory()]) }),
    "GET /categories/*": () => ({ status: 200, body: { data: aCategory() } }),
    "GET /tickets": () => ({ status: 200, body: pageOf([]) }),
    "GET /tickets/*": () => ({ status: 200, body: { data: aFreightTicket() } }),
    "PATCH /freights/*": keep,
  });
const openService = (page: Page, keep: Keep) =>
  open(page, `${BASE}/${CONTRACT_ID}/editar`, SHORT, { ...serviceHandlers(serviceState()), "PATCH /service-contracts/*": keep });

const ticket = aTicket({
  id: "f4",
  scale_code: "247",
  stock_status: "reverted",
  stock_movement_id: null,
  gross_weight_kg: 32_500,
  tare_weight_kg: 900,
  net_weight_kg: 31_600,
  discount_weight_kg: "50",
  final_weight_kg: "31550",
  discounts: [aTicketDiscount({ discount_percentage: "2.5", measured_value: "18", weight_kg: "50" })],
});
const openTicket = (page: Page, keep: Keep) =>
  openAs(page, "/balanca/tickets/f4/corrigir", weighing({
    "GET /tickets/*": () => ({ status: 200, body: { data: ticket } }),
    "PATCH /tickets/*": keep,
  }));
async function saveTicket(page: Page) {
  await page.getByRole("textbox", { name: "Motivo da correção" }).fill("Conferência do peso");
  await page.getByRole("button", { name: /^Salvar (correção|e relançar)$/ }).first().click();
}

const RUN = aRunData({ id: RUN_ID });
const openRun = (page: Page, keep: Keep) =>
  openPayroll(page, `/folha/nova?corrigir=${RUN_ID}`, {
    handlers: {
      "GET /payroll/rubrics": () =>
        json({ data: RUN.employees[0]?.lines.map((line, index) => aRubric({ id: line.rubric_id, code: `${index}`, nature: line.nature })) }),
      "GET /payroll/runs/draft-defaults": () => json({ data: [] }),
      "GET /payroll/runs/*": () => json({ data: RUN, versions: [], documents: [] }),
      "POST /payroll/runs/*/versions": keep,
    },
  });
async function saveRun(page: Page) {
  await page.getByLabel("Motivo da correção").fill("Ajuste do contador");
  await page.getByRole("button", { name: "Registrar correção" }).click();
}

const openNewRun = (page: Page, keep: Keep) =>
  openPayroll(page, "/folha/nova?competencia=2026-10", {
    handlers: {
      "GET /payroll/rubrics": () => json({ data: [aRubric({ code: "878", description: "Dias normais" })] }),
      "GET /payroll/runs/draft-defaults": () => json({ data: [aDraftEmployee()] }),
      "POST /payroll/runs": keep,
    },
  });
async function saveNewRun(page: Page) {
  const totals = page.getByRole("group", { name: "Totais do contador" }).getByRole("textbox");
  await totals.nth(0).fill("3.268,75");
  await totals.nth(1).fill("340,00");
  await totals.nth(2).fill("2.928,75");
  await page.getByRole("combobox", { name: "Rubrica 1" }).first().click();
  await page.getByRole("option", { name: /Dias normais/ }).click();
  await page.getByLabel("Valor 1").first().fill("3.268,75");
  await page.getByRole("button", { name: "Registrar folha" }).click();
  await expect(page.getByRole("textbox", { name: "Base INSS" })).toBeVisible();
  for (const base of await page.getByRole("textbox", { name: /^(Base|Valor FGTS)/ }).all()) await base.fill("100,00");
  await page.getByRole("button", { name: "Registrar folha" }).click();
}

const openProfile = (page: Page, keep: Keep) =>
  openPayroll(page, "/folha/configuracoes", {
    handlers: {
      "GET /payroll/charge-profiles": () => json({ data: [aChargeProfile({ rat_rate: 300 })] }),
      "PATCH /payroll/charge-profiles/*": keep,
      "POST /payroll/charge-profiles": keep,
    },
  }).then(() => page.getByRole("button", { name: /^Editar/ }).first().click());

const receivable = aTitle({
  id: TITLE_ID,
  kind: "receivable",
  amount: 124_000,
  open_amount: 124_000,
  can_not_charge: true,
  installments: [anInstallment({ amount: 124_000, open: 124_000 })],
});
const employee = anEmployee({ salary: 250_000, salary_due_rule: "fifth_business_day", salary_category_id: EXPENSE_ID, salary_category_name: "Salários" });
const debt = {
  owner_id: id(71),
  owner_name: "Produtor A",
  owner_is_shareholder: false,
  product_id: id(72),
  product_name: "Milho",
  category: "grain",
  unit: "kilogram",
  is_residue: false,
  harvest_id: id(73),
  harvest_name: "Milho 2025/26",
  open_quantity: 18_000_000,
  status: "open",
  actions: { charge: true, offset: true, waive: true },
  offset_sources: [],
};

const CASES: FieldCase[] = [
  {
    title: "the informed value of a frete",
    label: /^Valor informado pela transportadora/,
    filled: "3.200,00",
    typed: "75,50",
    start: openFreight(aFreight({ terms: "fob", company_pays: false, payment: null, informed_value: 320_000, title_id: null, title_has_settlements: null })),
    save: save("Salvar"),
    sent: '"informed_value":7550',
  },
  { title: "the value per tonelada of a frete", label: "Valor por tonelada", filled: "", typed: "75,50", start: openFreight(aFreight()), save: save("Salvar"), sent: '"rate":7550' },
  { title: "the toneladas of a frete", label: "Toneladas", filled: "", typed: "7,5", start: openFreight(aFreight()), save: save("Salvar"), sent: '"measure":"7.5"' },
  { title: "the fixed value of a frete", label: "Valor do frete", filled: "5.400,00", typed: "75,50", start: openFreight(aFreight({ payment: FIXED })), save: save("Salvar"), sent: '"rate":7550' },
  { title: "a line's price of a service contract", label: /^Preço.*limpeza/i, filled: "", typed: "7,55", start: openService, save: save("Salvar alterações"), sent: '"price":755' },
  { title: "the estimated quantity of a service contract", label: "Quantidade estimada", filled: "", typed: "75,5", start: openService, save: save("Salvar alterações"), sent: '"estimated_quantity":4530000' },
  { title: "the peso bruto of a ticket", label: "Peso bruto", filled: "32500", typed: "31000", start: openTicket, save: saveTicket, sent: '"gross_weight_kg":31000' },
  { title: "the tara of a ticket", label: "Tara", filled: "900", typed: "1200", start: openTicket, save: saveTicket, sent: '"tare_weight_kg":1200' },
  { title: "the peso descontado of a ticket", label: "Peso descontado", filled: "50", typed: "20,5", start: openTicket, save: saveTicket, sent: '"weight_kg":"20.5"' },
  { title: "the salário base of a folha", label: /^Salário base/, filled: "3.100,00", typed: "755,00", start: openRun, save: saveRun, sent: '"base_salary":75500' },
  { title: "the salário base of a new folha, from the last monthly one", label: /^Salário base/, filled: "3.100,00", typed: "755,00", start: openNewRun, save: saveNewRun, sent: '"base_salary":75500' },
  { title: "the horas of a folha", label: /^Horas/, filled: "220,00", typed: "75,5", start: openRun, save: saveRun, sent: '"monthly_hours":7550' },
  { title: "a verba of a folha", label: "Valor 1", filled: "3.100,00", typed: "755,00", start: openRun, save: saveRun, sent: '"amount":75500' },
  { title: "the referência of a folha", label: "Referência 1", filled: "30", typed: "75,5", start: openRun, save: saveRun, sent: '"reference":7550' },
  { title: "the total of a folha", label: "Proventos", filled: "3.268,75", typed: "755,00", start: openRun, save: saveRun, sent: '"earnings":75500' },
  { title: "the RAT of the encargos", label: /RAT/, filled: "3,00", typed: "7,55", start: openProfile, save: (page) => page.getByRole("dialog").getByRole("button", { name: /^Salvar/ }).click(), sent: '"rat_rate":755', inDialog: true },
  { title: "the FGTS of the encargos", label: /FGTS/, filled: "8,00", typed: "7,55", start: openProfile, save: (page) => page.getByRole("dialog").getByRole("button", { name: /^Salvar/ }).click(), sent: '"fgts_rate":755', inDialog: true },
  {
    title: "the comissão of a contract",
    label: /Comissão por saca/,
    filled: "0,10",
    typed: "7,55",
    start: (page, keep) => open(page, `/comercial/contratos/${SALE_CONTRACT_ID}/editar`, SHORT, (current) => ({ ...brokerageHandlers(current), "PATCH /contracts/*": keep })),
    save: async (page) => {
      await save("Salvar")(page);
      const question = page.getByRole("alertdialog", { name: "A nova comissão vale para quais cargas?" });
      await question.getByRole("radio", { name: "Só para as cargas com data a partir de hoje" }).click();
      await question.getByRole("button", { name: "Continuar" }).click();
    },
    sent: ":755",
  },
  {
    title: "a sócio's reference price",
    label: "Preço de referência",
    filled: "",
    typed: "7,55",
    inDialog: true,
    start: async (page, keep) => {
      await enter(page, `/financeiro/posicao-de-socios/${SHAREHOLDER_ID}`, {
        ...signedIn(),
        "GET /shareholder-positions/*": () => ({ status: 200, body: { data: aPosition() } }),
        "GET /titles": () => ({ status: 200, body: pageOf([]) }),
        "POST /shareholder-reference-prices": keep,
      });
      await page.getByRole("button", { name: new RegExp(`preço de referência do ${aGrainLine().product_name}`, "i") }).first().click();
    },
    save: (page) => page.getByRole("dialog").getByRole("button", { name: /^Salvar/ }).click(),
    sent: '"price_per_sack":755',
  },
  {
    title: "an employee's salário",
    label: "Salário mensal",
    filled: "2.500,00",
    typed: "755,00",
    start: (page, keep) =>
      enter(page, `/funcionarios/${employee.id}/editar`, {
        ...signedIn(),
        "GET /employees/*": () => ({ status: 200, body: { data: employee } }),
        "GET /employees/*/salary-launches": () => ({ status: 200, body: pageOf([]) }),
        "GET /employees/salary-preview": () => ({ status: 200, body: { data: { today: "2026-11-05", months: [] } } }),
        "GET /categories": () => ({ status: 200, body: pageOf([aCategory({ name: "Salários" })]) }),
        "GET /partners": () => ({ status: 200, body: pageOf([]) }),
        "GET /partners/*": () => ({ status: 200, body: { data: aPartner() } }),
        "PATCH /employees/*": keep,
      }),
    save: save("Salvar"),
    sent: '"salary":75500',
  },
  {
    title: "the saldo inicial of a conta",
    label: "Saldo inicial",
    filled: "",
    typed: "755,00",
    start: (page, keep) =>
      open(page, `/financeiro/contas/${ACCOUNT_ID}`, SHORT, {
        "GET /accounts/*": () => ({ status: 200, body: { data: anAccount({ opening_balance: 123_400 }) } }),
        "PATCH /accounts/*": keep,
      }),
    save: async (page) => {
      await save("Salvar")(page);
      const confirm = page.getByRole("alertdialog");
      await confirm.getByRole("button").last().click();
    },
    sent: '"opening_balance":75500',
  },
  {
    title: "the percentual of an imposto retido",
    label: "Percentual",
    filled: "1,63",
    typed: "7,55",
    start: (page, keep) => openWithholdings(page, `/financeiro/impostos-retidos/impostos/${FUNRURAL_ID}`, { "PATCH /withholding-taxes/*": keep }),
    save: async (page) => {
      await page.getByRole("textbox", { name: "Por que o percentual mudou?" }).fill("Nova lei do Funrural");
      await save("Salvar")(page);
    },
    sent: '"rate":"7.55"',
  },
  {
    title: "a partial amount not to charge",
    label: /^Valor/,
    filled: "1.240,00",
    typed: "500,00",
    inDialog: true,
    start: async (page, keep) => {
      await open(page, `/financeiro/contas-a-receber/${TITLE_ID}`, SHORT, {
        "GET /titles/*": () => ({ status: 200, body: { data: receivable } }),
        "POST /titles/*/not-charged/preview": keep,
      });
      await page.getByRole("button", { name: /Mais ações|Ações/ }).first().click();
      await page.getByRole("menuitem", { name: /Não cobrar/ }).click();
    },
    save: async (page) => {
      const dialog = page.getByRole("dialog");
      await dialog.getByRole("textbox", { name: /^Data/ }).fill(today().split("-").reverse().join("/"));
      await dialog.getByRole("textbox", { name: /Motivo/ }).fill("Acerto combinado");
      await dialog.getByRole("button", { name: "Conferir" }).click();
    },
    sent: '"amount":50000',
  },
  {
    title: "a partial fixação",
    label: "Quantidade fixada",
    filled: "",
    typed: "75,5",
    inDialog: true,
    start: async (page, keep) => {
      await open(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, SHORT, { "POST /fixations": keep });
      await page.getByRole("button", { name: "Registrar fixação" }).first().click();
    },
    save: async (page) => {
      const dialog = page.getByRole("dialog");
      await dialog.getByRole("textbox", { name: /Preço por saca/ }).fill("120,00");
      await dialog.getByRole("button", { name: /Registrar/ }).last().click();
    },
    sent: '"quantity":4530000',
  },
  {
    title: "a partial quantity of a grain debt",
    label: "Quantidade a cobrar",
    filled: "300,00",
    typed: "75,5",
    inDialog: true,
    start: async (page, keep) => {
      await open(page, "/estoque/dividas-de-grao", SHORT, {
        "GET /grain-debts": () => ({ status: 200, body: pageOf([debt]) }),
        "GET /grain-debts/summary": () => ({ status: 200, body: { data: [] } }),
        "GET /grain-debts/history": () => ({ status: 200, body: pageOf([]) }),
        "GET /board-prices": () => ({ status: 200, body: pageOf([{ ...world.boardPrices[0], product_id: debt.product_id }]) }),
        "POST /grain-debts/charge": keep,
      });
      await page.getByRole("button", { name: /^Cobrar: Produtor A/ }).first().click();
      await page.getByRole("dialog").getByRole("textbox", { name: "Preço por saca" }).fill("60,00");
    },
    save: async (page) => {
      const dialog = page.getByRole("dialog");
      await dialog.getByRole("button", { name: "Conferir" }).click();
      await dialog.getByRole("button", { name: "Cobrar", exact: true }).click();
    },
    sent: '"quantity":4530000',
  },
  {
    title: "part of a purchase's quantity after Usar tudo",
    label: "Quantidade",
    filled: "",
    typed: "75,5",
    start: async (page, keep) => {
      await open(page, "/comercial/compras/nova", SHORT, { "POST /purchases": keep });
      await chooseFirstOption(page, page.getByRole("combobox", { name: "Produtor" }));
      await chooseFirstOption(page, page.getByRole("combobox", { name: "Produto", exact: true }));
      await expect(page.getByRole("combobox", { name: "Safra" })).not.toContainText("Selecione");
      await answerNote(page);
      await page.getByRole("button", { name: "Usar tudo" }).click();
    },
    save: save("Registrar compra"),
    sent: '"quantity":4530000',
  },
  {
    title: "the area of a plantio",
    label: /^Área/,
    filled: "100",
    typed: "75,5",
    inDialog: true,
    start: async (page, keep) => {
      await enter(page, `/lavoura/plantios/${PLANTING_ID}`, farming({ "PATCH /plantings/*": keep }), farmOwner.id);
      await page.getByRole("button", { name: /^(Mais ações|Ações)/ }).first().click();
      await page.getByRole("menuitem", { name: "Editar plantio" }).click();
    },
    save: (page) => page.getByRole("dialog").getByRole("button", { name: /^Salvar/ }).click(),
    sent: `"planted_area_m2":${(planting.planted_area_m2 / 100) * 75.5}`,
  },
];

for (const { name, hasTouch, press } of POINTERS) {
  test.describe(`A filled field, after a ${name}`, () => {
    test.use({ hasTouch });

    for (const { title, label, filled, typed, shown = typed, start, save: submit, sent, inDialog } of CASES) {
      test(`${title} is replaced by what is typed`, async ({ page }) => {
        let body = "";
        await start(page, (request) => {
          body = JSON.stringify(request.postDataJSON());
          return { status: 500, body: {} };
        });
        const root = inDialog ? page.getByRole("dialog") : page;
        const field = root.getByRole("textbox", { name: label }).first();
        await expect(field).toHaveValue(filled || /[1-9]/);
        await press(field);
        await page.keyboard.type(typed);
        await expect(field).toHaveValue(shown);
        await submit(page);
        await expect.poll(() => body).toContain(sent);
      });
    }
  });
}

test("what is being typed stays when the window loses the focus and gets it back", async ({ page }) => {
  await openFreight(aFreight({ payment: FIXED }))(page, () => ({ status: 500, body: {} }));
  const field = page.getByRole("textbox", { name: "Valor do frete" });
  await field.click();
  await page.keyboard.type("75");
  await field.evaluate((input) => {
    input.dispatchEvent(new FocusEvent("blur"));
    input.dispatchEvent(new FocusEvent("focusout", { bubbles: true }));
    input.dispatchEvent(new FocusEvent("focus"));
    input.dispatchEvent(new FocusEvent("focusin", { bubbles: true }));
  });
  await page.keyboard.type("50");
  await expect(field).toHaveValue("75,50");
});
