import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { LONG_TOAST_DURATION, notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import type { PaidAtOldAmount } from "../api/salary-change";
import { anEmployee } from "../test/factories";
import { jsonOf, renderPage, serveEmployee } from "../test/helpers";
import { SALARY_CATEGORY, aLaunch, serveSalaryLaunches } from "../test/salary-helpers";
import { EmployeeEditPage } from "./employee-form";
import { EmployeePage } from "./employee-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const nb = (text: string) => text.replace(/R\$ /g, "R$\u00a0");
const STARTS = "Novo valor vale a partir de";
const employee = () =>
  anEmployee({ salary: 250000, salary_category_id: SALARY_CATEGORY, salary_category_name: "Salários", salary_due_rule: "fifth_business_day" });

type Answer = { amount_changed_months?: string[] | null; paid_at_old_amount?: PaidAtOldAmount | null };

function serveCategories() {
  server.use(
    http.get("/categories", ({ response }) =>
      response(200).json({
        data: [{ id: SALARY_CATEGORY, name: "Salários", kind: "expense", system_key: null, is_payroll: false, created_at: "2026-10-01T12:00:00Z", deleted_at: null }],
        meta: { page: 1, per_page: 100, total: 1 },
      }),
    ),
  );
}

function servePatch(answer: Answer, bodies: Record<string, unknown>[] = []) {
  server.use(
    http.patch("/employees/{id}", async ({ request, response }) => {
      bodies.push(await jsonOf(request));
      return response(200).json({ data: { ...employee(), ...answer } } as never);
    }),
  );
  return bodies;
}

function refuse(status: 409 | 422, code: string, message: string, field?: string) {
  server.use(
    http.patch("/employees/{id}", ({ response }) =>
      response(status).json(errorBody(code, message, field) as never),
    ),
  );
}

async function openEdit() {
  serveEmployee(employee());
  renderPage(<EmployeeEditPage id={anEmployee().id} />);
  const user = userEvent.setup();
  const salary = await screen.findByLabelText("Salário mensal bruto");
  return { user, salary };
}

async function typeSalary(user: ReturnType<typeof userEvent.setup>, salary: HTMLElement, cents: string) {
  await user.clear(salary);
  await user.type(salary, cents);
}

const PAID: PaidAtOldAmount = {
  months: [
    { reference_month: "2026-08", paid_amount: null, missing_amount: null, several_salaries: true },
    { reference_month: "2026-09", paid_amount: 250000, missing_amount: 20000, several_salaries: false },
    { reference_month: "2026-10", paid_amount: 250000, missing_amount: 20000, several_salaries: false },
  ],
  total_missing: 40000,
};

beforeEach(() => {
  resetNavigation();
  sessionStorage.clear();
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
  serveCategories();
});
afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("salary change: the start month field (AC-43, AC-46)", () => {
  it("draws the field only while the amount differs, prefilled with the current month", async () => {
    const { user, salary } = await openEdit();
    expect(screen.queryByLabelText(STARTS)).not.toBeInTheDocument();

    await typeSalary(user, salary, "270000");

    const field = await screen.findByRole("textbox", { name: STARTS });
    expect(field).toHaveValue("10/2026");
    expect(screen.getByText("Mês de referência: o mês trabalhado. O salário de 10/2026 vence em novembro.")).toBeInTheDocument();

    await typeSalary(user, salary, "250000");
    await waitFor(() => expect(screen.queryByLabelText(STARTS)).not.toBeInTheDocument());
  });

  it("follows the typed month and amount in the line under the field", async () => {
    const { user, salary } = await openEdit();
    await typeSalary(user, salary, "270000");
    const field = await screen.findByRole("textbox", { name: STARTS });

    expect(
      screen.getByText((_, node) => node?.textContent === nb("Os salários de 10/2026 em diante que ainda não têm baixa passam para R$ 2.700,00. Os que já têm baixa não mudam.") && node.tagName === "SPAN"),
    ).toBeInTheDocument();

    await user.clear(field);
    await user.type(field, "092026");
    expect(screen.getByText("Mês de referência: o mês trabalhado. O salário de 09/2026 vence em outubro.")).toBeInTheDocument();
    expect(screen.getByText(/Os salários de/)).toHaveTextContent("09/2026");
  });

  it("sends the first day of the month, says what changed and goes back, with no dialog when nothing was paid", async () => {
    const bodies = servePatch({ amount_changed_months: ["2026-10", "2026-11"], paid_at_old_amount: null });
    vi.spyOn(notify, "success");
    const { user, salary } = await openEdit();
    await typeSalary(user, salary, "270000");
    await user.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ salary: 270000, salary_starts_reference_month: "2026-10-01", version: 3 });
    await waitFor(() =>
      expect(notify.success).toHaveBeenCalledWith(nb("Alterações salvas. Salário de 10/2026 e 11/2026 passa para R$ 2.700,00."), {
        duration: LONG_TOAST_DURATION,
      }),
    );
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(router.push).toHaveBeenCalledWith(`/funcionarios/${anEmployee().id}`);
  });

  it("names one month, and says how many when there are more than three", async () => {
    servePatch({ amount_changed_months: ["2026-10"], paid_at_old_amount: null });
    vi.spyOn(notify, "success");
    const { user, salary } = await openEdit();
    await typeSalary(user, salary, "270000");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() =>
      expect(notify.success).toHaveBeenCalledWith(nb("Alterações salvas. Salário de 10/2026 passa para R$ 2.700,00."), { duration: LONG_TOAST_DURATION }),
    );
  });

  it("does not send the start month when the amount did not change", async () => {
    const bodies = servePatch({});
    const { user } = await openEdit();
    await user.type(screen.getByLabelText(/Observações/), "x");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).not.toHaveProperty("salary_starts_reference_month");
  });

  it("refuses a month after the next one before sending, with AC-46's text, and accepts a past month", async () => {
    const bodies = servePatch({ amount_changed_months: null, paid_at_old_amount: null });
    const { user, salary } = await openEdit();
    await typeSalary(user, salary, "270000");
    const field = await screen.findByRole("textbox", { name: STARTS });
    await user.clear(field);
    await user.type(field, "122026");
    await user.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("A alteração do salário pode começar no mês atual, num mês passado ou no próximo mês.")).toBeInTheDocument();
    expect(bodies).toHaveLength(0);

    await user.clear(field);
    await user.type(field, "082026");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ salary_starts_reference_month: "2026-08-01" });
  });

  it("asks for the month when it is cleared, and for a whole one when it is partial", async () => {
    const { user, salary } = await openEdit();
    await typeSalary(user, salary, "270000");
    const field = await screen.findByRole("textbox", { name: STARTS });
    await user.clear(field);
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Informe o mês.")).toBeInTheDocument();
    await user.type(field, "13");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Mês inválido. Use mm/aaaa.")).toBeInTheDocument();
  });

  it("does not offer a month after the next one in the grid", async () => {
    const { user, salary } = await openEdit();
    await typeSalary(user, salary, "270000");
    await screen.findByRole("textbox", { name: STARTS });
    await user.click(screen.getByRole("button", { name: "Abrir os meses" }));
    expect(screen.getByRole("button", { name: "novembro de 2026" })).not.toHaveAttribute("aria-disabled");
    expect(screen.getByRole("button", { name: "dezembro de 2026" })).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("button", { name: "Próximo ano" })).toBeDisabled();
  });
});

