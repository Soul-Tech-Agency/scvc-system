import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { anEmployeePayment } from "@/features/finance/test/employee-payments";
import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { DEFAULT_STALE_TIME } from "@/lib/query-client";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany, aPartner, aPartnerListItem, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { createTestQueryClient, renderInCompany, restrictedTo } from "@/test/render";

import { salaryKeys } from "../api/keys";
import { anEmployee } from "../test/factories";
import { launchNoteText } from "../lib/salary";
import { jsonOf, renderPage, serveEmployee } from "../test/helpers";
import { SALARY_CATEGORY, aLaunch, serveEmployeePayments, serveSalaryLaunches, serveSalaryPreview } from "../test/salary-helpers";
import { EmployeeCreatePage, EmployeeEditPage } from "./employee-form";
import { EmployeePage } from "./employee-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const SEPTEMBER = { since_reference_month: "2026-09", reference_month: "2026-09", due_on: "2026-10-07" };
const PREVIEW_FAILED = "Não foi possível conferir se há salário já vencido.";

function serveBrokenPreview() {
  server.use(
    http.get("/employees/salary-preview", ({ response }) => response.untyped(Response.json(errorBody("internal", "Erro."), { status: 500 }))),
  );
}

async function fillFirstSalary(user: ReturnType<typeof userEvent.setup>) {
  await user.type(await screen.findByLabelText("CPF ou CNPJ"), "529.982.247-25");
  await user.type(screen.getByLabelText("Nome"), "José");
  await user.click(screen.getByRole("button", { name: "Continuar" }));
  await user.type(await screen.findByLabelText("Função"), "Operador");
  await user.click(screen.getByRole("button", { name: "Continuar" }));
  await user.type(await screen.findByLabelText("Salário mensal bruto"), "250000");
  await user.click(screen.getByRole("combobox", { name: /Categoria do salário/ }));
  await user.click(await screen.findByRole("option", { name: "Salários" }));
}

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

function serveRegister(bodies: Record<string, unknown>[], partnerBodies: Record<string, unknown>[] = []) {
  server.use(
    http.get("/employees", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } })),
    http.get("/partners", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 5, total: 0 } })),
    http.post("/partners", async ({ request, response }) => {
      partnerBodies.push(await jsonOf(request));
      return response(201).json({ data: aPartner({ id: "new-partner", name: "Marcos Consultoria", phone: null, types: ["employee"] }) });
    }),
    http.post("/employees", async ({ request, response }) => {
      bodies.push(await jsonOf(request));
      return response(201).json({ data: anEmployee({ id: "new-employee", kind: "registered" }) });
    }),
  );
}

beforeEach(() => {
  resetNavigation();
  sessionStorage.clear();
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
  serveCategories();
});
afterEach(() => vi.useRealTimers());

