import { expect, test, type Page } from "@playwright/test";

import { aCompanyWithdrawal, sacks } from "@/features/finance/test/factories";
import type { OldExits } from "@/features/inventory/api/old-exits";
import { aCompany, aProduct, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, signedIn, storeActiveCompany, type Handler, type Handlers } from "./support/mock-api";

const company = aCompany({ id: "c1", name: "Cerealista Exemplo" });
const farm = aCompany({ id: "f1", name: "Fazenda Exemplo", kind: "farm" });
const at = "2026-10-01T12:00:00Z";

const ok = (body: unknown): Handler => () => ({ status: 200, body });
const list = (data: unknown[]): Handler => ok({ data });
const broken: Handler = () => ({ status: 500, body: errorBody("internal", "Algo deu errado.") });

const residue = aProduct({ id: "residuo", name: "Resíduo de Milho", category: "animal_feed", subcategory: "cracked_corn" });
const residueFigures = {
  product_id: residue.id,
  product_name: residue.name,
  removed: false,
  opening: 7_200_000,
  produced: 900_000,
  bought: 0,
  sold: 3_000_000,
  donated: 600_000,
  without_buyer: 1_200_000,
  used: 120_000,
  corrections: -60_000,
  other: 120_000,
  closing: 3_240_000,
};
const admin = { id: "c-admin", kind: "administrative", name: "Administrativo", field_id: null, system: true, version: 1, created_at: at, deleted_at: null };
const silo = { ...admin, id: "c-silo", kind: "silo", name: "Silo 3", system: false };

const encontro = {
  offset_id: "o1",
  settled_on: "2026-12-10",
  amount: 1_000,
  reason: "Acordo com o parceiro",
  partner_id: null,
  partner_name: "Empresa Exemplo",
  payable: { title_id: "t1", description: "Compra de soja", installment_number: 1 },
  receivable: { title_id: "t2", description: "Adiantamento", installment_number: 1 },
  created_by: null,
  created_by_name: "João",
  created_at: at,
  payable_created_by: null,
  payable_created_by_kind: "unknown",
  payable_created_by_name: null,
  payable_created_at: at,
  reversed: null,
};

const salary = {
  id: "p1",
  employee_id: "e1",
  employee_name: "José da Silva",
  kind: "salary",
  reference_month: "2026-09",
  amount: 250_000,
  days: null,
  due_on: "2026-10-05",
  category_id: "cat1",
  category_name: "Salários",
  notes: null,
  status: "registered",
  origin: "scheduled_salary",
  open_amount: 250_000,
  created_at: at,
  title_id: "t1",
  title_status: "open",
  title_amount: 250_000,
  title_description: "Salário 09/2026",
  title_has_settlements: false,
  title_installments_count: 1,
  title_next_due_on: "2026-10-05",
  title_overdue: false,
  gross_amount: 250_000,
  deducted_amount: null,
  undeducted_advances: 0,
  salary_lines: [],
  version: 1,
};
const salaries = (rows: unknown[]): Handler =>
  ok({ data: rows, meta: { page: 1, per_page: 100, total: rows.length, totals: { amount: rows.length * 250_000 } } });

const waitingWithdrawal = aCompanyWithdrawal({
  status: "waiting",
  purpose: null,
  reason: null,
  recipient_id: null,
  recipient_name: null,
  answered_by_name: null,
  answered_at: null,
});
const companyWithdrawals = (data: unknown[]): Handler =>
  ok({
    data,
    meta: {
      ...pageOf(data, 20).meta,
      totals: { quantity: data.length * sacks(40), cost: data.length > 0 ? 472_000 : null, quantity_without_cost: 0 },
    },
  });

const nothing = { receivable: 0, payable: 0 };
const forecast = (lines: unknown[]): Handler =>
  ok({
    data: {
      today: "2026-10-15",
      balance: 1_000_000,
      before: nothing,
      lines,
      lowest_on: "2026-10-20",
      lowest_balance: 300_000,
      overdue: nothing,
      undone: nothing,
      payroll_hidden: false,
      pending: { purchases: 0, sales: 0, contracts_to_deliver: 0, contracts_to_receive: 0, customer_credits: 0 },
    },
  });

