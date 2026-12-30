import { expect, test, type Locator, type Page, type Request } from "@playwright/test";

import { CREDIT_CARDS_OFFERED } from "@/features/finance/lib/credit-cards";
import { PARTNER_CONTRACT_ID, aLoad, aPartnerContract } from "@/features/finance/partner-contracts/test/factories";
import { aServiceContract, aShortfallCharge } from "@/features/finance/service-contracts/test/factories";
import { aCardPayment } from "@/features/finance/shared-accounts/test/card-payment";
import { aPosition } from "@/features/finance/test/shareholder";
import {
  ACCOUNT_ID,
  CARD_BILL_ID,
  CARD_ID,
  CASH_ID,
  EXPENSE_ID,
  SALE_CONTRACT_ID,
  aCard,
  aCardBill,
  aCardBillLine,
  aCashBox,
  aCategory,
  aCreditCard,
  aSettlement,
  aTitle,
  accountPageOf,
  anAccount,
  anInstallment,
} from "@/features/finance/test/factories";
import { anEmployee } from "@/features/staff/test/factories";
import { aPartner } from "@/test/factories";
import { documentsOf } from "@/test/finance-documents/factories";

import { SHORT, TITLE_ID, daysFromToday, id, open, pageOf, worldOf } from "./finance-commerce-world";
import { BASE, CONTRACT_ID, serviceHandlers, serviceState } from "./finance-service-contracts-world";
import { RUN_ID, aChargeProfile, aRubric, aRunData, json, openPayroll } from "./payroll-world";
import { chooseFirstOption } from "./support/combobox";
import { waitForHydration } from "./support/hydration";
import { mockApi, owner, signedIn, storeActiveCompany, type Handlers, type Reply } from "./support/mock-api";

type Keep = (request: Request) => Reply;
type Form = {
  title: string;
  cards?: boolean;
  room?: boolean;
  start: (page: Page, keep: Keep) => Promise<unknown>;
  opens: (page: Page) => Locator;
  saves: (page: Page) => Locator;
  confirms?: (page: Page) => Promise<unknown>;
};

const ok = (rows: unknown[]) => () => ({ status: 200, body: pageOf(rows) });
const one = (data: unknown) => () => ({ status: 200, body: { data } });
const dialogOf = (page: Page) => page.locator("[data-slot=dialog-content]");
const calendarOf = (root: Locator) => root.getByRole("button", { name: "Abrir calendário" }).first();
const sendsIn = (root: Locator) => root.locator("button[type=submit]").last();

const bank = anAccount({ id: ACCOUNT_ID, name: "Sicredi Principal", opening_on: "2026-01-01" });
const cash = aCashBox({ id: CASH_ID, name: "Caixa da balança" });
const card = aCreditCard();
const cardAccount = aCard({ id: CARD_ID, name: "Conta do cartão", has_bills: true, balance: -150_000 });
const label = { id: id(81), name: "Cartão Pessoa Exemplo", version: 1, created_at: "2026-01-01T12:00:00Z" };
const world = worldOf(SHORT);
const title = aTitle({ id: TITLE_ID, installments: [anInstallment()] });
const sharedPayment = aCardPayment();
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
};
const RUN = aRunData({ id: RUN_ID });
const employee = anEmployee({
  salary: 250_000,
  salary_due_rule: "fifth_business_day",
  salary_category_id: EXPENSE_ID,
  salary_category_name: "Salários",
});

const money: Handlers = {
  "GET /accounts": () => ({ status: 200, body: accountPageOf([bank, cash]) }),
  "GET /accounts/*": one(bank),
  "GET /categories": ok([aCategory()]),
  "GET /categories/*": one(aCategory()),
  "GET /offered-accounts": ok([]),
  "GET /cards": ok([]),
  "GET /documents": ok([]),
  "GET /titles/*": one(title),
  "GET /titles/*/documents": one(documentsOf({ own: [], settlements: [] })),
};
const withCards: Handlers = {
  ...money,
  "GET /accounts": () => ({ status: 200, body: accountPageOf([bank, cardAccount]) }),
  "GET /card-labels": ok([label]),
  "GET /cards": ok([card]),
  "GET /cards/*": one(card),
  "GET /cards/*/bills": ok([aCardBill()]),
};

