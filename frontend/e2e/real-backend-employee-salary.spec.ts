/* eslint-disable @typescript-eslint/no-explicit-any -- untyped JSON from the real backend in a QA journey */
import {
  expect,
  test,
  type APIRequestContext,
  type Browser,
  type Page,
} from "@playwright/test";

import {
  randomAlphanumericCnpj,
  randomCpf,
  randomMobile,
} from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import {
  BACKEND_LOG,
  logInViaApi,
  newPerson,
  registerViaApi,
  type Person,
} from "./support/real-backend";
import { dayInBrasilia, monthsAgo } from "./support/real-backend-world";

// QA [Integration & E2E], #74 (ADR 0015 + Errata 1-3): PJ employees and the fixed salary launched
// ahead as payables, against a real backend (staff + finance + app wiring) and a production build.
// Every date is relative to today in Brasília: M is the current month, month(-1) the one before.
test.skip(
  !BACKEND_LOG,
  "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.",
);

const TODAY = dayInBrasilia();
const month = (offset: number) => monthsAgo(-offset);
const M = month(0);
const br = (date: string) => date.split("-").reverse().join("/");
const iso = (date: Date) => date.toISOString().slice(0, 10);
const addDays = (date: string, days: number) => iso(new Date(Date.parse(date) + days * 86_400_000));
const lastDayOf = (offset: number) => addDays(`${month(offset + 1)}-01`, -1);

function goodFriday(year: number): string {
  const a = year % 19;
  const b = Math.floor(year / 100);
  const c = year % 100;
  const h = (19 * a + b - Math.floor(b / 4) - Math.floor((b - Math.floor((b + 8) / 25) + 1) / 3) + 15) % 30;
  const l = (32 + 2 * (b % 4) + 2 * Math.floor(c / 4) - h - (c % 4)) % 7;
  const n = h + l - 7 * Math.floor((a + 11 * h + 22 * l) / 451) + 114;
  return addDays(iso(new Date(Date.UTC(year, Math.floor(n / 31) - 1, (n % 31) + 1))), -2);
}

// Monday to Saturday without national holidays, as the backend counts the salary's due day.
function fifthBusinessDay(yearMonth: string): string {
  const year = Number(yearMonth.slice(0, 4));
  const holidays = new Set([
    ...["01-01", "04-21", "05-01", "09-07", "10-12", "11-02", "11-15", "11-20", "12-25"].map((each) => `${year}-${each}`),
    goodFriday(year),
  ]);
  let day = `${yearMonth}-01`;
  for (let count = 0; ; day = addDays(day, 1)) {
    if (new Date(day).getUTCDay() !== 0 && !holidays.has(day) && ++count === 5) return day;
  }
}

const due = (offset: number) => fifthBusinessDay(month(offset));
// Past this month's due day, the form asks whether the month before was already paid.
const LATE = due(0) < TODAY;
const RANGE = `from_month=${month(-3)}&to_month=${month(4)}`;

async function answerUnpaid(page: Page, asked: boolean): Promise<void> {
  if (asked) await page.getByRole("radio", { name: /^Ainda não foi pago/ }).check();
}
const PSQL = process.env.E2E_PSQL;

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3190";
const PURGE_MESSAGE =
  "Remova o funcionário antes: isso cancela os salários lançados ainda não pagos.";

type Api = { status: number; body: any };

function headers(companyId?: string): Record<string, string> {
  return companyId
    ? { Origin: ORIGIN, "X-Company-Id": companyId }
    : { Origin: ORIGIN };
}

async function call(
  request: APIRequestContext,
  method: "post" | "patch" | "get" | "delete",
  companyId: string,
  path: string,
  data?: unknown,
): Promise<Api> {
  const response = await request[method](`${API_URL}${path}`, {
    headers: headers(companyId),
    data,
  });
  const text = await response.text();
  return { status: response.status(), body: text ? JSON.parse(text) : null };
}

type World = {
  request: APIRequestContext;
  owner: Person;
  companyId: string;
  categoryId: string;
  accountId: string;
};

async function ownerWorld(page: Page, label: string): Promise<World> {
  const request = page.context().request;
  const owner = await registerViaApi(request, newPerson(label));
  await logInViaApi(request, owner, owner.email, "sign_up");
  let companyId = "";
  await expect
    .poll(
      async () => {
        const created = await request.post(`${API_URL}/companies`, {
          headers: headers(),
          data: {
            name: `Secador ${label}`,
            document: randomCpf(),
            kind: "grain_merchant",
          },
        });
        if (created.status() === 201)
          companyId = ((await created.json()) as any).data.id;
        return created.status();
      },
      { timeout: 20_000, intervals: [500, 1_000, 2_000] },
    )
    .toBe(201);
  await page.addInitScript(
    (id) => {
    window.localStorage.setItem("active_company_id", id);
    window.sessionStorage.setItem("active_company_id", id);
  },
    companyId,
  );
  const category = await call(request, "post", companyId, "/categories", {
    name: "Salários QA",
    kind: "expense",
  });
  expect(category.status, JSON.stringify(category.body)).toBe(201);
  const account = await call(request, "post", companyId, "/accounts", {
    name: "Caixa QA",
    kind: "cash",
    opening_balance: 0,
    opening_on: `${month(-6)}-01`,
  });
  expect(account.status, JSON.stringify(account.body)).toBe(201);
  return {
    request,
    owner,
    companyId,
    categoryId: category.body.data.id,
    accountId: account.body.data.id,
  };
}

async function employeePartner(
  w: World,
  name: string,
  document = randomCpf(),
): Promise<string> {
  const partner = await call(w.request, "post", w.companyId, "/partners", {
    name,
    document,
    types: ["employee"],
    phone: `+55${randomMobile()}`,
  });
  expect(partner.status, JSON.stringify(partner.body)).toBe(201);
  return partner.body.data.id;
}