describe("EmployeeCreatePage, salary", () => {
  it("registers a PJ without a phone, with the pay day, shows the first due dates, and keeps the salary out of the draft", async () => {
    const bodies: Record<string, unknown>[] = [];
    const partnerBodies: Record<string, unknown>[] = [];
    serveRegister(bodies, partnerBodies);
    const queries = serveSalaryPreview([
      { reference_month: "2026-09", due_month: "2026-10", due_on: "2026-10-10", overdue: true },
      { reference_month: "2026-10", due_month: "2026-11", due_on: "2026-11-10", overdue: false },
    ]);
    renderPage(<EmployeeCreatePage />);
    const user = userEvent.setup();

    await user.type(await screen.findByLabelText("CPF ou CNPJ"), "11.222.333/0001-81");
    await user.type(screen.getByLabelText("Nome"), "Marcos Consultoria");
    expect(screen.getByLabelText("Celular (opcional)")).toHaveValue("");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    await user.click(await screen.findByRole("radio", { name: /PJ/ }));
    expect((await screen.findAllByText(/Etapa 2 de 3/)).length).toBeGreaterThan(0);
    await user.type(screen.getByLabelText("Função"), "Manutenção");
    await user.click(screen.getByRole("button", { name: "Continuar" }));

    await user.type(await screen.findByLabelText("Salário mensal bruto"), "400000");
    await user.click(screen.getByRole("combobox", { name: /Dia do pagamento/ }));
    await user.click(await screen.findByRole("option", { name: "10" }));
    await user.click(screen.getByRole("combobox", { name: /Categoria do salário/ }));
    await user.click(await screen.findByRole("option", { name: "Salários" }));

    expect(await screen.findByText("Vencimentos: 10/10/2026 e 10/11/2026.")).toBeInTheDocument();
    expect(screen.getByText(/O vencimento de 10\/2026 já passou. O salário de 09\/2026 entra como vencido/)).toBeInTheDocument();
    expect(screen.getByText(/o salário de 09\/2026 e o de 10\/2026 entram em Contas a pagar/)).toBeInTheDocument();
    expect(screen.getByText(/entram em Contas a pagar/)).toBeInTheDocument();
    expect(queries.at(-1)?.get("kind")).toBe("contractor");
    expect(queries.at(-1)?.get("pay_day")).toBe("10");
    expect(JSON.stringify(Object.values(sessionStorage))).not.toContain("400000");
    expect(await seriousAxeViolations(document.body)).toEqual([]);

    await user.click(screen.getByRole("button", { name: "Cadastrar funcionário" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/funcionarios/new-employee"));
    expect(bodies[0]).toMatchObject({ kind: "contractor", salary: 400000, pay_day: 10, salary_category_id: SALARY_CATEGORY });
    expect(partnerBodies[0]).toMatchObject({ document: "11222333000181", name: "Marcos Consultoria" });
    expect(partnerBodies[0]).not.toHaveProperty("phone");
  });

  it("sends the found partner to the preview and notes a month already paid by hand", async () => {
    const found = aPartner({ id: "p-found", name: "Marcos", document: "52998224725", types: ["employee"] });
    server.use(
      http.get("/employees", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } })),
      http.get("/partners", ({ response }) => response(200).json({ data: [found].map(aPartnerListItem), meta: { page: 1, per_page: 5, total: 1 } })),
    );
    const queries = serveSalaryPreview(
      [{ reference_month: "2026-11", due_month: "2026-12", due_on: "2026-12-05", overdue: false }],
      [],
      "2026-10",
    );
    renderPage(<EmployeeCreatePage />);
    const user = userEvent.setup();
    await user.type(await screen.findByLabelText("CPF ou CNPJ"), "529.982.247-25");
    await screen.findByText(/Este cadastro já é Funcionário/);
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    await user.type(await screen.findByLabelText("Função"), "Operador");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText(/O salário de 10\/2026 já foi pago manualmente\. Os lançamentos começam pelo de 11\/2026\./)).toBeInTheDocument();
    expect(queries.at(-1)?.get("partner_id")).toBe("p-found");
  });

  it("says a month with a salary of the person in finance is not launched by this record", async () => {
    serveRegister([]);
    serveSalaryPreview([{ reference_month: "2026-12", due_month: "2027-01", due_on: "2027-01-08", overdue: false }], [], null, null, ["2026-11"]);
    renderPage(<EmployeeCreatePage />);
    await fillFirstSalary(userEvent.setup());

    expect(await screen.findByText(/o salário de 12\/2026 entra em Contas a pagar/)).toBeInTheDocument();
    expect(screen.getByText(/O salário de 11\/2026 não entra em Contas a pagar por este cadastro/)).toBeInTheDocument();
  });

  it("says the month past its due date is treated as paid, and sends the other answer", async () => {
    const bodies: Record<string, unknown>[] = [];
    serveRegister(bodies);
    const queries = serveSalaryPreview(
      [{ reference_month: "2026-10", due_month: "2026-11", due_on: "2026-11-07", overdue: false }],
      [],
      null,
      SEPTEMBER,
    );
    renderPage(<EmployeeCreatePage />);
    const user = userEvent.setup();
    await user.type(await screen.findByLabelText("CPF ou CNPJ"), "529.982.247-25");
    await user.type(screen.getByLabelText("Nome"), "José");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    await user.type(await screen.findByLabelText("Função"), "Operador");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    await user.type(await screen.findByLabelText("Salário mensal bruto"), "250000");
    await user.click(screen.getByRole("combobox", { name: /Categoria do salário/ }));
    await user.click(await screen.findByRole("option", { name: "Salários" }));

    expect(await screen.findByRole("group", { name: "O salário de 09/2026 já foi pago?" })).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Já foi pago" })).toBeChecked();
    expect(screen.getByText(/O salário de 09\/2026 venceu em 07\/10\/2026 e será tratado como já pago/)).toBeInTheDocument();
    expect(queries.at(-1)?.has("previous_month_paid")).toBe(false);
    expect(await seriousAxeViolations(document.body)).toEqual([]);

    await user.click(screen.getByRole("radio", { name: "Ainda não foi pago" }));
    expect(screen.queryByText(/será tratado como já pago/)).not.toBeInTheDocument();
    await waitFor(() => expect(queries.at(-1)?.get("previous_month_paid")).toBe("false"));
    await user.click(screen.getByRole("button", { name: "Cadastrar funcionário" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ salary: 250000, previous_month_paid: false });
  });

  it("saves nothing when the check of the previous month fails, and goes on after trying again", async () => {
    const bodies: Record<string, unknown>[] = [];
    const partnerBodies: Record<string, unknown>[] = [];
    serveRegister(bodies, partnerBodies);
    serveBrokenPreview();
    renderPage(<EmployeeCreatePage />);
    const user = userEvent.setup();
    await fillFirstSalary(user);
    expect(await screen.findByText(PREVIEW_FAILED)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Cadastrar funcionário" }));
    expect(await screen.findByText(`${PREVIEW_FAILED} Este envio não salvou nada.`)).toBeInTheDocument();
    expect(partnerBodies).toEqual([]);
    expect(bodies).toEqual([]);

    serveSalaryPreview([], [], null, SEPTEMBER);
    await user.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("radio", { name: "Já foi pago" })).toBeChecked();
    await user.click(screen.getByRole("button", { name: "Cadastrar funcionário" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ salary: 250000, previous_month_paid: true });
  });

  it("shows the calculation of the proportional admission month", async () => {
    serveRegister([]);
    serveSalaryPreview([
      { reference_month: "2026-10", due_month: "2026-11", due_on: "2026-11-07", overdue: false, worked_days: 16 },
      { reference_month: "2026-11", due_month: "2026-12", due_on: "2026-12-05", overdue: false, worked_days: null },
    ]);
    renderPage(<EmployeeCreatePage />);
    await fillFirstSalary(userEvent.setup());
    expect(await screen.findByText(/é proporcional a 16 de 31 dias: R\$\s2\.500,00 × 16 ÷ 31 = R\$\s1\.290,32\./)).toBeInTheDocument();
  });

  it("asks before saving when the month came due after the form was filled", async () => {
    const bodies: Record<string, unknown>[] = [];
    serveRegister(bodies);
    serveSalaryPreview([{ reference_month: "2026-09", due_month: "2026-10", due_on: "2026-10-16", overdue: false }]);
    renderPage(<EmployeeCreatePage />);
    const user = userEvent.setup();
    await fillFirstSalary(user);
    expect(await screen.findByText("Vencimentos: 16/10/2026.")).toBeInTheDocument();
    serveSalaryPreview([], [], null, SEPTEMBER);
    await user.click(screen.getByRole("button", { name: "Cadastrar funcionário" }));

    expect(await screen.findByRole("group", { name: "O salário de 09/2026 já foi pago?" })).toBeInTheDocument();
    expect(screen.getByText("Antes de salvar, responda: O salário de 09/2026 já foi pago?")).toBeInTheDocument();
    expect(bodies).toEqual([]);
    await user.click(screen.getByRole("radio", { name: "Ainda não foi pago" }));
    await user.click(screen.getByRole("button", { name: "Cadastrar funcionário" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ previous_month_paid: false });
  });

  it("asks when the server refuses for lack of an answer", async () => {
    serveRegister([]);
    serveSalaryPreview([]);
    server.use(
      http.post("/employees", ({ response }) => {
        serveSalaryPreview([], [], null, SEPTEMBER);
        return response(422).json(errorBody("previous_month_unanswered", "Diga se o salário de 09/2026 já foi pago."));
      }),
    );
    renderPage(<EmployeeCreatePage />);
    const user = userEvent.setup();
    await fillFirstSalary(user);
    await user.click(screen.getByRole("button", { name: "Cadastrar funcionário" }));
    expect(await screen.findByText(/Diga se o salário de 09\/2026 já foi pago\./)).toBeInTheDocument();
    expect(await screen.findByRole("group", { name: "O salário de 09/2026 já foi pago?" })).toBeInTheDocument();
  });

  it("asks for the salary fields in step 3", async () => {
    serveRegister([]);
    serveSalaryPreview([]);
    renderPage(<EmployeeCreatePage />);
    const user = userEvent.setup();
    await user.type(await screen.findByLabelText("CPF ou CNPJ"), "529.982.247-25");
    await user.type(screen.getByLabelText("Nome"), "José");
    await user.type(screen.getByLabelText("Celular (opcional)"), "14999999999");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    await user.type(await screen.findByLabelText("Função"), "Operador");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("Vencimento: 5º dia útil de cada mês")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Cadastrar funcionário" }));
    expect(await screen.findByText("Informe o salário.")).toBeInTheDocument();
    expect(screen.getByText("Escolha a categoria.")).toBeInTheDocument();
  });

  it("shows a 403 on a Diarista in the last step, with the generic text", async () => {
    server.use(
      http.get("/employees", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } })),
      http.get("/partners", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 5, total: 0 } })),
      http.post("/partners", ({ response }) => response(201).json({ data: aPartner({ id: "new-partner", types: ["employee"] }) })),
      http.post("/employees", ({ response }) => response(403).json(errorBody("forbidden", "Sem permissão."))),
    );
    renderPage(<EmployeeCreatePage />);
    const user = userEvent.setup();
    await user.type(await screen.findByLabelText("CPF ou CNPJ"), "529.982.247-25");
    await user.type(screen.getByLabelText("Nome"), "José");
    await user.type(screen.getByLabelText("Celular (opcional)"), "14999999999");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    await user.click(await screen.findByRole("radio", { name: "Diarista" }));
    await user.type(await screen.findByLabelText("Função"), "Colheita");
    await user.click(screen.getByRole("button", { name: "Cadastrar funcionário" }));
    expect(await screen.findByText("Você não tem permissão para cadastrar funcionários.")).toBeInTheDocument();
    expect(screen.queryByText(/informar o salário/)).not.toBeInTheDocument();
  });

  it("switches to Diarista after a salary 403 and moves focus to the step heading", async () => {
    serveSalaryPreview([]);
    server.use(
      http.get("/employees", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } })),
      http.get("/partners", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 5, total: 0 } })),
      http.post("/partners", ({ response }) => response(201).json({ data: aPartner({ id: "new-partner", types: ["employee"] }) })),
      http.post("/employees", ({ response }) => response(403).json({ error: { code: "forbidden", message: "Sem permissão.", field: null, reason: "salary_permission" } } as never)),
    );
    renderPage(<EmployeeCreatePage />);
    const user = userEvent.setup();
    await user.type(await screen.findByLabelText("CPF ou CNPJ"), "529.982.247-25");
    await user.type(screen.getByLabelText("Nome"), "José");
    await user.type(screen.getByLabelText("Celular (opcional)"), "14999999999");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    await user.type(await screen.findByLabelText("Função"), "Operador");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    await user.type(await screen.findByLabelText("Salário mensal bruto"), "250000");
    await user.click(screen.getByRole("combobox", { name: /Categoria do salário/ }));
    await user.click(await screen.findByRole("option", { name: "Salários" }));
    await user.click(screen.getByRole("button", { name: "Cadastrar funcionário" }));
    expect(await screen.findByText(/Você não tem mais permissão para informar o salário/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Cadastrar como Diarista" }));
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: /O trabalho/ })).toHaveFocus());
    expect(screen.getByRole("radio", { name: "Diarista" })).toBeChecked();
  });

  it("offers only Diarista without employee_payment:read", async () => {
    serveRegister([]);
    renderPage(<EmployeeCreatePage />, { membership: restrictedTo("employee:create", "partner:read") });
    const user = userEvent.setup();
    await user.type(await screen.findByLabelText("CPF ou CNPJ"), "529.982.247-25");
    await user.type(screen.getByLabelText("Nome"), "José");
    await user.type(screen.getByLabelText("Celular (opcional)"), "14999999999");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByRole("radio", { name: "Diarista" })).toBeChecked();
    expect(screen.queryByRole("radio", { name: "Registrado" })).not.toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: /PJ/ })).not.toBeInTheDocument();
    expect(screen.getByText("Para cadastrar um funcionário Registrado ou PJ, peça a quem tem acesso aos salários.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Cadastrar funcionário" })).toBeInTheDocument();
  });
});