async function enter(page: Page, path: string, handlers: Handlers) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, { ...signedIn(), ...handlers });
  await page.goto(path);
  await waitForHydration(page);
}

const choose = (page: Page, name: string | RegExp, root: Locator = page.locator("main")) =>
  chooseFirstOption(page, root.getByRole("combobox", { name }));

const FORMS: Form[] = [
  {
    title: "a transfer between accounts",
    start: async (page, keep) => {
      await open(page, "/financeiro/lancamentos/novo?tipo=transferencia", SHORT, { ...money, "POST /accounts/*/transfer": keep });
      const main = page.locator("main");
      await main.getByRole("combobox", { name: "Sai da conta" }).click();
      await page.getByRole("option", { name: /Sicredi Principal/ }).click();
      await main.getByRole("combobox", { name: "Entra na conta" }).click();
      await page.getByRole("option", { name: /Caixa da balança/ }).click();
      await main.getByRole("textbox", { name: /^Valor/ }).fill("90,00");
    },
    opens: (page) => page.locator("main").getByRole("combobox", { name: "Entra na conta" }),
    saves: (page) => sendsIn(page.locator("main")),
  },
  {
    title: "a payment registered by hand",
    start: async (page, keep) => {
      await open(page, "/financeiro/lancamentos/novo?tipo=saida", SHORT, { ...money, "POST /transactions": keep });
      const main = page.locator("main");
      await main.getByRole("combobox", { name: /Pagar com|Conta/ }).first().click();
      await page.getByRole("option", { name: /Sicredi Principal/ }).click();
      await main.getByRole("textbox", { name: "Valor" }).fill("90,00");
      await main.getByRole("textbox", { name: "Descrição" }).fill("Peça");
      await choose(page, "Categoria");
    },
    opens: (page) => page.locator("main").getByRole("combobox", { name: /Pagar com|Conta/ }).first(),
    saves: (page) => sendsIn(page.locator("main")),
  },
  {
    title: "the price of a purchase",
    room: true,
    start: async (page, keep) => {
      const purchase = world.pendingPurchase;
      await open(page, `/comercial/compras/${purchase.id}`, SHORT, { "GET /purchases/*": one(purchase), "PATCH /purchases/*": keep });
      await page.getByRole("status").getByRole("button", { name: "Definir preço" }).click();
      const dialog = dialogOf(page);
      await dialog.getByRole("radio", { name: /contrato/i }).click();
      await choose(page, /Contrato/, dialog);
    },
    opens: (page) => dialogOf(page).getByRole("combobox", { name: /Contrato/ }),
    saves: (page) => sendsIn(dialogOf(page)),
  },
  {
    title: "a fixação",
    start: async (page, keep) => {
      await open(page, `/comercial/contratos/${SALE_CONTRACT_ID}`, SHORT, { "POST /fixations": keep });
      await page.getByRole("button", { name: "Registrar fixação" }).first().click();
      const dialog = dialogOf(page);
      await dialog.getByRole("textbox", { name: /^Quantidade fixada/ }).fill("75,5");
      await dialog.getByRole("textbox", { name: /Preço por saca/ }).fill("120,00");
    },
    opens: (page) => calendarOf(dialogOf(page)),
    saves: (page) => sendsIn(dialogOf(page)),
  },
  {
    title: "a conta marked as a sócio's",
    room: true,
    start: async (page, keep) => {
      const paid = aTitle({ id: TITLE_ID, settled_amount: 100_000, status: "settled", open_amount: 0, has_settlements: true, installments: [anInstallment({ settled: 100_000, open: 0, status: "settled" })] });
      await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, SHORT, {
        ...money,
        "GET /titles/*": one(paid),
        "GET /shareholder-positions": one([aPosition()]),
        "POST /shareholder-bill-marks": keep,
      });
      await page.getByRole("button", { name: /Mais ações/ }).click();
      await page.getByRole("menuitem", { name: /sócio/ }).click();
      await choose(page, /Sócio/, dialogOf(page));
    },
    opens: (page) => dialogOf(page).getByRole("combobox"),
    saves: (page) => sendsIn(dialogOf(page)),
  },
  {
    title: "a charge to approve",
    start: async (page, keep) => {
      const state = serviceState({ contract: { ...aServiceContract(), pending_shortfall_charges: 1 } });
      await open(page, `${BASE}/${CONTRACT_ID}`, SHORT, {
        ...serviceHandlers(state),
        "GET /waiver-shortfall-charges": ok([aShortfallCharge({ fee_per_sack: 300, proposed_due_on: daysFromToday(5) })]),
        "POST /waiver-shortfall-charges/*/approve": keep,
      });
      await page.getByRole("button", { name: "Aprovar", exact: true }).filter({ visible: true }).first().click();
      await expect(dialogOf(page).getByRole("textbox", { name: "Taxa por saca" })).toHaveValue("3,00");
    },
    opens: (page) => calendarOf(dialogOf(page)),
    saves: (page) => sendsIn(dialogOf(page)),
  },
  {
    title: "a grain debt to charge",
    start: async (page, keep) => {
      await open(page, "/estoque/dividas-de-grao", SHORT, {
        "GET /grain-debts": ok([debt]),
        "GET /grain-debts/summary": one([]),
        "GET /grain-debts/history": ok([]),
        "GET /board-prices": ok([{ ...world.boardPrices[0], product_id: debt.product_id }]),
        "POST /grain-debts/charge": keep,
      });
      await page.getByRole("button", { name: /^Cobrar: Produtor A/ }).first().click();
      await dialogOf(page).getByRole("textbox", { name: "Preço por saca" }).fill("60,00");
    },
    opens: (page) => calendarOf(dialogOf(page)),
    saves: (page) => dialogOf(page).getByRole("button", { name: "Conferir" }),
    confirms: (page) => dialogOf(page).getByRole("button", { name: "Cobrar", exact: true }).click(),
  },
  {
    title: "a nota received",
    start: async (page, keep) => {
      await enter(page, "/fiscal/notas/anexar", { "GET /invoices": ok([]), ...money, "POST /invoices": keep });
      await page.getByLabel("XML da nota (opcional)").setInputFiles({ name: "nf-4821.xml", mimeType: "application/xml", buffer: Buffer.from("<nfeProc/>") });
      await page.getByRole("button", { name: "Continuar" }).click();
      await expect(page.getByText("Etapa 2 de 2", { exact: true })).toBeVisible();
    },
    opens: (page) => page.locator("main").getByRole("combobox").first(),
    saves: (page) => page.getByRole("button", { name: "Anexar nota", includeHidden: true }),
  },
  {
    title: "an employee's salário",
    start: (page, keep) =>
      enter(page, `/funcionarios/${employee.id}/editar`, {
        "GET /employees/*": one(employee),
        "GET /employees/*/salary-launches": ok([]),
        "GET /employees/salary-preview": one({ today: "2026-11-05", months: [] }),
        "GET /categories": ok([aCategory({ name: "Salários" })]),
        "GET /partners": ok([]),
        "GET /partners/*": one(aPartner()),
        "PATCH /employees/*": keep,
      }).then(() => page.getByRole("textbox", { name: "Salário mensal" }).fill("2.755,00")),
    opens: (page) => page.locator("main [data-slot=select-trigger]").last(),
    saves: (page) => page.locator("main").getByRole("button", { name: "Salvar", exact: true, includeHidden: true }),
  },
  {
    title: "the encargos of a folha",
    start: async (page, keep) => {
      await openPayroll(page, "/folha/configuracoes", {
        handlers: {
          "GET /payroll/charge-profiles": () => json({ data: [aChargeProfile({ rat_rate: 300 })] }),
          "PATCH /payroll/charge-profiles/*": keep,
          "POST /payroll/charge-profiles": keep,
        },
      });
      await page.getByRole("button", { name: /^Editar/ }).first().click();
      await dialogOf(page).getByRole("textbox", { name: /RAT/ }).fill("2,00");
    },
    opens: (page) => dialogOf(page).getByRole("combobox", { name: "Regime tributário" }),
    saves: (page) => sendsIn(dialogOf(page)),
  },
  {
    title: "the folha of a month",
    start: async (page, keep) => {
      await openPayroll(page, `/folha/nova?corrigir=${RUN_ID}`, {
        handlers: {
          "GET /payroll/rubrics": () =>
            json({ data: RUN.employees[0]?.lines.map((line, index) => aRubric({ id: line.rubric_id, code: `${index}`, nature: line.nature })) }),
          "GET /payroll/runs/draft-defaults": () => json({ data: [] }),
          "GET /payroll/runs/*": () => json({ data: RUN, versions: [], documents: [] }),
          "POST /payroll/runs/*/versions": keep,
        },
      });
      await page.getByRole("textbox", { name: /^Salário base/ }).first().fill("3.755,00");
      await page.getByLabel("Motivo da correção").fill("Ajuste do contador");
    },
    opens: (page) => page.getByRole("combobox", { name: "Rubrica 1" }).first(),
    saves: (page) => page.getByRole("button", { name: "Registrar correção", includeHidden: true }),
  },
  {
    title: "a charge on a card's bill",
    cards: true,
    start: async (page, keep) => {
      await enter(page, `/financeiro/contas-a-pagar/faturas/${CARD_BILL_ID}`, {
        ...withCards,
        "GET /card-bills/*": one({ bill: aCardBill(), lines: [aCardBillLine()], lines_restricted: false, payments: [], carries: [] }),
        "POST /cards/*/charges": keep,
      });
      await page.getByRole("button", { name: "Adicionar encargo" }).click();
      const dialog = dialogOf(page);
      await dialog.getByRole("radio", { name: "Outro" }).click();
      await dialog.getByRole("textbox", { name: "Descrição" }).fill("Seguro");
      await dialog.getByRole("textbox", { name: "Valor" }).fill("45,00");
      await dialog.getByRole("textbox", { name: "Data do encargo" }).fill("10/10/2026");
      await choose(page, "Categoria da despesa", dialog);
    },
    opens: (page) => dialogOf(page).getByRole("combobox", { name: "Categoria da despesa" }),
    saves: (page) => sendsIn(dialogOf(page)),
  },
  {
    title: "the payment of a card's bill",
    cards: true,
    start: async (page, keep) => {
      await enter(page, `/financeiro/contas-a-pagar/faturas/${CARD_BILL_ID}`, {
        ...withCards,
        "GET /card-bills/*": one({ bill: aCardBill({ state: "closed" }), lines: [aCardBillLine()], lines_restricted: false, payments: [], carries: [] }),
        "POST /card-bills/*/payments": keep,
      });
      await page.getByRole("button", { name: "Pagar fatura" }).click();
      await expect(dialogOf(page).getByRole("textbox", { name: "Valor do pagamento" })).toHaveValue("1.000,00");
    },
    opens: (page) => dialogOf(page).getByRole("combobox", { name: "Pagar com" }),
    saves: (page) => sendsIn(dialogOf(page)),
  },
  {
    title: "a conta paid by someone else",
    cards: true,
    room: true,
    start: async (page, keep) => {
      await enter(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, { ...withCards, "GET /partners": ok([]), "POST /titles/*/paid-by-other": keep });
      await page.getByRole("button", { name: /Mais ações/ }).click();
      await page.getByRole("menuitem", { name: "Pago por outra pessoa" }).click();
      const dialog = dialogOf(page);
      await dialog.getByRole("textbox", { name: "Data em que a pessoa pagou" }).fill("10/01/2026");
      await dialog.getByRole("radio", { name: "Não" }).click();
      await dialog.getByRole("combobox", { name: "Cartão de outra pessoa" }).click();
      await page.getByRole("option", { name: label.name }).click();
    },
    opens: (page) => dialogOf(page).getByRole("combobox", { name: "Cartão de outra pessoa" }),
    saves: (page) => sendsIn(dialogOf(page)),
  },
  {
    title: "the refund of a purchase on another company's card",
    cards: true,
    room: true,
    start: async (page, keep) => {
      const settlement = aSettlement({
        account_id: null,
        account_name: null,
        kind: "intercompany",
        amount: 120_000,
        net: 120_000,
        settled_on: "2026-10-20",
        intercompany: {
          payment_id: sharedPayment.id,
          account_name: sharedPayment.account_name,
          company_name: sharedPayment.other_company_name,
        },
      });
      const paid = aTitle({
        id: TITLE_ID,
        status: "settled",
        open_amount: 0,
        has_settlements: true,
        installments: [anInstallment({ amount: 120_000, settled: 120_000, open: 0, status: "settled" })],
        settlements: [settlement],
      });
      await enter(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, {
        ...withCards,
        "GET /partners": ok([]),
        "GET /titles/*": one(paid),
        "GET /intercompany-payments/*": one({ ...sharedPayment, refunds: [] }),
        "POST /intercompany-payments/*/refunds": keep,
      });
      await page.getByRole("button", { name: "Ações da baixa de 20/10/2026" }).filter({ visible: true }).click();
      await page.getByRole("menuitem", { name: "Registrar reembolso" }).click();
      const dialog = dialogOf(page);
      await dialog.getByRole("textbox", { name: "Valor do reembolso" }).fill("100,00");
      await dialog.getByRole("textbox", { name: "Data do reembolso" }).fill("21/10/2026");
    },
    opens: (page) => calendarOf(dialogOf(page)),
    saves: (page) => sendsIn(dialogOf(page)),
  },
  {
    title: "a new credit card with a bill already owed",
    cards: true,
    start: async (page, keep) => {
      await enter(page, "/financeiro/contas/cartoes/novo", { ...withCards, "POST /cards": keep });
      await page.getByRole("radio", { name: "Cartão de crédito" }).click();
      for (const [name, value] of [
        ["Nome", "Cartão Exemplo"],
        ["Bandeira", "Bandeira Exemplo"],
        ["4 últimos dígitos", "0000"],
        ["Dia de fechamento", "25"],
        ["Dia de vencimento", "5"],
        ["Controlar a partir de", "01/01/2026"],
      ] as const) {
        await page.getByRole("textbox", { name }).fill(value);
      }
      await page.getByRole("combobox", { name: "Conta que paga a fatura" }).click();
      await page.getByRole("option", { name: /Sicredi Principal/ }).click();
      await page.getByRole("button", { name: "Adicionar fatura" }).click();
      const opening = page.getByRole("group", { name: "Fatura 1" });
      await opening.getByRole("textbox", { name: "Mês em que a fatura fecha" }).fill("01/2026");
      await opening.getByRole("textbox", { name: "Já devido nesta fatura" }).fill("100,00");
    },
    opens: (page) => page.getByRole("combobox", { name: "Conta que paga a fatura" }),
    saves: (page) => page.locator("main").getByRole("button", { name: "Cadastrar cartão", includeHidden: true }),
    confirms: (page) => page.getByRole("alertdialog").getByRole("button", { name: "Cadastrar cartão" }).click(),
  },
];