async function hireViaApi(
  w: World,
  name: string,
  extra: Record<string, unknown> = {},
): Promise<{ employeeId: string; partnerId: string }> {
  const partnerId = await employeePartner(w, name);
  const hired = await call(w.request, "post", w.companyId, "/employees", {
    partner_id: partnerId,
    kind: "registered",
    job_title: "Operador",
    admitted_on: `${month(-2)}-01`,
    salary: 300_000,
    salary_category_id: w.categoryId,
    previous_month_paid: false,
    ...extra,
  });
  expect(hired.status, JSON.stringify(hired.body)).toBe(201);
  return { employeeId: hired.body.data.id, partnerId };
}

async function launches(w: World, employeeId: string): Promise<any[]> {
  const list = await call(
    w.request,
    "get",
    w.companyId,
    `/employees/${employeeId}/salary-launches?per_page=100`,
  );
  expect(list.status, JSON.stringify(list.body)).toBe(200);
  return [...(list.body.data as any[])].sort((a, b) =>
    a.due_month.localeCompare(b.due_month),
  );
}

async function settledLaunches(
  w: World,
  employeeId: string,
  statuses: string[],
): Promise<any[]> {
  let rows: any[] = [];
  await expect
    .poll(
      async () => {
        rows = await launches(w, employeeId);
        return rows.map((row) => row.status);
      },
      { timeout: 30_000, intervals: [300, 500, 1_000] },
    )
    .toEqual(statuses);
  return rows;
}

async function payablesOf(
  w: World,
  partnerId: string,
  status = "",
): Promise<any[]> {
  const list = await call(
    w.request,
    "get",
    w.companyId,
    `/titles?kind=payable&partner_id=${partnerId}&per_page=100${status}`,
  );
  expect(list.status, JSON.stringify(list.body)).toBe(200);
  return list.body.data as any[];
}

async function settle(w: World, titleId: string): Promise<void> {
  const title = await call(w.request, "get", w.companyId, `/titles/${titleId}`);
  expect(title.status).toBe(200);
  const settled = await call(w.request, "post", w.companyId, "/settlements", {
    title_id: titleId,
    version: title.body.data.version,
    installment_number: 1,
    account_id: w.accountId,
    amount: title.body.data.installments[0].amount,
    interest: 0,
    discount: 0,
    settled_on: TODAY,
  });
  expect(settled.status, JSON.stringify(settled.body)).toBe(201);
}

async function member(
  browser: Browser,
  w: World,
  label: string,
  permissions: string[],
): Promise<Page> {
  return (await memberWithId(browser, w, label, permissions)).page;
}

async function memberWithId(
  browser: Browser,
  w: World,
  label: string,
  permissions: string[],
): Promise<{ page: Page; memberId: string }> {
  const context = await browser.newContext({
    locale: "pt-BR",
    timezoneId: "America/Sao_Paulo",
  });
  const page = await context.newPage();
  const person = await registerViaApi(context.request, newPerson(label));
  await logInViaApi(context.request, person, person.email, "sign_up");
  // the confirmation reaches party through an event: retry until the account counts as confirmed
  let added: Api = { status: 0, body: null };
  await expect
    .poll(
      async () => {
        added = await call(w.request, "post", w.companyId, "/members", {
          contact: person.email,
          role: "restricted",
          permissions,
        });
        return added.status;
      },
      { timeout: 20_000, intervals: [500, 1_000] },
    )
    .toBe(201);
  await page.addInitScript(
    (id) => {
    window.localStorage.setItem("active_company_id", id);
    window.sessionStorage.setItem("active_company_id", id);
  },
    w.companyId,
  );
  return { page, memberId: added.body.data.id as string };
}