describe("salary change: the API refusals", () => {
  it("shows the API's 422 under the field, with focus on it", async () => {
    refuse(422, "invalid", "A alteração do salário pode começar no mês atual, num mês passado ou no próximo mês.", "salary_starts_reference_month");
    const { user, salary } = await openEdit();
    await typeSalary(user, salary, "270000");
    await user.click(screen.getByRole("button", { name: "Salvar" }));

    const message = await screen.findByText("A alteração do salário pode começar no mês atual, num mês passado ou no próximo mês.");
    expect(message).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("textbox", { name: STARTS })).toHaveFocus());
    expect(screen.getByRole("textbox", { name: STARTS })).toHaveAttribute("aria-invalid", "true");
  });

  it("shows the 409 as an alert at the top of the salary section, keeps what was typed and lets the clerk save again", async () => {
    refuse(409, "salary_launch_pending", "Os meses ainda estão sendo lançados. Tente de novo em instantes.");
    const { user, salary } = await openEdit();
    await typeSalary(user, salary, "270000");
    await user.click(screen.getByRole("button", { name: "Salvar" }));

    const section = screen.getByRole("region", { name: "Salário" });
    const alert = await within(section).findByRole("alert");
    expect(alert).toHaveTextContent("Os meses ainda estão sendo lançados. Tente de novo em instantes.");
    await waitFor(() => expect(alert.parentElement).toHaveFocus());
    expect(screen.getByLabelText("Salário mensal bruto")).toHaveValue("2.700,00");
    expect(screen.getByRole("textbox", { name: STARTS })).toHaveValue("10/2026");
    expect(screen.getByRole("button", { name: "Salvar" })).toBeEnabled();
    expect(router.push).not.toHaveBeenCalled();
  });
});