const difference = {
  employee_id: "e-ana",
  employee_name: "Ana Souza",
  employee_purged: false,
  payroll_run_employee_id: "line-ana",
  purpose: "salary",
  adjustment_origin_id: "line-ana",
  net: 300_000,
  origins: [],
  payments: [{ id: "p1", amount: 219_999, paid: 0, due_on: "2026-11-07", reference_month: "2026-10-01" }],
  difference: 80_001,
  action: "replace",
  blocked_reason: null,
  payment_kind: "salary",
  deadline: "2026-11-07",
  unmatched_payroll_titles: [],
};

const withVale = {
  ...salary,
  amount: 219_999,
  gross_amount: 300_000,
  advances_from_other_months: [{ advance_id: "a1", month: "2026-09", amount: 80_001 }],
};

const allocation = {
  employee_id: "e-ana",
  partner_id: "p-ana",
  employee_name: "Ana Souza",
  employee_purged: false,
  source: "fallback",
  pending: true,
  allocation_id: "a-ana",
  default_allocation_id: "a-default",
  lines: [{ cost_center_id: admin.id, share: 10_000 }],
};

const costs = (data: unknown[], total: number): Handler => ok({ data, meta: { competence: "2026-10-01", total, estimated: false } });

const exitThere = { day: "2026-10-10", product_name: "Soja", quantity: 30_000_000, by_ticket: true, ticket_code: "4521", undone: false };
const exitsThere = [
  {
    name: company.name,
    status: "ok",
    recent_count: 1,
    standing_count: 1,
    more: false,
    totals: [{ product_name: "Soja", quantity: 30_000_000 }],
    lines: [exitThere, { ...exitThere, product_name: "Milho", quantity: 1_234_567_890, by_ticket: false, ticket_code: null, undone: true }],
  },
  { name: "Armazém Exemplo", status: "forbidden", recent_count: null, standing_count: null, more: false, lines: [], totals: [] },
];

const corn2024 = { harvest_id: "milho-2024", harvest_name: "Milho 2024" };
const corn2025 = { harvest_id: "milho-2025", harvest_name: "Milho 2025" };
const corn2026 = { harvest_id: "milho-2026", harvest_name: "Milho 2026" };
const oldExit = {
  ticket_id: "t48101",
  ticket_code: "48101",
  movement_id: "m48101",
  day: "2026-10-02",
  product_id: "milho",
  product_name: "Milho",
  owner_id: "joao",
  owner_name: "João",
  quantity: 30_000_000,
  ...corn2026,
  would_leave: [
    { ...corn2025, quantity: 18_000_000 },
    { ...corn2026, quantity: 12_000_000 },
  ],
};
const corn = { product_id: "milho", product_name: "Milho" };
const ours = { owner_id: null, owner_name: null };
const noSales = { sold_before: null, sold_after: null, gross_result_before: null, gross_result_after: null };
const oldBalance = { ...corn, owner_id: "joao", owner_name: "João", ...noSales };
const oldLoad = { ...oldExit, ...ours, ticket_id: "t48115", ticket_code: "48115", movement_id: "m48115", quantity: 36_000_000 };
const oldExits: OldExits = {
  change_count: 2,
  changes: [oldExit, { ...oldLoad, would_leave: [{ ...corn2025, quantity: 36_000_000 }] }],
  balances: [
    {
      ...corn,
      ...ours,
      ...corn2025,
      before: 60_000_000,
      after: 24_000_000,
      sold_before: 0,
      sold_after: 36_000_000,
      gross_result_before: null,
      gross_result_after: 600_000,
    },
    {
      ...corn,
      ...ours,
      ...corn2026,
      before: 12_000_000,
      after: 48_000_000,
      sold_before: 123_456_789_000,
      sold_after: 123_420_789_000,
      gross_result_before: 1_234_567_890,
      gross_result_after: 1_233_967_890,
    },
    { ...oldBalance, ...corn2025, before: 18_000_000, after: 0 },
    { ...oldBalance, ...corn2026, before: 6_000_000, after: 24_000_000 },
  ],
  closings: [{ ...corn, ...corn2024, before: 36_000_000, after: 0 }],
  kept_count: 2,
  kept: [
    {
      exit: { ...oldLoad, ticket_id: "t48050", ticket_code: "48050", movement_id: "m48050", would_leave: [{ ...corn2024, quantity: 36_000_000 }] },
      reason: "closed_harvest",
      fits: null,
      closed_harvest_id: corn2024.harvest_id,
      closed_harvest_name: corn2024.harvest_name,
      closed_month: null,
      contracts: [],
    },
    {
      exit: { ...oldExit, ticket_id: "t48120", ticket_code: "48120", movement_id: "m48120", owner_id: null, owner_name: null, would_leave: [] },
      reason: "partial",
      fits: 24_000_000,
      closed_harvest_id: null,
      closed_harvest_name: null,
      closed_month: null,
      contracts: [],
    },
  ],
};