test("J1+J3: Registrado hired in the UI gets two launched months; settle, then terminate keeps the paid month and cancels the later one", async ({
  page,
}) => {
  test.setTimeout(240_000);
  const w = await ownerWorld(page, "salary-j1");
  const cpf = randomCpf();

  // J1: register through the form
  await page.goto("/funcionarios/novo");
  await waitForHydration(page);
  await page.getByLabel("CPF ou CNPJ").fill(cpf);
  await page.getByLabel("Nome").fill("Ana Registrada");
  await page.getByLabel("Celular").fill(randomMobile());
  await page.getByRole("button", { name: "Continuar" }).click();
  await page.getByRole("radio", { name: /Registrado/ }).click();
  await page.getByLabel("Função").fill("Operadora de secador");
  await page.getByLabel("Admissão").fill(br(`${month(-2)}-01`));
  await page.getByRole("button", { name: "Continuar" }).click();
  await page.getByLabel("Salário mensal").fill("3000,00");
  await page.getByRole("combobox", { name: /Categoria do salário/ }).click();
  await page.getByRole("option", { name: "Salários QA" }).click();
  await answerUnpaid(page, LATE);
  await expect(
    page.getByText(`Vencimentos: ${br(due(0))} e ${br(due(1))}.`),
  ).toBeVisible();
  await page.getByRole("button", { name: "Cadastrar funcionário" }).click();
  await page.waitForURL(/\/funcionarios\/[0-9a-f-]{36}$/, { timeout: 20_000 });
  const employeeId = page.url().split("/").at(-1) ?? "";

  const employee = await call(
    w.request,
    "get",
    w.companyId,
    `/employees/${employeeId}`,
  );
  expect(employee.status).toBe(200);
  expect(employee.body.data).toMatchObject({
    kind: "registered",
    salary: 300_000,
    salary_due_rule: "fifth_business_day",
    salary_category_id: w.categoryId,
    salary_starts_month: M,
    pay_day: null,
  });
  const partnerId = employee.body.data.partner_id as string;

  // API: two launches, due on the 5th business day (Mon-Sat, without national holidays), reference = previous month
  const rows = await settledLaunches(w, employeeId, ["launched", "launched"]);
  expect(
    rows.map((r) => [r.due_month, r.reference_month, r.due_on, r.amount]),
  ).toEqual([
    [M, month(-1), due(0), 300_000],
    [month(1), M, due(1), 300_000],
  ]);
  expect(
    rows.every(
      (r) =>
        r.title_id &&
        r.employee_payment_id &&
        r.payment_status === "registered",
    ),
  ).toBe(true);

  // employee page: "Salário lançado" shows both months (desktop table)
  await page.reload();
  await waitForHydration(page);
  await expect(
    page.getByRole("heading", { name: "Salário lançado" }),
  ).toBeVisible();
  const table = page.getByRole("table", {
    name: "Salário lançado de Ana Registrada",
  });
  await expect(table.getByRole("row")).toHaveCount(3);
  await expect(
    table.getByRole("row", { name: new RegExp(`${br(month(-1))}.*${br(due(0))}`) }),
  ).toBeVisible({ timeout: 30_000 });
  await expect(
    table.getByRole("row", { name: new RegExp(`${br(M)}.*${br(due(1))}`) }),
  ).toBeVisible({ timeout: 30_000 });
  // The first month is not overdue up to its due day: both rows open
  if (!LATE)
    await expect(table.getByText("Em aberto")).toHaveCount(2);

  // finance: two payables for the employee, with the payee kept (#73), in the category
  const payables = await payablesOf(w, partnerId);
  expect(
    payables.map((t) => [t.description, t.category_id, t.partner_id]).sort(),
  ).toEqual([
    ...[`Salário ${br(month(-1))}`, `Salário ${br(M)}`].sort().map((name) => [name, w.categoryId, partnerId]),
  ]);
  await page.goto("/financeiro/contas-a-pagar");
  await waitForHydration(page);
  await expect(page.getByText(`Salário ${br(month(-1))}`).first()).toBeVisible();
  await expect(page.getByText(`Salário ${br(M)}`).first()).toBeVisible();

  // a manual payment, so the Origem filter has something to leave out
  const manual = await call(
    w.request,
    "post",
    w.companyId,
    "/employee-payments",
    {
      employee_id: partnerId,
      kind: "advance",
      reference_month: M,
      amount: 5_000,
      category_id: w.categoryId,
      due_on: TODAY,
    },
  );
  expect(manual.status, JSON.stringify(manual.body)).toBe(201);
  const auto = await call(
    w.request,
    "get",
    w.companyId,
    `/employee-payments?origin=scheduled_salary&${RANGE}`,
  );
  expect(auto.status).toBe(200);
  expect(
    (auto.body.data as any[]).map((p) => [p.reference_month, p.origin]).sort(),
  ).toEqual([
    [month(-1), "scheduled_salary"],
    [M, "scheduled_salary"],
  ]);
  const manualOnly = await call(
    w.request,
    "get",
    w.companyId,
    `/employee-payments?origin=manual&${RANGE}`,
  );
  expect((manualOnly.body.data as any[]).map((p) => p.origin)).toEqual([
    "manual",
  ]);

  await page.goto(
    `/financeiro/pagamentos-a-funcionarios?mes_de=${month(-1)}&mes_ate=${M}`,
  );
  await waitForHydration(page);
  await expect(page.getByText("Lançado automaticamente").first()).toBeVisible();
  await page.goto(
    `/financeiro/pagamentos-a-funcionarios?mes_de=${month(-1)}&mes_ate=${M}&origem=scheduled_salary`,
  );
  await waitForHydration(page);
  await expect(
    page.getByRole("combobox", { name: "Origem: Lançado automaticamente" }),
  ).toBeVisible();
  await expect(
    page
      .getByRole("table")
      .getByRole("row", { name: /Lançado automaticamente/ }),
  ).toHaveCount(2);
  await expect(
    page.getByRole("table").getByRole("row", { name: /Adiantamento/ }),
  ).toHaveCount(0);
  await page.goto(
    `/financeiro/pagamentos-a-funcionarios?mes_de=${month(-1)}&mes_ate=${M}&origem=manual`,
  );
  await waitForHydration(page);
  await expect(
    page.getByRole("table").getByRole("row", { name: /Adiantamento/ }),
  ).toHaveCount(1);
  await expect(
    page
      .getByRole("table")
      .getByRole("row", { name: /Lançado automaticamente/ }),
  ).toHaveCount(0);
  // the filter through the control: back to "Lançado automaticamente"
  await page.getByRole("combobox", { name: /^Origem/ }).click();
  await page.getByRole("option", { name: "Lançado automaticamente" }).click();
  await expect(page).toHaveURL(/origem=scheduled_salary/);
  await expect(
    page
      .getByRole("table")
      .getByRole("row", { name: /Lançado automaticamente/ }),
  ).toHaveCount(2);

  // J3: settle last month's salary (due this month) in finance; staff shows it paid
  const october = rows[0];
  await settle(w, october.title_id);
  await expect
    .poll(async () => (await launches(w, employeeId))[0].title_status)
    .toBe("settled");
  await page.goto(`/funcionarios/${employeeId}`);
  await waitForHydration(page);
  await expect(table.getByRole("row", { name: new RegExp(`${br(month(-1))}.*Paga`) })).toBeVisible({
    timeout: 30_000,
  });

  await settledLaunches(w, employeeId, ["launched", "launched", "launched"]);

  // terminate at the end of last month: the last due month is this one (U-2); later months are canceled
  const terminated = await call(
    w.request,
    "post",
    w.companyId,
    `/employees/${employeeId}/terminate`,
    { terminated_on: lastDayOf(-1) },
  );
  expect(terminated.status, JSON.stringify(terminated.body)).toBe(200);
  const after = await settledLaunches(w, employeeId, [
    "launched",
    "canceled",
    "canceled",
  ]);
  expect(after[0].title_status).toBe("settled");
  expect(after[1].payment_status).toBe("canceled");
  expect(after[2].payment_status).toBe("canceled");
  const open = await payablesOf(w, partnerId);
  expect(open.map((t) => t.description).sort()).toEqual([
    `Adiantamento ${br(M)}`,
    `Salário ${br(month(-1))}`,
  ]);
  const payments = await call(
    w.request,
    "get",
    w.companyId,
    `/employee-payments?origin=scheduled_salary&status=canceled&${RANGE}`,
  );
  expect(
    (payments.body.data as any[]).map((p) => p.reference_month).sort(),
  ).toEqual([M, month(1)]);
  await page.reload();
  await waitForHydration(page);
  await expect(
    table.getByRole("row", { name: new RegExp(`${br(M)}.*Cancelada`) }),
  ).toBeVisible({ timeout: 30_000 });
  await expect(table.getByRole("row", { name: new RegExp(`${br(month(-1))}.*Paga`) })).toBeVisible({
    timeout: 30_000,
  });
  await expect(
    page.getByText(`Desligado em ${br(lastDayOf(-1))}: nenhum mês novo é lançado`),
  ).toBeVisible();
});

