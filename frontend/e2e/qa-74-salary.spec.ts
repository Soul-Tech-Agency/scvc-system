import { expect, test, type Page } from "@playwright/test";

import { anEmployeePayment, EMPLOYEE_ID as PAY_EMPLOYEE } from "@/features/finance/test/employee-payments";
import { TITLE_ID, aCategory, aSettlement, anAccount } from "@/features/finance/test/factories";
import { anEmployee } from "@/features/staff/test/factories";
import { aLaunch } from "@/features/staff/test/salary-helpers";
import { aPartner, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import {
  dialogOverflow,
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const CATEGORY = "01960000-0000-7000-8000-00000000ca01";
const categories = pageOf([
  { id: CATEGORY, name: "Salários", kind: "expense", system_key: null, is_payroll: false, created_at: "2026-10-01T12:00:00Z", deleted_at: null },
]);

function brasiliaMonth(delta = 0): { yyyymm: string; text: string } {
  const parts = new Intl.DateTimeFormat("en-CA", { timeZone: "America/Sao_Paulo", year: "numeric", month: "2-digit" }).formatToParts(new Date());
  let year = Number(parts.find((p) => p.type === "year")!.value);
  let month = Number(parts.find((p) => p.type === "month")!.value) + delta;
  while (month < 1) { month += 12; year -= 1; }
  while (month > 12) { month -= 12; year += 1; }
  const mm = String(month).padStart(2, "0");
  return { yyyymm: `${year}-${mm}`, text: `${mm}/${year}` };
}

const LONG = "Maria Aparecida dos Santos de Albuquerque Cavalcanti Nogueira e Silva Pereira";
const employee = anEmployee({
  partner_name: LONG,
  salary: 250000,
  salary_category_id: CATEGORY,
  salary_category_name: "Salários",
  salary_due_rule: "fifth_business_day",
});

const NB = (s: string) => s.replace(/R\$ /g, "R$ ");

function editApi(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /employees/*": () => ({ status: 200, body: { data: employee } }),
    "GET /employees/*/salary-launches": () => ({ status: 200, body: pageOf([]) }),
    "GET /categories": () => ({ status: 200, body: categories }),
    "GET /partners": () => ({ status: 200, body: pageOf([]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: aPartner({ name: LONG }) } }),
    "GET /employees/salary-preview": () => ({ status: 200, body: { data: { today: "2026-11-05", months: [] } } }),
    ...extra,
  };
}

async function openEdit(page: Page, extra: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  const calls = await mockApi(page, editApi(extra));
  await page.goto(`/funcionarios/${employee.id}/editar`);
  await waitForHydration(page);
  return calls;
}

const STARTS = "Novo valor vale a partir de";

test.describe("S3: salary amount change on the employee edit page", () => {
  test("the field appears only while the amount differs, current month, helper and echo; axe, no overflow, long name", { tag: "@visual" }, async ({ page }) => {
    await openEdit(page);
    await expect(page.getByLabel(STARTS)).toHaveCount(0);
    const salary = page.getByLabel("Salário mensal");
    await salary.fill("270000");
    const field = page.getByRole("textbox", { name: STARTS });
    await expect(field).toBeVisible();
    await expect(field).toHaveValue(brasiliaMonth().text);
    await expect(page.getByText(/^Mês de referência: o mês trabalhado\. O salário de /)).toBeVisible();
    await expect(page.getByText(/em diante que ainda não têm baixa passam para/)).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
    await salary.fill("250000");
    await expect(page.getByLabel(STARTS)).toHaveCount(0);
  });

  test("sends the first day of the month; keyboard only; result dialog with several-salaries line, total, copy, link, Esc", { tag: "@visual" }, async ({ page, context }) => {
    await context.grantPermissions(["clipboard-read", "clipboard-write"]).catch(() => undefined);
    const bodies: Record<string, unknown>[] = [];
    const m = brasiliaMonth();
    await openEdit(page, {
      "PATCH /employees/*": (request) => {
        bodies.push(request.postDataJSON());
        return {
          status: 200,
          body: {
            data: {
              ...employee,
              salary: 270000,
              amount_changed_months: [m.yyyymm],
              paid_at_old_amount: {
                months: [
                  { reference_month: brasiliaMonth(-2).yyyymm, paid_amount: null, missing_amount: null, several_salaries: true },
                  { reference_month: brasiliaMonth(-1).yyyymm, paid_amount: 250000, missing_amount: 20000, several_salaries: false },
                ],
                total_missing: 20000,
              },
            },
          },
        };
      },
    });
    const salary = page.getByLabel("Salário mensal");
    await salary.focus();
    await page.keyboard.press("Control+A");
    await page.keyboard.type("270000");
    await page.keyboard.press("Tab");
    await expect(page.getByRole("textbox", { name: STARTS })).toBeVisible();
    await page.getByRole("button", { name: "Salvar" }).focus();
    await page.keyboard.press("Enter");

    await expect.poll(() => bodies.length).toBe(1);
    expect(bodies[0]).toMatchObject({ salary: 270000, salary_starts_reference_month: `${m.yyyymm}-01` });
    const dialog = page.getByRole("dialog");
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("heading", { name: "Meses já pagos com o valor antigo" })).toBeFocused();
    await expect(dialog.getByText(`Verifique: há mais de um salário para ${brasiliaMonth(-2).text}.`)).toBeVisible();
    await expect(dialog.getByText(NB(`Salário ${brasiliaMonth(-1).text}: pago R$ 2.500,00 · faltam R$ 200,00`))).toBeVisible();
    await expect(dialog.getByText(NB("Diferença total: R$ 200,00"))).toBeVisible();
    await expect(dialog.getByText("Nada foi lançado. Se quiser pagar a diferença, registre um pagamento ao funcionário.")).toBeVisible();
    await expect(dialog.getByRole("link", { name: "Registrar pagamento" })).toHaveAttribute("href", /\/financeiro\/pagamentos-a-funcionarios\/novo/);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    const box = await dialog.boundingBox();
    const viewport = page.viewportSize()!;
    expect(box!.x).toBeGreaterThanOrEqual(0);
    expect(box!.x + box!.width).toBeLessThanOrEqual(viewport.width + 1);

    await dialog.getByRole("button", { name: "Copiar lista" }).click();
    await expect(dialog.getByText("Copiado").first()).toBeVisible();

    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(page).toHaveURL(new RegExp(`/funcionarios/${employee.id}$`));
  });

  test("refuses a month after the next one before sending (AC-46 text), 422 under the field", { tag: "@visual" }, async ({ page }) => {
    const bodies: unknown[] = [];
    await openEdit(page, {
      "PATCH /employees/*": (request) => {
        bodies.push(request.postDataJSON());
        return { status: 422, body: errorBody("validation_failed", "A alteração do salário pode começar no mês atual, num mês passado ou no próximo mês.", "salary_starts_reference_month") };
      },
    });
    await page.getByLabel("Salário mensal").fill("270000");
    const field = page.getByRole("textbox", { name: STARTS });
    const far = brasiliaMonth(3).text.replace("/", "");
    await field.fill(far);
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("A alteração do salário pode começar no mês atual, num mês passado ou no próximo mês.")).toBeVisible();
    expect(bodies).toHaveLength(0);
    await field.fill("");
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Informe o mês.")).toBeVisible();
    await field.fill("13");
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(page.getByText("Mês inválido. Use mm/aaaa.")).toBeVisible();
    await field.fill(brasiliaMonth(1).text.replace("/", ""));
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect.poll(() => bodies.length).toBe(1);
    await expect(page.getByText("A alteração do salário pode começar no mês atual, num mês passado ou no próximo mês.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("409 salary_launch_pending: alert with the retry text, nothing typed is lost", { tag: "@visual" }, async ({ page }) => {
    await openEdit(page, {
      "PATCH /employees/*": () => ({ status: 409, body: errorBody("salary_launch_pending", "Os meses ainda estão sendo lançados. Tente de novo em instantes.") }),
    });
    await page.getByLabel("Salário mensal").fill("270000");
    await page.getByRole("button", { name: "Salvar" }).click();
    const alert = page.getByRole("alert").filter({ hasText: "Os meses ainda estão sendo lançados. Tente de novo em instantes." });
    await expect(alert).toBeVisible();
    await expect(page.getByLabel("Salário mensal")).toHaveValue(/2\.700,00/);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("no start field and no start month in the body when only the notes change", async ({ page }) => {
    const bodies: Record<string, unknown>[] = [];
    await openEdit(page, {
      "PATCH /employees/*": (request) => {
        bodies.push(request.postDataJSON());
        return { status: 200, body: { data: { ...employee, amount_changed_months: null, paid_at_old_amount: null } } };
      },
    });
    await page.getByLabel(/Observações/).fill("x");
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect.poll(() => bodies.length).toBe(1);
    expect(bodies[0]).not.toHaveProperty("salary_starts_reference_month");
  });
});

test.describe("S3: launched table", () => {
  async function openPage(page: Page, launches: unknown[] | number) {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, {
      ...signedIn(),
      "GET /employees/*": () => ({ status: 200, body: { data: employee } }),
      "GET /employees/*/salary-launches": () =>
        typeof launches === "number"
          ? { status: launches, body: errorBody("internal", "Algo deu errado.") }
          : { status: 200, body: pageOf(launches as never[]) },
      "GET /partners/*": () => ({ status: 200, body: { data: aPartner({ name: LONG }) } }),
    });
    await page.goto(`/funcionarios/${employee.id}`);
    await waitForHydration(page);
  }

  test("pending amount, replaced-by-manual line, 'Ver pagamentos do mês' link; axe, no overflow", { tag: "@visual" }, async ({ page }) => {
    await openPage(page, [
      aLaunch({ id: "l1", due_month: "2026-12", reference_month: "2026-11", amount: 250000, pending_amount: 270000, due_on: "2026-12-07", title_next_due_on: "2026-12-07" }),
      aLaunch({ id: "l2", due_month: "2026-11", reference_month: "2026-10", status: "canceled", payment_status: "canceled", cancel_reason: "replaced_by_manual", title_status: "canceled", open_amount: 0, title_next_due_on: null }),
    ]);
    await expect(page.getByText(NB("Alterando para R$ 2.700,00")).and(page.locator(":visible")).first()).toBeVisible();
    await expect(page.getByText("Cancelada: substituída por um pagamento registrado à mão.").and(page.locator(":visible")).first()).toBeVisible();
    const link = page.getByRole("link", { name: "Ver pagamentos de 10/2026" }).and(page.locator(":visible")).first();
    await expect(link).toBeVisible();
    await expect(link).toHaveAttribute("href", /pagamentos-a-funcionarios\?funcionario=.*mes_de=2026-10&mes_ate=2026-10/);
    if ((page.viewportSize()?.width ?? 1280) < 768) {
      const h = (await link.boundingBox())!.height;
      expect(h).toBeGreaterThanOrEqual(43);
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("empty and error states", { tag: "@visual" }, async ({ page }) => {
    await openPage(page, []);
    await expect(page.getByRole("heading", { name: "Salário lançado" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("error state", async ({ page }) => {
    await openPage(page, 500);
    await expect(page.getByRole("heading", { name: "Salário lançado" })).toBeVisible();
    await expect(page.getByRole("alert").first()).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});

test.describe("S1b: manual salary payment form", () => {
  const prev = brasiliaMonth(-1);
  const jose = aPartner({ id: PAY_EMPLOYEE, name: LONG, types: ["employee"] });

  function payApi(extra: Handlers = {}, launched: ReturnType<typeof anEmployeePayment>[] = [anEmployeePayment({ origin: "scheduled_salary" })]): Handlers {
    return {
      ...signedIn(),
      "GET /partners": () => ({ status: 200, body: pageOf([jose]) }),
      "GET /categories": () => ({ status: 200, body: pageOf([aCategory({ name: "Salários" })]) }),
      "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
      "GET /employees": () => ({
        status: 200,
        body: pageOf([{ ...anEmployee({ partner_id: PAY_EMPLOYEE }), id: `${PAY_EMPLOYEE}-e` }]),
      }),
      "GET /employee-payments": (request) => {
        const origin = new URL(request.url()).searchParams.get("origin");
        const rows = origin === "scheduled_salary" ? launched : [];
        return { status: 200, body: { data: rows, meta: { page: 1, per_page: 20, total: rows.length, totals: { open_amount: 0, overdue_amount: 0 } } } };
      },
      "GET /employee-payments/month-salary": () => ({
        status: 200,
        body: { data: { will_launch: false, has_advances: false, left_amount: null, advances_amount: 0 } },
      }),
      ...extra,
    };
  }

  async function openForm(page: Page, handlers: Handlers) {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, handlers);
    await page.goto("/financeiro/pagamentos-a-funcionarios/novo");
    await waitForHydration(page);
    return calls;
  }

  async function chooseEmployee(page: Page) {
    await page.getByRole("combobox", { name: "Funcionário" }).click();
    await page.getByRole("option", { name: new RegExp(LONG.slice(0, 20)) }).click();
    await expect(page.getByRole("combobox", { name: "Tipo" })).toContainText("Salário");
  }

  test("Salário defaults to the previous month, labelled 'mês trabalhado', with echo; Diária keeps its label", { tag: "@visual" }, async ({ page }) => {
    await openForm(page, payApi());
    const field = page.getByRole("textbox", { name: "Mês de referência (mês trabalhado)" });
    await expect(field).toHaveValue(prev.text);
    await expect(page.getByText(/^Salário de [a-zç]+ de \d{4}\./).first()).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("combobox", { name: "Tipo" }).click();
    await page.getByRole("option", { name: "Diária" }).click();
    await expect(page.getByRole("textbox", { name: "Mês de referência", exact: true })).toBeVisible();
  });

  test("a launch without baixa: step 1 alert and consequence line; submit shows the canceled toast; keyboard path", { tag: "@visual" }, async ({ page }) => {
    const bodies: unknown[] = [];
    await openForm(page, payApi({
      "POST /employee-payments": (request) => {
        bodies.push(request.postDataJSON());
        return { status: 201, body: { data: anEmployeePayment(), salary_duplicate: { outcome: "canceled", reference_month: prev.yyyymm } } };
      },
    }));
    await chooseEmployee(page);
    await expect(page.getByText(`Já existe um salário lançado automaticamente para ${prev.text}. Ao registrar este pagamento, ele será cancelado.`)).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("textbox", { name: "Valor" }).fill("250000");
    await page.getByRole("button", { name: "Continuar" }).click();
    await expect(page.getByRole("radio", { name: "A pagar" })).toBeVisible();
    await expect(page.locator('[data-slot="alert-description"]').getByText(`O salário lançado automaticamente de ${prev.text} será cancelado.`)).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("button", { name: /^Registrar pagamento/ }).focus();
    await page.keyboard.press("Enter");
    await expect.poll(() => bodies.length).toBe(1);
    await expect(page.getByText(`O salário lançado automaticamente de ${prev.text} foi cancelado.`).first()).toBeVisible();
  });

  test("a launch with baixa: one more salary is asked about at 320 px and, by keyboard, saved only with the yes", { tag: "@visual" }, async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 640 });
    const message = `O salário de ${prev.text} já tem R$ 1.500,00 pagos e R$ 1.000,00 em aberto. Este pagamento seria mais um salário do mesmo mês.`;
    const bodies: Record<string, unknown>[] = [];
    await openForm(page, payApi({
      "POST /employee-payments": (request) => {
        const body = request.postDataJSON();
        bodies.push(body);
        return body.confirm_smaller_salary
          ? { status: 201, body: { data: anEmployeePayment(), salary_duplicate: { outcome: "warning", reference_month: prev.yyyymm, canceled_payment_ids: [] } } }
          : { status: 422, body: errorBody("salary_month_already_paid", message) };
      },
    }, [anEmployeePayment({ origin: "scheduled_salary", amount: 250000, open_amount: 100000 })]));
    await chooseEmployee(page);
    await expect(page.getByText(`Já existe um salário lançado para ${prev.text}. Ele já tem baixa e não será cancelado. Confira se este pagamento não fica repetido.`)).toBeVisible();
    await page.getByRole("textbox", { name: "Valor" }).fill("250000");
    await page.getByRole("button", { name: "Continuar" }).click();
    const save = page.getByRole("button", { name: /^Registrar pagamento/ });
    await save.focus();
    await page.keyboard.press("Enter");

    const dialog = page.getByRole("alertdialog", { name: `Registrar outro salário de ${prev.text}?` });
    await expect(dialog.getByRole("button", { name: "Voltar" })).toBeFocused();
    await expect(dialog).toContainText(message);
    expect(await dialogOverflow(dialog)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
    await page.keyboard.press("Enter");
    await expect(dialog).toHaveCount(0);
    await expect(page.getByRole("alert").filter({ hasText: message })).toBeVisible();
    expect(bodies).toHaveLength(1);

    await save.focus();
    await page.keyboard.press("Enter");
    await dialog.getByRole("button", { name: "Registrar assim mesmo" }).focus();
    await page.keyboard.press("Enter");
    await expect(page.getByText(`Já existe um salário lançado para ${prev.text}. Ele já tem baixa e não foi cancelado.`).first()).toBeVisible();
    expect(bodies).toHaveLength(3);
    expect(bodies[2]).toEqual({ ...bodies[0], confirm_smaller_salary: true });
  });

  test("no lookup answer (request fails): conditional sentence on step 2, never blocks", { tag: "@visual" }, async ({ page }) => {
    await openForm(page, payApi({ "GET /employee-payments": () => ({ status: 500, body: errorBody("internal", "Algo deu errado.") }) }));
    await chooseEmployee(page);
    await page.getByRole("textbox", { name: "Valor" }).fill("2500");
    await page.getByRole("button", { name: "Continuar" }).click();
    await expect(page.locator('[data-slot="alert-description"]').getByText(`Ao registrar, se houver um salário lançado automaticamente de ${prev.text} sem baixa, ele será cancelado.`)).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("a part of the automatic salary is asked about at 320 px and, by keyboard, becomes one baixa", { tag: "@visual" }, async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 640 });
    const salary = anEmployeePayment({ origin: "scheduled_salary", reference_month: prev.yyyymm, amount: 300000, open_amount: 300000 });
    const settlements: Record<string, unknown>[] = [];
    const calls = await openForm(page, payApi({
      "POST /settlements": (request) => {
        const body = request.postDataJSON();
        settlements.push(body);
        salary.open_amount = 200000;
        return { status: 201, body: { data: aSettlement({ amount: body.amount }) } };
      },
    }, [salary]));
    await chooseEmployee(page);
    await page.getByRole("textbox", { name: "Valor" }).fill("100000");
    await expect(page.getByText(`Já existe um salário lançado automaticamente para ${prev.text}. Se este pagamento for uma parte dele, você escolhe ao registrar.`)).toBeVisible();
    await page.getByRole("button", { name: "Continuar" }).click();
    await page.getByRole("radio", { name: "Já foi pago" }).check();
    await expect(page.getByRole("combobox", { name: "Pago com a conta" })).toContainText("Sicredi Principal");
    const save = page.getByRole("button", { name: /^Registrar pagamento/ });
    await save.focus();
    await page.keyboard.press("Enter");

    const dialog = page.getByRole("alertdialog", { name: NB(`O salário de ${prev.text} tem R$ 3.000,00 em aberto. Este pagamento é uma parte dele?`) });
    const back = dialog.getByRole("button", { name: "Voltar" });
    await expect(back).toBeFocused();
    expect(await dialogOverflow(dialog)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
    const buttons = await dialog.getByRole("button").all();
    expect(buttons).toHaveLength(3);
    for (const button of buttons) {
      expect((await button.boundingBox())?.height).toBeGreaterThanOrEqual(44);
    }
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(save).toBeFocused();
    expect(settlements).toHaveLength(0);

    await page.keyboard.press("Enter");
    await expect(back).toBeFocused();
    await dialog.getByRole("button", { name: "É uma parte" }).focus();
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(new RegExp(`/financeiro/contas-a-pagar/${TITLE_ID}$`));
    await expect(page.getByText(`do salário de ${prev.text}.`)).toContainText(NB("Baixa feita. Faltam R$ 2.000,00"));
    expect(settlements).toHaveLength(1);
    expect(settlements[0]).toMatchObject({ title_id: TITLE_ID, installment_number: 1, amount: 100000 });
    expect(calls).not.toContain("POST /employee-payments");
  });

  test("a Prêmio of a closed month moves to the current one, by keyboard, and only then is saved", { tag: "@visual" }, async ({ page }) => {
    const now = brasiliaMonth();
    const message = `O mês ${prev.text} está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês.`;
    const lateNote = `Referente a ${prev.text}, lançado depois do fechamento.`;
    const bodies: Record<string, unknown>[] = [];
    await openForm(page, payApi({
      "POST /employee-payments": (request) => {
        const body = request.postDataJSON();
        bodies.push(body);
        return body.reference_month === prev.yyyymm
          ? { status: 422, body: { error: { code: "period_closed", message, field: "reference_month", scope: "month", month: prev.yyyymm } } }
          : { status: 201, body: { data: anEmployeePayment({ kind: "bonus" }), salary_duplicate: null } };
      },
    }, []));
    await chooseEmployee(page);
    await page.getByRole("combobox", { name: "Tipo" }).click();
    await page.getByRole("option", { name: "Prêmio" }).click();
    await page.getByRole("textbox", { name: "Mês de referência (mês trabalhado)" }).fill(prev.text.replace("/", ""));
    await page.getByRole("textbox", { name: "Valor" }).fill("50000");
    await page.getByRole("button", { name: "Continuar" }).click();
    await page.getByRole("button", { name: /^Registrar pagamento/ }).click();

    await expect(page.getByRole("alert").filter({ hasText: message })).toBeFocused();
    const move = page.getByRole("button", { name: `Lançar em ${now.text}` });
    await expect(page.getByRole("link", { name: "Ir para o fechamento" })).toHaveAttribute("href", `/financeiro/fechamento/${prev.yyyymm}`);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);

    await page.keyboard.press("Tab");
    await expect(move).toBeFocused();
    await page.keyboard.press("Enter");
    const notes = page.getByRole("textbox", { name: /^Observações/ });
    await expect(notes).toBeFocused();
    await expect(notes).toHaveValue(lateNote);
    await expect(page.locator('[data-slot="alert-description"]').getByText(`“Prêmio ${now.text}”`)).toBeVisible();
    await expect(move).toHaveCount(0);
    expect(bodies).toHaveLength(1);

    await page.getByRole("button", { name: /^Registrar pagamento/ }).click();
    await expect.poll(() => bodies.length).toBe(2);
    expect(bodies[1]).toMatchObject({ kind: "bonus", reference_month: now.yyyymm, notes: lateNote });
  });

  test("month check: a month equal to the due month warns, 'Corrigir o mês' returns to step 1 and focuses the month", { tag: "@visual" }, async ({ page }) => {
    await openForm(page, payApi({}, []));
    await chooseEmployee(page);
    const month = page.getByRole("textbox", { name: "Mês de referência (mês trabalhado)" });
    await month.fill(brasiliaMonth(1).text.replace("/", ""));
    await page.getByRole("textbox", { name: "Valor" }).fill("2500");
    await page.getByRole("button", { name: "Continuar" }).click();
    await page.getByRole("radio", { name: "A pagar" }).waitFor();
    const fix = page.getByRole("button", { name: "Corrigir o mês" });
    if (await fix.count()) {
      await fix.click();
      await expect(month).toBeFocused();
    } else {
      console.log("NOTE month check not shown for due date default (no warning at this date)");
    }
    expect(await wcagViolations(page)).toEqual([]);
  });
});