type Screen = {
  company?: typeof company;
  path: string;
  heading: string;
  data: Handlers;
  loaded: string | RegExp;
  empty: Handlers;
  emptyText: string | RegExp;
  action?: { role: "button" | "combobox"; name: string };
};

const screens: Screen[] = [
  {
    path: "/estoque/residuo-da-limpeza",
    heading: "Resíduo da limpeza",
    data: {
      "GET /residue-settings": list([
        { grain_product_id: "milho", grain_product_name: "Milho", residue_product_id: residue.id, residue_product_name: residue.name },
      ]),
      "GET /products": ok(pageOf([residue])),
      "GET /products/*": ok({ data: residue }),
      "GET /residue-report": ok({ data: { ever_produced: true, products: [residueFigures] } }),
    },
    loaded: "Saiu pela balança sem comprador",
    empty: { "GET /residue-settings": list([]) },
    emptyText: "Nenhum produto de grão",
    action: { role: "combobox", name: "Produto do resíduo de Milho (opcional)" },
  },
  {
    company: farm,
    path: "/estoque/saidas-na-cerealista",
    heading: "Saídas na cerealista",
    data: { "GET /movements/at-grain-merchants": list(exitsThere) },
    loaded: "Para ver as saídas em Armazém Exemplo, peça acesso ao dono.",
    empty: { "GET /movements/at-grain-merchants": list([]) },
    emptyText: "Nenhuma cerealista vinculada.",
    action: { role: "button", name: "Período: Últimos 30 dias" },
  },
  {
    path: "/estoque/safras/saidas-antigas",
    heading: "Saídas antigas e a safra",
    data: { "GET /movements/old-exits": ok({ data: oldExits }) },
    loaded: "Só cabem 400,00 sc das 500,00 sc desta carga.",
    empty: { "GET /movements/old-exits": ok({ data: { change_count: 0, changes: [], balances: [], closings: [], kept_count: 0, kept: [] } }) },
    emptyText: "Nenhuma saída antiga mudaria de safra.",
  },
  {
    path: "/comercial/vendas/retiradas",
    heading: "Retiradas da companhia",
    data: { "GET /company-withdrawals": companyWithdrawals([waitingWithdrawal]) },
    loaded: "Sem motivo",
    empty: { "GET /company-withdrawals": companyWithdrawals([]) },
    emptyText: "Nenhuma retirada da companhia",
    action: { role: "button", name: "Responder: 40,00 sc de Milho, saída de 05/10/2026" },
  },
  {
    path: "/financeiro/encontros-de-contas",
    heading: "Encontros de contas",
    data: { "GET /offsets": ok(pageOf([encontro], 20)), "GET /offsets/encontro-authors": list([]) },
    loaded: /Compra de soja/,
    empty: { "GET /offsets": ok(pageOf([], 20)), "GET /offsets/encontro-authors": list([]) },
    emptyText: "Nenhum encontro de contas",
  },
  {
    path: "/financeiro/pagamentos-a-funcionarios/salarios",
    heading: "Salários do mês",
    data: { "GET /employee-payments": salaries([salary]) },
    loaded: "José da Silva",
    empty: { "GET /employee-payments": salaries([]) },
    emptyText: "Nenhum salário neste mês",
    action: { role: "button", name: "Acréscimos e descontos de José da Silva" },
  },
  {
    path: "/financeiro/previsao",
    heading: "Previsão do caixa",
    data: { "GET /finance/cash-forecast": forecast([{ from: "2026-10-20", to: "2026-10-20", receivable: 0, payable: 700_000, balance: 300_000 }]) },
    loaded: "20/10/2026",
    empty: { "GET /finance/cash-forecast": forecast([]) },
    emptyText: "Nada a vencer neste prazo",
  },
  {
    path: "/folha/conciliacao",
    heading: "Conciliação",
    data: { "GET /payroll/reconciliation": list([difference]), "GET /employee-payments": salaries([withVale]) },
    loaded: "Já descontado: R$ 800,01 do vale de 09/2026",
    empty: { "GET /payroll/reconciliation": list([]) },
    emptyText: /^Nenhuma folha mensal em /,
    action: { role: "button", name: "Usar o líquido do contador para Ana Souza" },
  },
  {
    path: "/folha/configuracoes/setores",
    heading: "Folha",
    data: { "GET /payroll/cost-centers": list([admin, silo]) },
    loaded: "Silo 3",
    empty: { "GET /payroll/cost-centers": list([]) },
    emptyText: "Nenhum setor",
    action: { role: "button", name: "Novo setor" },
  },
  {
    path: "/folha/rateio",
    heading: "Rateio",
    data: { "GET /payroll/cost-centers": list([admin, silo]), "GET /payroll/allocations": list([allocation]) },
    loaded: "Ana Souza",
    empty: { "GET /payroll/cost-centers": list([admin, silo]), "GET /payroll/allocations": list([]) },
    emptyText: /^Nenhum funcionário em /,
    action: { role: "button", name: "Mudar o rateio de Ana Souza" },
  },
  {
    path: "/folha/relatorios/centros-de-custo",
    heading: "Custo por setor",
    data: {
      "GET /payroll/reports/cost-centers": costs(
        [{ cost_center_id: silo.id, name: silo.name, kind: silo.kind, removed: false, amount: 300_000, single_person: false, pending: false }],
        300_000,
      ),
    },
    loaded: "Silo 3",
    empty: { "GET /payroll/reports/cost-centers": costs([], 0) },
    emptyText: /^Nenhum custo de pessoal em /,
  },
];