test("J3b: a settled later month is kept when the termination would cancel it", async ({
  page,
}) => {
  test.setTimeout(120_000);
  const w = await ownerWorld(page, "salary-j3b");
  const { employeeId, partnerId } = await hireViaApi(w, "Bruno Mantido");
  const rows = await settledLaunches(w, employeeId, ["launched", "launched"]);
  await settle(w, rows[1].title_id);
  await settledLaunches(w, employeeId, ["launched", "launched", "launched"]);
  const terminated = await call(
    w.request,
    "post",
    w.companyId,
    `/employees/${employeeId}/terminate`,
    { terminated_on: lastDayOf(-1) },
  );
  expect(terminated.status, JSON.stringify(terminated.body)).toBe(200);
  const after = await settledLaunches(w, employeeId, [
    "launched",
    "kept",
    "canceled",
  ]);
  expect(after[1].title_status).toBe("settled");
  expect(
    (await payablesOf(w, partnerId)).map((t) => t.description).sort(),
  ).toEqual([`Salário ${br(month(-1))}`, `Salário ${br(M)}`].sort());
});

test("J3c: undoing the termination launches the withdrawn month again (new ledger row, new payable)", async ({
  page,
}) => {
  test.setTimeout(120_000);
  const w = await ownerWorld(page, "salary-j3c");
  const { employeeId, partnerId } = await hireViaApi(w, "Helena Readmitida");
  await settledLaunches(w, employeeId, ["launched", "launched"]);
  const terminated = await call(
    w.request,
    "post",
    w.companyId,
    `/employees/${employeeId}/terminate`,
    { terminated_on: lastDayOf(-1) },
  );
  expect(terminated.status, JSON.stringify(terminated.body)).toBe(200);
  await settledLaunches(w, employeeId, ["launched", "canceled"]);
  const current = await call(
    w.request,
    "get",
    w.companyId,
    `/employees/${employeeId}`,
  );
  const undone = await call(
    w.request,
    "patch",
    w.companyId,
    `/employees/${employeeId}`,
    {
      terminated_on: null,
      version: current.body.data.version,
    },
  );
  expect(undone.status, JSON.stringify(undone.body)).toBe(200);
  await expect
    .poll(
      async () =>
        (await launches(w, employeeId))
          .map((r) => `${r.due_month}:${r.status}`)
          .sort(),
      { timeout: 30_000 },
    )
    .toEqual([`${M}:launched`, `${month(1)}:canceled`, `${month(1)}:launched`]);
  await expect
    .poll(
      async () =>
        (await payablesOf(w, partnerId)).map((t) => t.description).sort(),
      { timeout: 30_000 },
    )
    .toEqual([`Salário ${br(month(-1))}`, `Salário ${br(M)}`].sort());
});

test("J2: PJ with pay day 10 is due on the 10th (UI + API), mobile 360 employee page", async ({
  page,
}) => {
  test.setTimeout(180_000);
  const w = await ownerWorld(page, "salary-j2");
  await page.goto("/funcionarios/novo");
  await waitForHydration(page);
  await page.getByLabel("CPF ou CNPJ").fill(randomAlphanumericCnpj());
  await page.getByLabel("Nome").fill("Marcos Consultoria");
  await page.getByLabel("Celular").fill(randomMobile());
  await page.getByRole("button", { name: "Continuar" }).click();
  await page.getByRole("radio", { name: /PJ/ }).click();
  await page.getByLabel("Função").fill("Manutenção");
  await page.getByLabel("Admissão").fill(br(`${month(-3)}-01`));
  await page.getByRole("button", { name: "Continuar" }).click();
  await page.getByLabel("Salário mensal").fill("4000,00");
  await page.getByRole("combobox", { name: /Dia do pagamento/ }).click();
  await page.getByRole("option", { name: "10", exact: true }).click();
  await page.getByRole("combobox", { name: /Categoria do salário/ }).click();
  await page.getByRole("option", { name: "Salários QA" }).click();
  const first = `${M}-10`;
  const second = `${month(1)}-10`;
  await answerUnpaid(page, first < TODAY);
  await expect(page.getByText(`Vencimentos: ${br(first)} e ${br(second)}.`)).toBeVisible();
  await page.getByRole("button", { name: "Cadastrar funcionário" }).click();
  await page.waitForURL(/\/funcionarios\/[0-9a-f-]{36}$/, { timeout: 20_000 });
  const employeeId = page.url().split("/").at(-1) ?? "";
  const employee = await call(
    w.request,
    "get",
    w.companyId,
    `/employees/${employeeId}`,
  );
  expect(employee.body.data).toMatchObject({
    kind: "contractor",
    pay_day: 10,
    salary_due_rule: "fixed_day",
    salary: 400_000,
  });
  const rows = await settledLaunches(w, employeeId, ["launched", "launched"]);
  expect(rows.map((r) => [r.reference_month, r.due_on])).toEqual([
    [month(-1), first],
    [M, second],
  ]);
  const titles = await payablesOf(w, employee.body.data.partner_id);
  expect(
    titles.map((t) => t.installments?.[0]?.due_on ?? t.next_due_on).sort(),
  ).toEqual([first, second]);

  // 360 px: the list version of "Salário lançado", no horizontal scroll
  await page.setViewportSize({ width: 360, height: 800 });
  await page.goto(`/funcionarios/${employeeId}`);
  await waitForHydration(page);
  const list = page.getByRole("list", {
    name: "Salário lançado de Marcos Consultoria",
  });
  await expect(list.getByRole("listitem")).toHaveCount(2);
  await expect(list.getByText(`Vence em ${br(first)}`)).toBeVisible();
  await expect(list.getByText(`Vence em ${br(second)}`)).toBeVisible();
  await expect(page.getByText("vence no dia 10 de cada mês")).toBeVisible();
  const overflow = await page.evaluate(
    () =>
      document.documentElement.scrollWidth -
      document.documentElement.clientWidth,
  );
  expect(overflow).toBeLessThanOrEqual(0);
});