const PANELS = "[role=listbox], [data-slot=popover-content]";

async function pointOn(page: Page, target: Locator) {
  await page.waitForFunction(() => document.getAnimations().every((animation) => animation.playState !== "running"));
  const point = await target.evaluate((element, panels) => {
    const { left, top, width, height } = element.getBoundingClientRect();
    const open = [...document.querySelectorAll(panels)].map((panel) => panel.getBoundingClientRect());
    for (const across of [0.5, 0.06, 0.94]) {
      const x = left + width * across;
      const y = top + height / 2;
      if (y < 0 || y > window.innerHeight || x < 0 || x > window.innerWidth) return "outside";
      if (open.every((panel) => x < panel.left || x > panel.right || y < panel.top || y > panel.bottom)) return { x, y };
    }
    return null;
  }, PANELS);
  if (point === "outside") throw new Error("the button is outside the screen");
  if (!point) throw new Error("the panel covers the whole button");
  return point;
}

for (const by of ["mouse", "finger"] as const) {
  test.describe(`a filled form that moves money, with the ${by}`, () => {
    test.use({ viewport: { width: 1280, height: 2_000 }, hasTouch: by === "finger" });

    for (const { title: name, cards, room, start, opens, saves, confirms } of FORMS) {
      test(`${name} is sent only by the second press, after a panel was open`, async ({ page }) => {
        test.skip(Boolean(cards) && !CREDIT_CARDS_OFFERED, "Credit cards are not offered: run it with E2E_CREDIT_CARDS=on.");
        let sent = 0;
        await start(page, () => {
          sent += 1;
          return { status: 500, body: {} };
        });
        const press = (at: { x: number; y: number }) =>
          by === "mouse" ? page.mouse.click(at.x, at.y) : page.touchscreen.tap(at.x, at.y);
        await expect(page.locator(PANELS)).toHaveCount(0);
        const button = saves(page);
        if (room) await page.locator("[data-slot=dialog-footer]").evaluate((footer) => (footer.style.marginTop = "400px"));
        await button.evaluate((element) => {
          element.setAttribute("data-presses", "0");
          element.addEventListener("click", () =>
            element.setAttribute("data-presses", String(Number(element.getAttribute("data-presses")) + 1)),
          );
        });
        await button.scrollIntoViewIfNeeded();
        if (by === "mouse") await opens(page).click();
        else await opens(page).tap();
        await expect(page.locator(PANELS).first()).toBeVisible();

        await press(await pointOn(page, button));
        await expect(page.locator(PANELS)).toHaveCount(0);
        await page.waitForTimeout(400);
        await expect(button).toHaveAttribute("data-presses", "0");
        expect(sent).toBe(0);

        const again = await pointOn(page, button);
        expect(await button.evaluate((element, { x, y }) => element.contains(document.elementFromPoint(x, y)), again)).toBe(true);
        await press(again);
        await confirms?.(page);
        await expect.poll(() => sent).toBe(1);
        await page.waitForTimeout(400);
        expect(sent).toBe(1);
      });
    }
  });
}