async function enter(page: Page, screen: Screen, handlers: Handlers): Promise<string[]> {
  const active = screen.company ?? company;
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error" && !message.text().startsWith("Failed to load resource")) errors.push(message.text());
  });
  await storeActiveCompany(page, active.id);
  await mockApi(page, { ...signedIn({ companies: [active] }), ...handlers });
  await page.goto(screen.path);
  await waitForHydration(page);
  return errors;
}

async function axeInBothThemes(page: Page) {
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme });
    expect(await wcagViolations(page), colorScheme).toEqual([]);
  }
}

async function sound(page: Page, errors: string[]) {
  await axeInBothThemes(page);
  await page.setViewportSize({ width: 320, height: 700 });
  await expect.poll(() => horizontalOverflow(page)).toBeLessThanOrEqual(0);
  expect(errors).toEqual([]);
}

test.describe("Screens new in this release", () => {
  test.beforeEach(() => {
    test.skip(!test.info().project.name.startsWith("desktop"), "the spec sets its own widths and themes");
  });

  for (const screen of screens) {
    const heading = (page: Page) => page.getByRole("heading", { level: 1, name: screen.heading, exact: true });

    test(`opens ${screen.path} with data`, async ({ page }) => {
      const errors = await enter(page, screen, screen.data);
      await expect(heading(page)).toBeVisible();
      await expect(page.getByText(screen.loaded).first()).toBeVisible();
      await sound(page, errors);
    });

    test(`opens ${screen.path} empty`, async ({ page }) => {
      const errors = await enter(page, screen, screen.empty);
      await expect(heading(page)).toBeVisible();
      await expect(page.getByText(screen.emptyText).first()).toBeVisible();
      await sound(page, errors);
    });

    test(`opens ${screen.path} with the API failing`, async ({ page }) => {
      const failing = Object.fromEntries(Object.keys(screen.data).map((route) => [route, broken]));
      const errors = await enter(page, screen, failing);
      await expect(page.getByRole("button", { name: "Tentar de novo" }).first()).toBeVisible({ timeout: 15_000 });
      await sound(page, errors);
    });

    const { action } = screen;
    if (!action) continue;

    test(`closes the window of ${screen.path} with Escape and gives the focus back`, async ({ page }) => {
      const errors = await enter(page, screen, screen.data);
      const opener = page.getByRole(action.role, { name: action.name, exact: true });
      await opener.focus();
      await page.keyboard.press("Enter");
      const opened = page.getByRole("dialog").or(page.getByRole("alertdialog")).or(page.getByRole("listbox"));
      await expect(opened.first()).toBeVisible();
      await axeInBothThemes(page);
      await page.keyboard.press("Escape");
      await expect(opened).toHaveCount(0);
      await expect(opener).toBeFocused();
      expect(errors).toEqual([]);
    });
  }
});