test("J4: purge refused before remove with the exact message; remove cancels unpaid months; purge then succeeds", async ({
  page,
}) => {
  test.setTimeout(120_000);
  const w = await ownerWorld(page, "salary-j4");
  const { employeeId, partnerId } = await hireViaApi(w, "Carla Removida");
  await settledLaunches(w, employeeId, ["launched", "launched"]);

  const early = await call(
    w.request,
    "post",
    w.companyId,
    `/employees/${employeeId}/purge`,
  );
  expect(early.status, JSON.stringify(early.body)).toBe(422);
  expect(early.body.error.code).toBe("employee_has_salary_launches");
  expect(early.body.error.message).toBe(PURGE_MESSAGE);

  // remove through the UI
  await page.goto(`/funcionarios/${employeeId}`);
  await waitForHydration(page);
  await page.getByRole("button", { name: "Mais ações" }).click();
  await page.getByRole("menuitem", { name: "Remover funcionário" }).click();
  await page.getByRole("button", { name: "Remover", exact: true }).click();
  await expect(page).toHaveURL(/\/funcionarios(\?.*)?$/);

  await expect
    .poll(async () => (await payablesOf(w, partnerId)).length, {
      timeout: 30_000,
    })
    .toBe(0);
  const canceled = await call(
    w.request,
    "get",
    w.companyId,
    `/employee-payments?origin=scheduled_salary&status=canceled&${RANGE}`,
  );
  expect(
    (canceled.body.data as any[]).map((p) => p.reference_month).sort(),
  ).toEqual([month(-1), M]);

  let purged: Api = { status: 0, body: null };
  await expect
    .poll(
      async () => {
        purged = await call(
          w.request,
          "post",
          w.companyId,
          `/employees/${employeeId}/purge`,
        );
        return purged.status;
      },
      { timeout: 30_000, intervals: [500, 1_000] },
    )
    .toBeLessThan(300);
  // payments stay in finance as history
  const history = await call(
    w.request,
    "get",
    w.companyId,
    `/employee-payments?origin=scheduled_salary&status=canceled&${RANGE}`,
  );
  expect(history.body.data).toHaveLength(2);
});