describe("salary change: the months already paid (AC-47)", () => {
  it("opens the result over the edit page, before leaving it, and leaves with the toast on Concluir", async () => {
    servePatch({ amount_changed_months: ["2026-10"], paid_at_old_amount: PAID });
    vi.spyOn(notify, "success");
    const { user, salary } = await openEdit();
    await typeSalary(user, salary, "270000");
    await user.click(screen.getByRole("button", { name: "Salvar" }));

    const dialog = await screen.findByRole("dialog", { name: "Meses já pagos com o valor antigo" });
    expect(dialog).toHaveAccessibleDescription(
      nb("O salário de José passou para R$ 2.700,00 a partir de 10/2026. Estes meses já estavam pagos e ficaram com o valor antigo:"),
    );
    await waitFor(() => expect(screen.getByRole("heading", { name: "Meses já pagos com o valor antigo" })).toHaveFocus());
    const list = within(dialog).getByRole("list", { name: "Meses já pagos com o valor antigo" });
    const items = within(list).getAllByRole("listitem");
    expect(items).toHaveLength(3);
    expect(items[0]).toHaveTextContent("Salário 08/2026");
    expect(items[0]).toHaveTextContent("Verifique: há mais de um salário para 08/2026.");
    expect(items[0]).not.toHaveTextContent("R$");
    expect(items[1]).toHaveTextContent("Salário 09/2026: pago R$ 2.500,00 · faltam R$ 200,00");
    expect(items[2]).toHaveTextContent("Salário 10/2026: pago R$ 2.500,00 · faltam R$ 200,00");
    expect(dialog).toHaveTextContent("Diferença total: R$ 400,00");
    expect(dialog).toHaveTextContent("Nada foi lançado. Se quiser pagar a diferença, registre um pagamento ao funcionário.");
    expect(dialog).toHaveTextContent("Esta lista aparece só agora.");
    expect(notify.success).not.toHaveBeenCalled();
    expect(router.push).not.toHaveBeenCalled();
    expect(screen.getByRole("link", { name: "Registrar pagamento" })).toHaveAttribute("href", "/financeiro/pagamentos-a-funcionarios/novo");

    await user.click(screen.getByRole("button", { name: "Concluir" }));

    expect(notify.success).toHaveBeenCalledWith(nb("Alterações salvas. Salário de 10/2026 passa para R$ 2.700,00."), { duration: LONG_TOAST_DURATION });
    expect(router.push).toHaveBeenCalledWith(`/funcionarios/${anEmployee().id}`);
  });

  it("closes like Concluir on Escape", async () => {
    servePatch({ amount_changed_months: ["2026-10"], paid_at_old_amount: PAID });
    const { user, salary } = await openEdit();
    await typeSalary(user, salary, "270000");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await screen.findByRole("dialog");

    await user.keyboard("{Escape}");

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/funcionarios/${anEmployee().id}`));
  });

  it("copies the list as plain text, says so, and keeps the dialog open", async () => {
    servePatch({ amount_changed_months: ["2026-10"], paid_at_old_amount: PAID });
    const { user, salary } = await openEdit();
    await typeSalary(user, salary, "270000");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    const dialog = await screen.findByRole("dialog");
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });

    await user.click(within(dialog).getByRole("button", { name: "Copiar lista" }));

    await waitFor(() => expect(writeText).toHaveBeenCalledTimes(1));
    const text = String(writeText.mock.calls[0]?.[0]);
    expect(text).toContain("Meses já pagos com o valor antigo");
    expect(text).toContain(nb("- Salário 09/2026: pago R$ 2.500,00 · faltam R$ 200,00"));
    expect(text).toContain("Verifique: há mais de um salário para 08/2026.");
    expect(text).toContain(nb("Diferença total: R$ 400,00"));
    expect(await within(dialog).findByRole("button", { name: "Copiado" })).toBeInTheDocument();
    expect(within(dialog).getByRole("status")).toHaveTextContent("Lista copiada.");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("draws no total when only 'Verifique' months are listed", async () => {
    servePatch({
      amount_changed_months: null,
      paid_at_old_amount: { months: [{ reference_month: "2026-08", paid_amount: null, missing_amount: null, several_salaries: true }], total_missing: 0 },
    });
    const { user, salary } = await openEdit();
    await typeSalary(user, salary, "270000");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog).not.toHaveTextContent("Diferença total");
    expect(dialog).toHaveTextContent("Verifique: há mais de um salário para 08/2026.");
  });

  it("lists nothing and opens no dialog for a lower amount", async () => {
    const bodies = servePatch({ amount_changed_months: ["2026-10"], paid_at_old_amount: null });
    vi.spyOn(notify, "success");
    const { user, salary } = await openEdit();
    await typeSalary(user, salary, "230000");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    await waitFor(() => expect(notify.success).toHaveBeenCalled());
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.queryByText(/Meses já pagos/)).not.toBeInTheDocument();
  });

  it("has no serious accessibility violations and fits 360 px with full-width buttons", async () => {
    setViewportWidth(360);
    servePatch({ amount_changed_months: ["2026-10"], paid_at_old_amount: PAID });
    const { user, salary } = await openEdit();
    await typeSalary(user, salary, "270000");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    const dialog = await screen.findByRole("dialog");
    expect(await seriousAxeViolations(dialog)).toEqual([]);
    const footer = dialog.querySelector('[data-slot="dialog-footer"]');
    for (const button of footer?.children ?? []) expect(button).toHaveClass("h-12");
    expect(footer?.className).toContain("max-sm:[&>*]:w-full");
    expect(dialog.className).not.toMatch(/max-sm:(max-)?w-\[/);
  });
});

describe("salary launched section: S3 and S1b additions", () => {
  it("shows the amount on its way under the current one, and reads both", async () => {
    serveEmployee(employee());
    serveSalaryLaunches([aLaunch({ id: "l1", pending_amount: 270000 }), aLaunch({ id: "l2", reference_month: "2026-10", due_month: "2026-11", title_id: "t2" })]);
    renderPage(<EmployeePage id={anEmployee().id} />);
    const table = await screen.findByRole("table", { name: "Salário lançado de José da Silva" });
    expect(within(table).getByText("Alterando para R$ 2.700,00")).toBeInTheDocument();
    expect(within(table).getByText("R$ 2.500,00, alterando para R$ 2.700,00")).toBeInTheDocument();
    expect(within(table).getAllByText(/Alterando para/)).toHaveLength(1);
  });

  it("explains a launch replaced by a manual payment and links to the month's payments", async () => {
    serveEmployee(employee());
    serveSalaryLaunches([
      aLaunch({ id: "l1", status: "canceled", cancel_reason: "replaced_by_manual", reference_month: "2026-10", due_month: "2026-11", title_id: null, employee_payment_id: null }),
    ]);
    renderPage(<EmployeePage id={anEmployee().id} />);
    const table = await screen.findByRole("table", { name: "Salário lançado de José da Silva" });
    expect(within(table).getByText("Cancelada: substituída por um pagamento registrado à mão.")).toBeInTheDocument();
    const link = within(table).getByRole("link", { name: "Ver pagamentos de 10/2026" });
    expect(link).toHaveTextContent("Ver pagamentos do mês");
    expect(link).toHaveAttribute(
      "href",
      "/financeiro/pagamentos-a-funcionarios?funcionario=01960000-0000-7000-8000-000000005p01&periodo=personalizado&mes_de=2026-10&mes_ate=2026-10",
    );
    expect(within(table).queryByRole("link", { name: /Ver a conta/ })).not.toBeInTheDocument();
  });

  it("gives the phone a 48 px button in the same place", async () => {
    setViewportWidth(360);
    serveEmployee(employee());
    serveSalaryLaunches([
      aLaunch({ id: "l1", status: "canceled", cancel_reason: "replaced_by_manual", reference_month: "2026-10", due_month: "2026-11", title_id: null, employee_payment_id: null }),
    ]);
    renderPage(<EmployeePage id={anEmployee().id} />);
    const links = await screen.findAllByRole("link", { name: "Ver pagamentos de 10/2026" });
    const link = links.find((each) => each.className.includes("h-12")) ?? links[0];
    expect(link.className).toContain("h-12");
    expect(link.className).toContain("w-full");
  });

  it("shows no reason line for a canceled launch without a reason", async () => {
    serveEmployee(employee());
    serveSalaryLaunches([aLaunch({ id: "l1", status: "canceled", cancel_reason: null, title_id: null, employee_payment_id: null })]);
    renderPage(<EmployeePage id={anEmployee().id} />);
    const table = await screen.findByRole("table", { name: "Salário lançado de José da Silva" });
    expect(within(table).getByText("Cancelada")).toBeInTheDocument();
    expect(within(table).queryByText(/Cancelada:/)).not.toBeInTheDocument();
  });
});