describe("EmployeeEditPage, salary", () => {
  it("tells an employee without salary to inform it, and saves empty as before", async () => {
    serveEmployee(anEmployee({ salary: null }));
    const patches: Record<string, unknown>[] = [];
    server.use(
      http.patch("/employees/{id}", async ({ request, response }) => {
        patches.push(await jsonOf(request));
        return response(200).json({ data: anEmployee() });
      }),
    );
    renderPage(<EmployeeEditPage id={anEmployee().id} />);
    const user = userEvent.setup();
    expect(await screen.findByText(/Este funcionário ainda não tem salário/)).toBeInTheDocument();
    await user.type(screen.getByLabelText(/Observações/), "x");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(patches).toHaveLength(1));
    expect(patches[0]).not.toHaveProperty("salary");
  });

  it("requires the whole group once one field is filled and reports the launched months", async () => {
    serveEmployee(anEmployee({ salary: null }));
    serveSalaryPreview([]);
    const patches: Record<string, unknown>[] = [];
    server.use(
      http.patch("/employees/{id}", async ({ request, response }) => {
        patches.push(await jsonOf(request));
        return response(200).json({
          data: { ...anEmployee(), launched_months: [{ reference_month: "2026-09", due_month: "2026-10", due_on: "2026-10-07", status: "pending" }, { reference_month: "2026-10", due_month: "2026-11", due_on: "2026-11-05", status: "pending" }] },
        });
      }),
    );
    vi.spyOn(notify, "success");
    renderPage(<EmployeeEditPage id={anEmployee().id} />);
    const user = userEvent.setup();
    await user.type(await screen.findByLabelText("Salário mensal bruto"), "250000");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Escolha a categoria.")).toBeInTheDocument();
    await user.click(screen.getByRole("combobox", { name: /Categoria do salário/ }));
    await user.click(await screen.findByRole("option", { name: "Salários" }));
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(patches).toHaveLength(1));
    expect(patches[0]).toMatchObject({ salary: 250000, salary_category_id: SALARY_CATEGORY, version: 3 });
    expect(notify.success).toHaveBeenCalledWith("Alterações salvas. Salário de 09/2026 e 10/2026 lançado.");
  });

  it("asks about the previous month when the salary is first set on edit, and says what was informed", async () => {
    serveEmployee(anEmployee({ salary: null }));
    serveSalaryPreview(
      [{ reference_month: "2026-10", due_month: "2026-11", due_on: "2026-11-07", overdue: false }],
      [],
      null,
      SEPTEMBER,
    );
    const patches: Record<string, unknown>[] = [];
    server.use(
      http.patch("/employees/{id}", async ({ request, response }) => {
        patches.push(await jsonOf(request));
        return response(200).json({ data: anEmployee({ salary: 250000, salary_informed_paid_month: "2026-09" }) });
      }),
    );
    vi.spyOn(notify, "success");
    renderPage(<EmployeeEditPage id={anEmployee().id} />);
    const user = userEvent.setup();
    await user.type(await screen.findByLabelText("Salário mensal bruto"), "250000");
    expect(await screen.findByRole("radio", { name: "Já foi pago" })).toBeChecked();
    await user.click(screen.getByRole("combobox", { name: /Categoria do salário/ }));
    await user.click(await screen.findByRole("option", { name: "Salários" }));
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(patches).toHaveLength(1));
    expect(patches[0]).toMatchObject({ previous_month_paid: true });
    expect(notify.success).toHaveBeenCalledWith("Alterações salvas. Salário de 09/2026 informado como pago.");
  });

  it("asks about the months an admission moved back opens, and saves the answer", async () => {
    serveEmployee(anEmployee({ salary: 250000, salary_category_id: SALARY_CATEGORY, salary_due_rule: "fifth_business_day", admitted_on: "2026-10-01" }));
    const queries = serveSalaryPreview([], [], null, { ...SEPTEMBER, since_reference_month: "2026-08" });
    const patches: Record<string, unknown>[] = [];
    server.use(
      http.patch("/employees/{id}", async ({ request, response }) => {
        patches.push(await jsonOf(request));
        return response(200).json({ data: anEmployee({ salary: 250000 }) });
      }),
    );
    renderPage(<EmployeeEditPage id={anEmployee().id} />);
    const user = userEvent.setup();
    const admission = await screen.findByLabelText("Admissão");
    expect(screen.queryByRole("radio", { name: "Já foi pago" })).not.toBeInTheDocument();
    expect(queries).toHaveLength(0);

    await user.clear(admission);
    await user.type(admission, "01/03/2024");
    await user.tab();
    expect(await screen.findByRole("group", { name: "Os salários de 08/2026 a 09/2026 já foram pagos?" })).toBeInTheDocument();
    expect(queries.at(-1)?.get("admitted_on")).toBe("2024-03-01");
    await user.click(screen.getByRole("radio", { name: "Ainda não foi pago" }));
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(patches).toHaveLength(1));
    expect(patches[0]).toMatchObject({ admitted_on: "2024-03-01", previous_month_paid: false });
  });

  it("notes a month already paid by hand when the salary is first set on edit", async () => {
    serveEmployee(anEmployee({ salary: null }));
    const queries = serveSalaryPreview(
      [{ reference_month: "2026-11", due_month: "2026-12", due_on: "2026-12-05", overdue: false }],
      [],
      "2026-10",
    );
    renderPage(<EmployeeEditPage id={anEmployee().id} />);
    expect(await screen.findByText(/O salário de 10\/2026 já foi pago manualmente\. Os lançamentos começam pelo de 11\/2026\./)).toBeInTheDocument();
    expect(queries.at(-1)?.get("employee_id")).toBe(anEmployee().id);
  });

  it("gives a read-only member no instruction and no dead end", async () => {
    serveEmployee(anEmployee({ salary: null }));
    renderPage(<EmployeeEditPage id={anEmployee().id} />, {
      membership: restrictedTo("employee:update", "employee:read", "employee_payment:read"),
    });
    expect(await screen.findByText("Este funcionário ainda não tem salário.")).toBeInTheDocument();
    expect(screen.queryByText(/Informe o salário/)).not.toBeInTheDocument();
    expect(screen.queryByLabelText("Salário mensal bruto")).not.toBeInTheDocument();
  });

  it("does not draw the salary section without employee_payment:read", async () => {
    serveEmployee(anEmployee({ salary: null }));
    renderPage(<EmployeeEditPage id={anEmployee().id} />, { membership: restrictedTo("employee:update", "employee:read") });
    expect(await screen.findByLabelText(/Observações/)).toBeInTheDocument();
    expect(screen.queryByText("Salário")).not.toBeInTheDocument();
    expect(screen.queryByText(/ainda não tem salário/)).not.toBeInTheDocument();
  });
});