test("J5: permissions — Diarista only without employee_payment:read; read-only with :read; read+create edits; admission past a launched month is 422", async ({
  page,
  browser,
}) => {
  test.setTimeout(240_000);
  const w = await ownerWorld(page, "salary-j5");
  const { employeeId } = await hireViaApi(w, "Davi Permissões");
  await settledLaunches(w, employeeId, ["launched", "launched"]);
  const base = [
    "employee:create",
    "employee:read",
    "employee:update",
    "partner:read",
    "partner:create",
    "category:read",
  ];

  // M1: no employee_payment:read
  const m1 = await member(browser, w, "m1", base);
  const m1req = m1.context().request;
  await m1.goto("/funcionarios/novo");
  await waitForHydration(m1);
  await m1.getByLabel("CPF ou CNPJ").fill(randomCpf());
  await m1.getByLabel("Nome").fill("Edu Diarista");
  await m1.getByLabel("Celular").fill(randomMobile());
  await m1.getByRole("button", { name: "Continuar" }).click();
  await expect(m1.getByRole("radio", { name: /Diarista/ })).toBeVisible();
  await expect(m1.getByRole("radio", { name: /Registrado/ })).toHaveCount(0);
  await expect(m1.getByRole("radio", { name: /PJ/ })).toHaveCount(0);
  const partnerM1 = await employeePartner(w, "Fábio Proibido");
  const forbidden = await call(m1req, "post", w.companyId, "/employees", {
    partner_id: partnerM1,
    kind: "registered",
    job_title: "x",
    admitted_on: `${month(-2)}-01`,
    salary: 100_000,
    salary_category_id: w.categoryId,
  });
  expect(forbidden.status, JSON.stringify(forbidden.body)).toBe(403);
  const noSalary = await call(m1req, "post", w.companyId, "/employees", {
    partner_id: partnerM1,
    kind: "registered",
    job_title: "x",
    admitted_on: `${month(-2)}-01`,
  });
  expect(noSalary.status, JSON.stringify(noSalary.body)).toBe(403);
  const diarista = await call(m1req, "post", w.companyId, "/employees", {
    partner_id: partnerM1,
    kind: "day_laborer",
    job_title: "Colheita",
    admitted_on: `${month(-2)}-01`,
  });
  expect(diarista.status, JSON.stringify(diarista.body)).toBe(201);
  const hidden = await call(
    m1req,
    "get",
    w.companyId,
    `/employees/${employeeId}`,
  );
  expect(hidden.status).toBe(200);
  expect(hidden.body.data.salary).toBeNull();
  expect(hidden.body.data.salary_category_id).toBeNull();
  expect(
    (
      await call(
        m1req,
        "get",
        w.companyId,
        `/employees/${employeeId}/salary-launches`,
      )
    ).status,
  ).toBe(403);
  await m1.goto(`/funcionarios/${employeeId}`);
  await waitForHydration(m1);
  await expect(m1.getByText("R$ 3.000,00")).toHaveCount(0);

  // M2: :read only — sees values, cannot change them
  const m2 = await member(browser, w, "m2", [...base, "employee_payment:read"]);
  const m2req = m2.context().request;
  const seen = await call(
    m2req,
    "get",
    w.companyId,
    `/employees/${employeeId}`,
  );
  expect(seen.body.data.salary).toBe(300_000);
  const m2patch = await call(
    m2req,
    "patch",
    w.companyId,
    `/employees/${employeeId}`,
    { salary: 310_000, version: seen.body.data.version },
  );
  expect(m2patch.status, JSON.stringify(m2patch.body)).toBe(403);
  await m2.goto(`/funcionarios/${employeeId}/editar`);
  await waitForHydration(m2);
  await expect(m2.getByText("R$ 3.000,00").first()).toBeVisible();
  await expect(m2.getByRole("textbox", { name: "Salário mensal" })).toHaveCount(
    0,
  );
  await m2.goto("/funcionarios/novo");
  await waitForHydration(m2);
  await m2.getByLabel("CPF ou CNPJ").fill(randomCpf());
  await m2.getByLabel("Nome").fill("Gil Leitor");
  await m2.getByLabel("Celular").fill(randomMobile());
  await m2.getByRole("button", { name: "Continuar" }).click();
  await expect(m2.getByRole("radio", { name: /Registrado/ })).toHaveCount(0);

  // M3: read + create — edits the salary in the UI
  const m3 = await member(browser, w, "m3", [
    ...base,
    "employee_payment:read",
    "employee_payment:create",
  ]);
  const m3req = m3.context().request;
  await m3.goto(`/funcionarios/${employeeId}/editar`);
  await waitForHydration(m3);
  const salary = m3.getByRole("textbox", { name: "Salário mensal" });
  await expect(salary).toBeVisible();
  await salary.fill("3200,00");
  await m3.getByRole("button", { name: "Salvar" }).click();
  await expect
    .poll(
      async () =>
        (await call(w.request, "get", w.companyId, `/employees/${employeeId}`))
          .body.data.salary,
    )
    .toBe(320_000);
  await expect
    .poll(
      async () => (await launches(w, employeeId)).map((r) => r.amount),
      { timeout: 30_000 },
    )
    .toEqual([300_000, 320_000]);

  // moving the admission later past a launched month: 422 with the message
  const current = await call(
    m3req,
    "get",
    w.companyId,
    `/employees/${employeeId}`,
  );
  const moved = await call(
    m3req,
    "patch",
    w.companyId,
    `/employees/${employeeId}`,
    {
      admitted_on: `${M}-01`,
      version: current.body.data.version,
    },
  );
  expect(moved.status, JSON.stringify(moved.body)).toBe(422);
  expect(JSON.stringify(moved.body)).toContain(
    `O salário de ${br(month(-1))} já está nos lançamentos deste funcionário. A admissão pode ir até ${br(lastDayOf(-1))}.`,
  );
  // and M2 (no :create) may not move the admission of a salaried employee at all
  const m2move = await call(
    m2req,
    "patch",
    w.companyId,
    `/employees/${employeeId}`,
    {
      admitted_on: `${month(-2)}-15`,
      version: current.body.data.version,
    },
  );
  expect(m2move.status, JSON.stringify(m2move.body)).toBe(403);
  // the UI shows the 422 message
  await m3.goto(`/funcionarios/${employeeId}/editar`);
  await waitForHydration(m3);
  await m3.getByLabel("Admissão").fill(br(`${M}-01`));
  await m3.getByRole("button", { name: "Salvar" }).click();
  await expect(
    m3.getByText(
      `O salário de ${br(month(-1))} já está nos lançamentos deste funcionário. A admissão pode ir até ${br(lastDayOf(-1))}.`,
    ),
  ).toBeVisible();
  for (const p of [m1, m2, m3]) await p.context().close();
});

// ---- Rerun 2 (40add929 / aec86763): Erratum 4 rule 1a, the salary_permission 403 ----

async function sql(query: string): Promise<string> {
  const { execFileSync } = await import("node:child_process");
  return execFileSync("psql", [PSQL ?? "", "-Atc", query], {
    encoding: "utf8",
  }).trim();
}

async function manualSalary(
  w: World,
  partnerId: string,
  referenceMonth: string,
): Promise<string> {
  const paid = await call(
    w.request,
    "post",
    w.companyId,
    "/employee-payments",
    {
      employee_id: partnerId,
      kind: "salary",
      reference_month: referenceMonth,
      amount: 300_000,
      category_id: w.categoryId,
      due_on: TODAY,
    },
  );
  expect(paid.status, JSON.stringify(paid.body)).toBe(201);
  return paid.body.data.id as string;
}

/** A Registrado from before the salary feature: no terms, no launches (AC-26). */
async function preFeatureRegistrado(
  w: World,
  name: string,
): Promise<{ employeeId: string; partnerId: string }> {
  const partnerId = await employeePartner(w, name);
  const hired = await call(w.request, "post", w.companyId, "/employees", {
    partner_id: partnerId,
    kind: "day_laborer",
    job_title: "Operador",
    admitted_on: `${month(-3)}-03`,
  });
  expect(hired.status, JSON.stringify(hired.body)).toBe(201);
  const employeeId = hired.body.data.id as string;
  expect(
    await sql(
      `UPDATE staff.employees SET kind = 'registered' WHERE id = '${employeeId}' RETURNING kind`,
    ),
  ).toContain("registered");
  return { employeeId, partnerId };
}

async function setSalaryInTheUi(
  page: Page,
  employeeId: string,
  expectedPreview: string,
  asked = false,
): Promise<void> {
  await page.goto(`/funcionarios/${employeeId}/editar`);
  await waitForHydration(page);
  await page.getByRole("textbox", { name: "Salário mensal" }).fill("3000,00");
  await page.getByRole("combobox", { name: /Categoria do salário/ }).click();
  await page.getByRole("option", { name: "Salários QA" }).click();
  // delta 5: the edit page previews the first set too, with the month already paid by hand (E4-1)
  await answerUnpaid(page, asked);
  await expect(page.getByText(/^Vencimentos: /)).toHaveText(expectedPreview, {
    timeout: 20_000,
  });
  await page.getByRole("button", { name: "Salvar" }).click();
  await page.waitForURL(new RegExp(`/funcionarios/${employeeId}$`), {
    timeout: 20_000,
  });
}