for (const by of ["mouse", "finger"] as const) {
  test.describe(`a list open in the side panel of a wide screen, with the ${by}`, () => {
    test.use({ viewport: { width: 1280, height: 900 }, hasTouch: by === "finger" });

    test("the first press on the backdrop closes only the list, and what was chosen stays", async ({ page }) => {
      await open(page, `/comercial/contratos-de-socios/${PARTNER_CONTRACT_ID}`, SHORT, {
        "GET /partner-contracts/*": one(aPartnerContract({ loads: [aLoad()] })),
        "GET /partner-contracts/*/attachments": one([]),
      });
      await page.getByRole("button", { name: "Adicionar notas" }).filter({ visible: true }).first().click();
      const panel = page.locator("[data-slot=sheet-content][data-side=right]");
      await panel.locator("input[type=file]").first().setInputFiles({ name: "nota.pdf", mimeType: "application/pdf", buffer: Buffer.from("%PDF") });
      const list = panel.getByRole("combobox");
      const press = () => (by === "mouse" ? page.mouse.click(60, 450) : page.touchscreen.tap(60, 450));
      if (by === "mouse") await list.click();
      else await list.tap();
      await expect(page.getByRole("listbox")).toBeVisible();

      await press();
      await expect(page.getByRole("listbox")).toHaveCount(0);
      await page.waitForTimeout(400);
      await expect(panel.getByText("nota.pdf")).toBeVisible();

      await expect(async () => {
        await press();
        await expect(panel).toHaveCount(0, { timeout: 700 });
      }).toPass({ timeout: 5_000 });
    });
  });
}