describe("the salary reads of the form when another tab changed the company", () => {
  function recordReads() {
    const reads = new Set<string>();
    const seen = (request: Request) =>
      reads.add(`${new URL(request.url).pathname} ${request.headers.get("X-Company-Id")}`);
    server.use(
      http.get("/employees", ({ request, response }) => {
        seen(request);
        return response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } });
      }),
      http.get("/categories", ({ request, response }) => {
        seen(request);
        return response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } });
      }),
      http.get("/employees/salary-preview", ({ request, response }) => {
        seen(request);
        return response(200).json({ data: { today: "2026-10-16", months: [], already_in_finance: [], paid_reference_month: null, previous_month: null } });
      }),
    );
    setActiveCompanyId("c2");
    return reads;
  }

  it("reads the last category and the due dates of a new employee in the company of the form", async () => {
    const reads = recordReads();
    renderInCompany(
      <NuqsTestingAdapter>
        <EmployeeCreatePage />
      </NuqsTestingAdapter>,
      { company: aCompany({ id: "c1" }) },
    );
    await waitFor(() => expect(reads).toEqual(new Set(["/employees c1", "/employees/salary-preview c1"])));
  });

  it("reads the categories and the due dates of an edit in the company of the form", async () => {
    serveEmployee(anEmployee({ salary: null }));
    const reads = recordReads();
    renderInCompany(<EmployeeEditPage id={anEmployee().id} />, { company: aCompany({ id: "c1" }) });
    await waitFor(() => expect(reads).toEqual(new Set(["/categories c1", "/employees/salary-preview c1"])));
  });
});