async function autoPayments(w: World, partnerId: string): Promise<string[]> {
  const list = await call(
    w.request,
    "get",
    w.companyId,
    `/employee-payments?employee_id=${partnerId}&origin=scheduled_salary&${RANGE}`,
  );
  expect(list.status).toBe(200);
  return (list.body.data as any[])
    .map((p) => `${p.reference_month}@${p.due_on}`)
    .sort();
}

test.describe("1a: first salary on an employee already working", () => {
  test.skip(
    !PSQL,
    "Needs E2E_PSQL (the backend database URL) to make a pre-feature Registrado.",
  );

  test("existing employee whose last month was paid by hand: nothing due this month, launches start with the next one", async ({
    page,
  }) => {
    test.setTimeout(120_000);
    const w = await ownerWorld(page, "salary-1a-paid");
    const { employeeId, partnerId } = await preFeatureRegistrado(
      w,
      "Igor Pago à Mão",
    );
    await manualSalary(w, partnerId, month(-1));
    const preview = await call(
      w.request,
      "get",
      w.companyId,
      `/employees/salary-preview?kind=registered&admitted_on=${month(-3)}-03&employee_id=${employeeId}&previous_month_paid=false`,
    );
    expect(preview.status, JSON.stringify(preview.body)).toBe(200);
    expect(preview.body.data.paid_reference_month).toBe(month(-1));
    // starts next month and still keeps two open launches (Q1)
    expect((preview.body.data.months as any[]).map((m) => m.due_on)).toEqual([
      due(1),
      due(2),
    ]);

    await setSalaryInTheUi(
      page,
      employeeId,
      `Vencimentos: ${br(due(1))} e ${br(due(2))}. O salário de ${br(month(-1))} já foi pago manualmente. Os lançamentos começam pelo de ${br(M)}.`,
    );
    const rows = await settledLaunches(w, employeeId, ["launched", "launched"]);
    expect(rows.map((r) => [r.due_month, r.reference_month, r.due_on])).toEqual(
      [
        [month(1), M, due(1)],
        [month(2), month(1), due(2)],
      ],
    );
    expect(
      (await call(w.request, "get", w.companyId, `/employees/${employeeId}`))
        .body.data.salary_starts_month,
    ).toBe(month(1));
    expect(await autoPayments(w, partnerId)).toEqual([
      `${M}@${due(1)}`,
      `${month(1)}@${due(2)}`,
    ]);
    const dues = (await payablesOf(w, partnerId)).map(
      (t) => t.installments?.[0]?.due_on ?? t.next_due_on,
    );
    expect(dues).not.toContain(due(0));
    // the daily job (restart) does not backfill this month either: checked in the report (J6 rerun)
  });

  test("existing employee without that payment: this month's payable is launched with the next one", async ({
    page,
  }) => {
    test.setTimeout(120_000);
    const w = await ownerWorld(page, "salary-1a-none");
    const { employeeId, partnerId } = await preFeatureRegistrado(
      w,
      "Júlia Sem Pagamento",
    );
    // an advance (not a Salário) and a canceled manual Salário do not count
    const advance = await call(
      w.request,
      "post",
      w.companyId,
      "/employee-payments",
      {
        employee_id: partnerId,
        kind: "advance",
        reference_month: month(-1),
        amount: 5_000,
        category_id: w.categoryId,
        due_on: `${month(-1)}-20`,
      },
    );
    expect(advance.status, JSON.stringify(advance.body)).toBe(201);
    const canceledId = await manualSalary(w, partnerId, month(-1));
    const canceled = await call(
      w.request,
      "post",
      w.companyId,
      `/employee-payments/${canceledId}/cancel`,
    );
    expect(canceled.status, JSON.stringify(canceled.body)).toBe(200);
    const preview = await call(
      w.request,
      "get",
      w.companyId,
      `/employees/salary-preview?kind=registered&admitted_on=${month(-3)}-03&employee_id=${employeeId}&previous_month_paid=false`,
    );
    expect(preview.body.data.paid_reference_month).toBeNull();
    expect((preview.body.data.months as any[]).map((m) => m.due_on)).toEqual([
      due(0),
      due(1),
    ]);

    await setSalaryInTheUi(
      page,
      employeeId,
      `Vencimentos: ${br(due(0))} e ${br(due(1))}.`,
      LATE,
    );
    const rows = await settledLaunches(w, employeeId, ["launched", "launched"]);
    expect(rows.map((r) => [r.reference_month, r.due_on])).toEqual([
      [month(-1), due(0)],
      [M, due(1)],
    ]);
    expect(await autoPayments(w, partnerId)).toEqual([
      `${month(-1)}@${due(0)}`,
      `${M}@${due(1)}`,
    ]);
  });

  test("register form for a person whose last month was paid by hand: launches start next month and the form says so", async ({
    page,
  }) => {
    test.setTimeout(120_000);
    const w = await ownerWorld(page, "salary-1a-form");
    const cpf = randomCpf();
    const partnerId = await employeePartner(w, "Kátia Já Paga", cpf);
    await manualSalary(w, partnerId, month(-1));
    await page.goto("/funcionarios/novo");
    await waitForHydration(page);
    await page.getByLabel("CPF ou CNPJ").fill(cpf);
    await expect(page.getByText("Kátia Já Paga").first()).toBeVisible();
    await page.getByRole("button", { name: "Continuar" }).click();
    await page.getByRole("radio", { name: /Registrado/ }).click();
    await page.getByLabel("Função").fill("Operadora");
    await page.getByLabel("Admissão").fill(br(`${month(-2)}-01`));
    await page.getByRole("button", { name: "Continuar" }).click();
    await page.getByLabel("Salário mensal").fill("3000,00");
    await page.getByRole("combobox", { name: /Categoria do salário/ }).click();
    await page.getByRole("option", { name: "Salários QA" }).click();
    // ADR 0015 E4-1 (delta 5): the register form passes partner_id and says the month was paid by hand
    await expect(page.getByText(/^Vencimentos: /)).toHaveText(
      `Vencimentos: ${br(due(1))} e ${br(due(2))}. O salário de ${br(month(-1))} já foi pago manualmente. Os lançamentos começam pelo de ${br(M)}.`,
      { timeout: 20_000 },
    );
    await page.getByRole("button", { name: "Cadastrar funcionário" }).click();
    await page.waitForURL(/\/funcionarios\/[0-9a-f-]{36}$/, {
      timeout: 20_000,
    });
    const employeeId = page.url().split("/").at(-1) ?? "";
    await settledLaunches(w, employeeId, ["launched", "launched"]);
    expect(await autoPayments(w, partnerId)).toEqual([
      `${M}@${due(1)}`,
      `${month(1)}@${due(2)}`,
    ]);
  });
});

test("salary_permission: losing employee_payment:read mid-form shows the salary message and 'Cadastrar como Diarista'; another 403 does not", async ({
  page,
  browser,
}) => {
  test.setTimeout(180_000);
  const w = await ownerWorld(page, "salary-perm");
  const base = [
    "employee:create",
    "employee:read",
    "employee:update",
    "partner:read",
    "partner:create",
    "category:read",
  ];
  const full = [...base, "employee_payment:read", "employee_payment:create"];

  // API: the reason travels on the 403 only for a missing employee_payment:*
  const { page: apiMember, memberId: apiMemberId } = await memberWithId(
    browser,
    w,
    "perm-api",
    base,
  );
  const partner = await employeePartner(w, "Lia Api");
  const refused = await call(
    apiMember.context().request,
    "post",
    w.companyId,
    "/employees",
    {
      partner_id: partner,
      kind: "registered",
      job_title: "x",
      admitted_on: `${month(-2)}-01`,
      salary: 100_000,
      salary_category_id: w.categoryId,
    },
  );
  expect(refused.status).toBe(403);
  expect(refused.body.error.code).toBe("forbidden");
  expect(refused.body.error.reason).toBe("salary_permission");
  const noCreate = await call(
    w.request,
    "patch",
    w.companyId,
    `/members/${apiMemberId}`,
    { permissions: ["employee:read", "partner:read"] },
  );
  expect(noCreate.status, JSON.stringify(noCreate.body)).toBe(200);
  const plain = await call(
    apiMember.context().request,
    "post",
    w.companyId,
    "/employees",
    {
      partner_id: partner,
      kind: "day_laborer",
      job_title: "x",
      admitted_on: `${month(-2)}-01`,
    },
  );
  expect(plain.status).toBe(403);
  expect(plain.body.error.reason ?? null).toBeNull();
  await apiMember.context().close();

  // UI: the member starts a Registrado with read + create, then loses :read before saving
  const { page: m, memberId } = await memberWithId(browser, w, "perm-ui", full);
  const fillRegistrado = async (name: string) => {
    await m.goto("/funcionarios/novo");
    await waitForHydration(m);
    await m.getByLabel("CPF ou CNPJ").fill(randomCpf());
    await m.getByLabel("Nome").fill(name);
    await m.getByLabel("Celular").fill(randomMobile());
    await m.getByRole("button", { name: "Continuar" }).click();
    await m.getByRole("radio", { name: /Registrado/ }).click();
    await m.getByLabel("Função").fill("Operador");
    await m.getByLabel("Admissão").fill(br(`${month(-2)}-01`));
    await m.getByRole("button", { name: "Continuar" }).click();
    await m.getByLabel("Salário mensal").fill("2000,00");
    await m.getByRole("combobox", { name: /Categoria do salário/ }).click();
    await m.getByRole("option", { name: "Salários QA" }).click();
    await expect(m.getByText(/^Vencimentos: /)).toBeVisible({ timeout: 20_000 });
  };
  await fillRegistrado("Mauro Perdeu Acesso");
  const revoked = await call(
    w.request,
    "patch",
    w.companyId,
    `/members/${memberId}`,
    {
      permissions: full.filter((p) => p !== "employee_payment:read"),
    },
  );
  expect(revoked.status, JSON.stringify(revoked.body)).toBe(200);
  await m.getByRole("button", { name: "Cadastrar funcionário" }).click();
  await expect(
    m.getByText("Você não tem mais permissão para informar o salário.", {
      exact: false,
    }),
  ).toBeVisible();
  const diarista = m.getByRole("button", { name: "Cadastrar como Diarista" });
  await expect(diarista).toBeVisible();
  await diarista.click();
  await expect(m.getByRole("radio", { name: /Diarista/ })).toBeChecked();
  await m
    .getByRole("button", { name: /Cadastrar funcionário|Continuar/ })
    .last()
    .click();
  await m.waitForURL(/\/funcionarios\/[0-9a-f-]{36}$/, { timeout: 20_000 });
  const saved = await call(
    w.request,
    "get",
    w.companyId,
    `/employees/${m.url().split("/").at(-1)}`,
  );
  expect(saved.body.data).toMatchObject({ kind: "day_laborer", salary: null });

  // a 403 without the salary reason (employee:create gone): no Diarista button
  const restored = await call(
    w.request,
    "patch",
    w.companyId,
    `/members/${memberId}`,
    { permissions: full },
  );
  expect(restored.status).toBe(200);
  await fillRegistrado("Nina Sem Cadastro");
  const noEmployeeCreate = await call(
    w.request,
    "patch",
    w.companyId,
    `/members/${memberId}`,
    {
      permissions: full.filter((p) => p !== "employee:create"),
    },
  );
  expect(noEmployeeCreate.status).toBe(200);
  await m.getByRole("button", { name: "Cadastrar funcionário" }).click();
  await expect(
    m.getByText("Você não tem permissão para cadastrar funcionários."),
  ).toBeVisible();
  await expect(
    m.getByRole("button", { name: "Cadastrar como Diarista" }),
  ).toHaveCount(0);
  await m.context().close();
});