describe("launchNoteText", () => {
  it("names only the months that are launched", () => {
    expect(launchNoteText(["2026-10", "2026-11"])).toContain("o salário de 10/2026 e o de 11/2026 entram em Contas a pagar");
    expect(launchNoteText(["2026-12"])).toContain("o salário de 12/2026 entra em Contas a pagar");
    expect(launchNoteText([])).toContain("Nenhum salário entra");
  });
});

describe("EmployeePage, Salário lançado", () => {
  it("links a month refused for its deductions to what repeats, from that month", async () => {
    const employee = anEmployee({ salary: 250000, salary_due_rule: "fifth_business_day", salary_category_name: "Salários" });
    serveEmployee(employee);
    serveSalaryLaunches([
      aLaunch({
        status: "failed",
        failure_code: "salary_deductions_exceed",
        failure_message: "Os descontos passam do salário.",
        title_id: null,
        employee_payment_id: null,
      }),
    ]);
    renderPage(<EmployeePage id={employee.id} />);

    const table = await screen.findByRole("table", { name: "Salário lançado de José da Silva" });
    expect(within(table).getByRole("link", { name: /^Ajustar os descontos de todo mês a partir de/ })).toHaveAttribute(
      "href",
      `/financeiro/pagamentos-a-funcionarios/salarios?mes=2026-09&todo_mes=${employee.partner_id}`,
    );
  });

  it("shows a month waiting for the old record's cancellation, and where to pay one that is not launched", async () => {
    const employee = anEmployee({ salary: 250000, salary_due_rule: "fifth_business_day", salary_category_name: "Salários" });
    serveEmployee(employee);
    const notAsked = { status: "failed" as const, title_id: null, employee_payment_id: null };
    serveSalaryLaunches([
      aLaunch({ ...notAsked, id: "l2", due_month: "2026-11", reference_month: "2026-10", failure_code: "waiting_cancellation", failure_message: "Espera o cancelamento." }),
      aLaunch({ ...notAsked, id: "l1", failure_code: "another_salary_paid", failure_message: "Registre à mão." }),
      aLaunch({ ...notAsked, id: "l0", due_month: "2026-09", reference_month: "2026-08", failure_code: "other_record_salary", failure_message: "Já há outro." }),
    ]);
    renderPage(<EmployeePage id={employee.id} />);

    const table = await screen.findByRole("table", { name: "Salário lançado de José da Silva" });
    expect(within(table).getByText("Aguardando")).toBeInTheDocument();
    expect(within(table).getByText("Espera o cancelamento.")).toBeInTheDocument();
    expect(within(table).getAllByText("Não lançado")).toHaveLength(2);
    const links = within(table).getAllByRole("link", { name: /^Registrar pagamento à mão de/ });
    expect(links).toHaveLength(2);
    links.forEach((link) => expect(link).toHaveAttribute("href", "/financeiro/pagamentos-a-funcionarios/novo"));
  });

  it("lists the launched months with their situation and an overdue summary", async () => {
    serveEmployee(anEmployee({ salary: 250000, salary_due_rule: "fifth_business_day", salary_category_name: "Salários" }));
    serveSalaryLaunches([
      aLaunch({ id: "l3", due_month: "2026-11", reference_month: "2026-10", due_on: "2026-11-07", title_next_due_on: "2026-11-07", title_id: "t3" }),
      aLaunch({ id: "l2", title_overdue: true, title_id: "t2" }),
      aLaunch({ id: "l1", due_month: "2026-09", reference_month: "2026-08", due_on: "2026-09-07", title_status: "settled", open_amount: 0, title_id: "t1" }),
      aLaunch({ id: "l0", due_month: "2026-12", reference_month: "2026-11", status: "canceled", cancel_reason: "terminated", title_id: null, employee_payment_id: null }),
    ]);
    renderPage(<EmployeePage id={anEmployee().id} />);

    const heading = await screen.findByRole("heading", { name: "Salário lançado" });
    expect(heading).toBeInTheDocument();
    const table = await screen.findByRole("table", { name: "Salário lançado de José da Silva" });
    expect(within(table).getByText("Vencida")).toBeInTheDocument();
    expect(within(table).getByText("Paga")).toBeInTheDocument();
    expect(within(table).getByText("Em aberto")).toBeInTheDocument();
    expect(within(table).getByText("Cancelada: funcionário desligado")).toBeInTheDocument();
    expect(screen.queryByText("Lançado automaticamente")).not.toBeInTheDocument();
    expect(screen.getByText("Salário 09/2026 vencido há 9 dias.")).toBeInTheDocument();
    expect(within(table).getByRole("link", { name: "Ver a conta do salário 09/2026" })).toHaveAttribute("href", "/financeiro/contas-a-pagar/t2");
    expect(screen.getByRole("link", { name: "Ver pagamentos" })).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("edits the amount of an open month with a reason", async () => {
    serveEmployee(anEmployee({ salary: 250000 }));
    serveSalaryLaunches([
      aLaunch({ id: "open" }),
      aLaunch({ id: "paid", due_month: "2026-09", reference_month: "2026-08", title_status: "settled", open_amount: 0 }),
    ]);
    const bodies: Record<string, unknown>[] = [];
    server.use(
      http.put("/employees/{id}/salary-launches/{launch_id}/amount", async ({ request, params, response }) => {
        bodies.push({ ...(await jsonOf(request)), launch: params.launch_id });
        return response(200).json({ data: aLaunch({ id: "open", pending_amount: 200000, scheduled_amount: 250000 }) });
      }),
    );
    renderPage(<EmployeePage id={anEmployee().id} />);
    const user = userEvent.setup();
    const table = await screen.findByRole("table", { name: "Salário lançado de José da Silva" });
    expect(within(table).queryByRole("button", { name: "Alterar o valor de 08/2026" })).not.toBeInTheDocument();
    await user.click(within(table).getByRole("button", { name: "Alterar o valor de 09/2026" }));

    const dialog = await screen.findByRole("dialog", { name: "Alterar o valor de 09/2026" });
    const amount = within(dialog).getByLabelText("Novo valor");
    await user.clear(amount);
    await user.type(amount, "200000");
    await user.click(within(dialog).getByRole("button", { name: "Salvar" }));
    expect(await within(dialog).findByText("Informe o motivo da alteração.")).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await user.type(within(dialog).getByLabelText("Motivo"), "Faltas");
    await user.click(within(dialog).getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(bodies).toEqual([{ amount: 200000, reason: "Faltas", launch: "open" }]);
  });

  it("marks an edited month and offers no edit to who can't set salaries", async () => {
    serveEmployee(anEmployee({ salary: 270000 }));
    serveSalaryLaunches([aLaunch({ amount: 200000, scheduled_amount: 270000 })]);
    renderPage(<EmployeePage id={anEmployee().id} />, {
      membership: restrictedTo("employee:read", "employee_payment:read"),
    });
    expect((await screen.findAllByText(/Valor editado\. Pelo salário: R\$\s2\.700,00 \(R\$\s700,00 a menos\)\./)).length).toBeGreaterThan(0);
    expect(screen.queryByRole("button", { name: /Alterar o valor/ })).not.toBeInTheDocument();
  });

  it("says what is left of a month paid in part, and only of that one", async () => {
    serveEmployee(anEmployee({ salary: 300000 }));
    serveSalaryLaunches([
      aLaunch({ id: "partial", amount: 300000, title_status: "partial", open_amount: 200000 }),
      aLaunch({ id: "open", due_month: "2026-11", reference_month: "2026-10", amount: 300000, open_amount: 300000 }),
      aLaunch({ id: "paid", due_month: "2026-09", reference_month: "2026-08", title_status: "settled", open_amount: 0 }),
    ]);
    serveEmployeePayments([anEmployeePayment({ id: "payment-1" })]);
    const { queryClient } = renderPage(<EmployeePage id={anEmployee().id} />);

    const table = await screen.findByRole("table", { name: /^Salário lançado/ });
    const left = within(table).getAllByText(/^Falta/);
    expect(left).toHaveLength(1);
    expect(left[0]).toHaveTextContent("Falta R$ 2.000,00");
    expect(left[0].closest("tr")).toHaveTextContent(/R\$ 3\.000,00.*Paga parcialmente/);
    expect(within(screen.getByRole("list", { name: /^Salário lançado/ })).getAllByText(/^Falta/)).toHaveLength(1);
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(screen.queryByText(/^A pagar:/)).not.toBeInTheDocument();
  });

  it.each([
    ["a vale", [], "A pagar: R$ 2.500,00, já sem o vale"],
    [
      "the month's lines",
      [{ name: "INSS", kind: "deduct", amount: 50_000, notes: null, repeating: false, rate: null }],
      "A pagar: R$ 2.500,00, já com acréscimos, descontos e vales",
    ],
  ])("says what was to be paid of a month paid in part after %s, so the amounts add up", async (_what, salary_lines, toPay) => {
    serveEmployee(anEmployee({ salary: 300000 }));
    serveSalaryLaunches([aLaunch({ amount: 300000, title_status: "partial", open_amount: 150000 })]);
    serveEmployeePayments([anEmployeePayment({ id: "payment-1", amount: 250_000, gross_amount: 300_000, salary_lines })]);
    renderPage(<EmployeePage id={anEmployee().id} />);

    const table = await screen.findByRole("table", { name: /^Salário lançado/ });
    const line = await within(table).findByText(/^A pagar:/);
    expect(line).toHaveTextContent(toPay);
    expect(line.closest("td")).toHaveTextContent(/^R\$ 3\.000,00A pagar: .*Falta R\$ 1\.500,00$/);
    expect(within(screen.getByRole("list", { name: /^Salário lançado/ })).getByText(/^A pagar:/)).toHaveTextContent(toPay);
  });

  it("says what is left of a vale and what each month it came off pays", async () => {
    serveEmployee(anEmployee({ salary: 300000 }));
    serveSalaryLaunches([
      aLaunch({ id: "october", due_month: "2026-11", reference_month: "2026-10", amount: 300000, open_amount: 1, employee_payment_id: "october" }),
      aLaunch({ id: "september", amount: 300000, title_status: "settled", open_amount: 0, employee_payment_id: "september" }),
      aLaunch({ id: "august", due_month: "2026-09", reference_month: "2026-08", amount: 300000, title_status: "settled", open_amount: 0, employee_payment_id: "august" }),
    ]);
    const advance_carry = {
      deductions: [
        { salary_id: "september", month: "2026-09", amount: 299_999, paid: true },
        { salary_id: "october", month: "2026-10", amount: 299_999, paid: false },
      ],
      waiting_amount: 100_002,
      stopped_by_month: null,
    };
    const advances_from_other_months = [{ advance_id: "vale", month: "2026-09", amount: 299_999 }];
    const queries = serveEmployeePayments(
      [
        { ...anEmployeePayment({ id: "october", reference_month: "2026-10", amount: 1, gross_amount: 300_000 }), advances_from_other_months },
        { ...anEmployeePayment({ id: "vale", kind: "advance", amount: 700_000 }), advance_carry },
        anEmployeePayment({ id: "september", amount: 1, gross_amount: 300_000 }),
        anEmployeePayment({ id: "august", reference_month: "2026-08", amount: 300_000 }),
      ],
      100_002,
    );
    const { container } = renderPage(<EmployeePage id={anEmployee().id} />);

    expect((await screen.findByText("Falta descontar R$ 1.000,02 de vale")).closest('[role="status"]')).toBeInTheDocument();
    const table = screen.getByRole("table", { name: /^Salário lançado/ });
    const cell = (month: string) => within(table).getByRole("cell", { name: month }).closest("tr")?.cells[2];
    expect(cell("10/2026")).toHaveTextContent(/^R\$ 3\.000,00A pagar: R\$ 0,01, já sem o vale$/);
    expect(cell("09/2026")).toHaveTextContent(/^R\$ 3\.000,00Pago: R\$ 0,01, já sem o vale$/);
    expect(cell("08/2026")).toHaveTextContent(/^R\$ 3\.000,00$/);
    expect(within(screen.getByRole("list", { name: /^Salário lançado/ })).getAllByText(/, já sem o vale$/)).toHaveLength(2);
    expect(queries.map((query) => Object.fromEntries(query))).toEqual([{ employee_id: anEmployee().partner_id, per_page: "100" }]);
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("says what a month pays also when the vale it takes is older than what the list answers", async () => {
    serveEmployee(anEmployee({ salary: 300000 }));
    serveSalaryLaunches([aLaunch({ amount: 300000, open_amount: 219999 })]);
    const advances_from_other_months = [{ advance_id: "vale", month: "2025-01", amount: 80_001 }];
    serveEmployeePayments([
      { ...anEmployeePayment({ id: "payment-1", amount: 219_999, gross_amount: 300_000 }), advances_from_other_months },
    ]);
    renderPage(<EmployeePage id={anEmployee().id} />);

    const table = await screen.findByRole("table", { name: /^Salário lançado/ });
    expect(await within(table).findByText(/^A pagar:/)).toHaveTextContent("A pagar: R$ 2.199,99, já sem o vale");
  });

  it("says what a paid month paid also after its vale was canceled", async () => {
    serveEmployee(anEmployee({ salary: 300000 }));
    serveSalaryLaunches([aLaunch({ amount: 300000, title_status: "settled", open_amount: 0 })]);
    const advance_carry = {
      deductions: [{ salary_id: "payment-1", month: "2026-09", amount: 50_000, paid: true }],
      waiting_amount: 0,
      stopped_by_month: null,
    };
    serveEmployeePayments([
      anEmployeePayment({ id: "payment-1", amount: 250_000, gross_amount: 300_000 }),
      { ...anEmployeePayment({ id: "vale", kind: "advance", amount: 50_000, status: "canceled" }), advance_carry },
    ]);
    renderPage(<EmployeePage id={anEmployee().id} />);

    const table = await screen.findByRole("table", { name: /^Salário lançado/ });
    expect(await within(table).findByText(/^Pago:/)).toHaveTextContent("Pago: R$ 2.500,00, já sem o vale");
  });

  it("keeps today's texts with a vale that doesn't go on to other months", async () => {
    serveEmployee(anEmployee({ salary: 300000 }));
    serveSalaryLaunches([aLaunch({ amount: 300000, open_amount: 250000 })]);
    serveEmployeePayments([
      { ...anEmployeePayment({ id: "payment-1", amount: 250_000, gross_amount: 300_000 }), advances_from_other_months: [] },
      { ...anEmployeePayment({ id: "vale", kind: "advance", amount: 50_000, deducted_amount: 50_000 }), advance_carry: null },
    ]);
    const { queryClient } = renderPage(<EmployeePage id={anEmployee().id} />);

    const table = await screen.findByRole("table", { name: /^Salário lançado/ });
    await waitFor(() => expect(queryClient.getQueryData(salaryKeys.payments(anEmployee().partner_id))).toBeDefined());
    expect(within(table).getByText("R$ 3.000,00").closest("td")).toHaveTextContent(/^R\$ 3\.000,00$/);
    expect(screen.queryByText(/já sem o vale|Falta descontar/)).not.toBeInTheDocument();
  });

  it("neither reads nor shows a vale without employee_payment:read", async () => {
    serveEmployee(anEmployee({ salary: 300000 }));
    serveSalaryLaunches([aLaunch()]);
    const queries = serveEmployeePayments([], 80_001);
    const { queryClient } = renderPage(<EmployeePage id={anEmployee().id} />, { membership: restrictedTo("employee:read") });

    expect(await screen.findByRole("heading", { level: 1, name: "José da Silva" })).toBeInTheDocument();
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(queries).toEqual([]);
    expect(screen.queryByText(/de vale/)).not.toBeInTheDocument();
  });

  it("reads what is left again when the page is opened again", async () => {
    const queryClient = createTestQueryClient();
    queryClient.setQueryDefaults(salaryKeys.all, { staleTime: DEFAULT_STALE_TIME });
    const open = (left: number) => {
      serveSalaryLaunches([aLaunch({ amount: 300000, title_status: "partial", open_amount: left })]);
      return renderPage(<EmployeePage id={anEmployee().id} />, { queryClient });
    };
    serveEmployee(anEmployee({ salary: 300000 }));
    const { unmount } = open(200000);
    expect((await screen.findAllByText(/^Falta/))[0]).toHaveTextContent("Falta R$ 2.000,00");
    unmount();
    open(100000);

    await waitFor(() => expect(screen.getAllByText(/^Falta/)[0]).toHaveTextContent("Falta R$ 1.000,00"));
  });

  it("stops launching from a month on, listing what leaves Contas a pagar", async () => {
    serveEmployee(anEmployee({ salary: 250000 }));
    serveSalaryLaunches([
      aLaunch({ id: "not-launched", due_month: "2026-12", reference_month: "2026-11", status: "pending", open_amount: null }),
      aLaunch({ id: "open", due_month: "2026-11", reference_month: "2026-10", open_amount: 200000 }),
      aLaunch({ id: "partial", title_status: "partial", open_amount: 100000 }),
    ]);
    const bodies: unknown[] = [];
    server.use(
      http.post("/employees/{id}/salary-launches/stop", async ({ request, response }) => {
        bodies.push(await jsonOf(request));
        return response(200).json({
          data: {
            stops: [{ first_month: "2026-09", last_month: null, reason: "Afastado" }],
            canceled_months: ["2026-10"],
            launched_months: [],
          },
        });
      }),
    );
    renderPage(<EmployeePage id={anEmployee().id} />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Parar de lançar" }));

    const dialog = await screen.findByRole("dialog", { name: "Parar de lançar o salário" });
    const month = within(dialog).getByLabelText("Mês do salário");
    await user.clear(month);
    await user.type(month, "092026");
    expect(await within(dialog).findByText(/^10\/2026:/)).toHaveTextContent("10/2026: R$ 2.000,00");
    expect(within(dialog).getByText(/^11\/2026:/)).toHaveTextContent("11/2026: R$ 2.500,00");
    expect(within(dialog).queryByText(/^09\/2026:/)).not.toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Parar de lançar" }));
    expect(await within(dialog).findByText("Informe o motivo da parada.")).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await user.type(within(dialog).getByLabelText("Motivo"), "Afastado");
    await user.click(within(dialog).getByRole("button", { name: "Parar de lançar" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(bodies).toEqual([{ month: "2026-09", only_this_month: false, reason: "Afastado" }]);
  });

  it("shows the stop and resumes from a month", async () => {
    serveEmployee(anEmployee({ salary: 250000 }));
    serveSalaryLaunches(
      [aLaunch({ status: "canceled", cancel_reason: "stopped" })],
      [{ first_month: "2026-09", last_month: null, reason: "Afastado" }],
    );
    const bodies: unknown[] = [];
    server.use(
      http.post("/employees/{id}/salary-launches/resume", async ({ request, response }) => {
        bodies.push(await jsonOf(request));
        return response(200).json({ data: { stops: [], canceled_months: [], launched_months: ["2026-10"] } });
      }),
    );
    renderPage(<EmployeePage id={anEmployee().id} />);
    const user = userEvent.setup();
    expect(await screen.findByText("Salário parado a partir de 09/2026. Motivo: Afastado")).toBeInTheDocument();
    expect(screen.getAllByText("Cancelada: salário parado").length).toBeGreaterThan(0);
    expect(screen.queryByRole("button", { name: "Parar de lançar" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Voltar a lançar" }));

    const dialog = await screen.findByRole("dialog", { name: "Voltar a lançar o salário" });
    const month = within(dialog).getByLabelText("Primeiro mês do salário");
    await user.clear(month);
    await user.type(month, "102026");
    await user.click(within(dialog).getByRole("button", { name: "Voltar a lançar" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(bodies).toEqual([{ month: "2026-10" }]);
  });

  it("offers no stop to who can't set salaries", async () => {
    serveEmployee(anEmployee({ salary: 250000 }));
    serveSalaryLaunches([aLaunch()]);
    renderPage(<EmployeePage id={anEmployee().id} />, {
      membership: restrictedTo("employee:read", "employee_payment:read"),
    });
    expect((await screen.findAllByText("Em aberto")).length).toBeGreaterThan(0);
    expect(screen.queryByRole("button", { name: "Parar de lançar" })).not.toBeInTheDocument();
  });

  it("shows the days of a proportional month", async () => {
    serveEmployee(anEmployee({ salary: 300000 }));
    serveSalaryLaunches([aLaunch({ due_month: "2026-12", reference_month: "2026-11", amount: 110000, worked_days: 11 })]);
    renderPage(<EmployeePage id={anEmployee().id} />);
    expect((await screen.findAllByText("Proporcional: 11 de 30 dias")).length).toBeGreaterThan(0);
  });

  it("shows the month informed as paid", async () => {
    serveEmployee(anEmployee({ salary: 250000, salary_informed_paid_month: "2026-09" }));
    serveSalaryLaunches([aLaunch()]);
    renderPage(<EmployeePage id={anEmployee().id} />);
    expect(await screen.findByText("09/2026: informado como pago")).toBeInTheDocument();
  });

  it("keeps the overdue alert for a terminated employee and offers no action to a read-only member", async () => {
    serveEmployee(anEmployee({ salary: 250000, terminated_on: "2026-09-30", status: "terminated" }));
    serveSalaryLaunches([aLaunch({ title_overdue: true, title_id: "t2" })]);
    renderPage(<EmployeePage id={anEmployee().id} />);
    expect(await screen.findByText(/^Salário 09\/2026 vencido há/)).toBeInTheDocument();
  });

  it("invites to inform the salary when none is set, and hides the section without employee_payment:read", async () => {
    serveEmployee(anEmployee({ salary: null }));
    serveSalaryLaunches([]);
    const { unmount } = renderPage(<EmployeePage id={anEmployee().id} />);
    expect(await screen.findByRole("link", { name: "Informar o salário" })).toHaveAttribute("href", "/funcionarios/01960000-0000-7000-8000-000000005e01/editar");
    unmount();
    renderPage(<EmployeePage id={anEmployee().id} />, { membership: restrictedTo("employee:read", "employee:update") });
    expect(await screen.findByRole("heading", { level: 1, name: "José da Silva" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Salário lançado" })).not.toBeInTheDocument();
  });

  it("does not offer the section to a Diarista", async () => {
    serveEmployee(anEmployee({ kind: "day_laborer" }));
    renderPage(<EmployeePage id={anEmployee().id} />);
    expect(await screen.findByRole("heading", { level: 1, name: "José da Silva" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Salário lançado" })).not.toBeInTheDocument();
  });
});
