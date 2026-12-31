import { act, configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany, aPartner, aPartnerListItem, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import { anEmployee } from "../test/factories";
import { jsonOf, renderPage, serveEmployee } from "../test/helpers";
import { serveSalaryPreview } from "../test/salary-helpers";
import { EmployeeCreatePage, EmployeeEditPage } from "./employee-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Calls = { partners: Record<string, unknown>[]; patches: Record<string, unknown>[]; employees: Record<string, unknown>[] };

const SALARY_CATEGORY = "01960000-0000-7000-8000-00000000ca01";

const SECTOR = {
  id: "01960000-0000-7000-8000-00000000cc01",
  kind: "silo",
  name: "Silo 3",
  field_id: null,
  system: false,
  version: 1,
  created_at: "2026-10-01T12:00:00Z",
  deleted_at: null,
};

function serveSalaryCategories() {
  server.use(
    http.get("/categories", ({ response }) =>
      response(200).json({
        data: [{ id: SALARY_CATEGORY, name: "Salários", kind: "expense", system_key: null, is_payroll: false, created_at: "2026-10-01T12:00:00Z", deleted_at: null }],
        meta: { page: 1, per_page: 100, total: 1 },
      }),
    ),
  );
}

function servePartnerFlow({
  found = [],
  employeeError,
}: {
  found?: ReturnType<typeof aPartner>[];
  employeeError?: () => ReturnType<typeof errorBody> | null;
} = {}): Calls {
  const calls: Calls = { partners: [], patches: [], employees: [] };
  serveSalaryCategories();
  server.use(
    http.get("/partners", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      return response(200).json({ data: found.map(aPartnerListItem), meta: { page: 1, per_page: Number(query.get("per_page")), total: found.length } });
    }),
    http.post("/partners", async ({ request, response }) => {
      calls.partners.push(await jsonOf(request));
      return response(201).json({ data: aPartner({ id: "new-partner", name: "José da Silva", types: ["employee"] }) });
    }),
    http.patch("/partners/{id}", async ({ request, response }) => {
      calls.patches.push(await jsonOf(request));
      return response(200).json({ data: { ...(found[0] ?? aPartner()), types: ["producer", "employee"] } });
    }),
    http.post("/employees", async ({ request, response }) => {
      calls.employees.push(await jsonOf(request));
      const error = employeeError?.();
      if (error) return response(409).json(error);
      return response(201).json({ data: anEmployee({ id: "new-employee" }) });
    }),
  );
  return calls;
}

async function fillPerson(user: ReturnType<typeof userEvent.setup>, { withName = true } = {}) {
  await user.type(await screen.findByLabelText("CPF ou CNPJ"), "529.982.247-25");
  if (withName) {
    await user.type(screen.getByLabelText("Nome"), "José da Silva");
    await user.type(screen.getByLabelText(/^Celular/), "14999999999");
  }
  await user.click(screen.getByRole("button", { name: "Continuar" }));
}

describe("EmployeeCreatePage", () => {
  beforeEach(() => {
    resetNavigation();
    sessionStorage.clear();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
    serveSalaryPreview([]);
  });
  afterEach(() => vi.useRealTimers());

  it("creates the person as Funcionário and registers the employee in one go", async () => {
    const calls = servePartnerFlow();
    renderPage(<EmployeeCreatePage />);
    const user = userEvent.setup();
    expect(await seriousAxeViolations(document.body)).toEqual([]);

    await fillPerson(user);
    await user.type(await screen.findByLabelText("Função"), "Operador de secador");
    expect(screen.getByLabelText("Admissão")).toHaveValue("16/10/2026");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    await user.type(await screen.findByLabelText("Salário mensal bruto"), "250000");
    await user.click(await screen.findByRole("combobox", { name: /Categoria do salário/ }));
    await user.click(await screen.findByRole("option", { name: "Salários" }));
    await user.click(screen.getByRole("button", { name: "Cadastrar funcionário" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/funcionarios/new-employee"));
    expect(calls.partners[0]).toMatchObject({ document: "52998224725", name: "José da Silva", phone: "+5514999999999", types: ["employee"] });
    expect(calls.employees[0]).toEqual({
      partner_id: "new-partner",
      kind: "registered",
      job_title: "Operador de secador",
      admitted_on: "2026-10-16",
      notes: null,
      salary: 250000,
      salary_category_id: SALARY_CATEGORY,
    });
  });

  it("follows the kind in the day's list until someone chooses for the person", async () => {
    const calls = servePartnerFlow();
    renderPage(<EmployeeCreatePage />);
    const user = userEvent.setup();
    await fillPerson(user);
    const byKind = await screen.findByRole("radio", { name: "Conforme o tipo" });
    expect(byKind).toBeChecked();
    expect(byKind).toHaveAccessibleDescription("Registrado aparece mesmo sem marcação.");
    await user.click(screen.getByRole("radio", { name: "PJ" }));
    expect(byKind).toHaveAccessibleDescription("PJ aparece só quando bate o ponto.");
    await user.click(screen.getByRole("radio", { name: "Diarista" }));
    expect(byKind).toHaveAccessibleDescription("Diarista aparece só quando bate o ponto.");
    expect(byKind).toBeChecked();
    await user.click(screen.getByRole("radio", { name: "Aparece mesmo sem marcação" }));
    await user.type(screen.getByLabelText("Função"), "Colheita");
    await user.click(screen.getByRole("button", { name: "Cadastrar funcionário" }));
    await waitFor(() => expect(calls.employees).toHaveLength(1));
    expect(calls.employees[0]).toMatchObject({ kind: "day_laborer", expected_to_punch: true });
  });

  it("sends the sector chosen, and none when the person has no sector", async () => {
    server.use(http.get("/payroll/cost-centers", ({ response }) => response(200).json({ data: [SECTOR] })));
    const calls = servePartnerFlow();
    renderPage(<EmployeeCreatePage />);
    const user = userEvent.setup();
    await fillPerson(user);
    await user.type(await screen.findByLabelText("Função"), "Operador de secador");
    await user.click(await screen.findByRole("combobox", { name: /Setor/ }));
    await user.click(await screen.findByRole("option", { name: "Silo 3" }));
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    await user.type(await screen.findByLabelText("Salário mensal bruto"), "250000");
    await user.click(await screen.findByRole("combobox", { name: /Categoria do salário/ }));
    await user.click(await screen.findByRole("option", { name: "Salários" }));
    await user.click(screen.getByRole("button", { name: "Cadastrar funcionário" }));

    await waitFor(() => expect(calls.employees).toHaveLength(1));
    expect(calls.employees[0]).toMatchObject({ cost_center_id: SECTOR.id });
  });

  it("creates the person without a celular and sends no phone", async () => {
    const calls = servePartnerFlow();
    renderPage(<EmployeeCreatePage />);
    const user = userEvent.setup();

    await user.type(await screen.findByLabelText("CPF ou CNPJ"), "529.982.247-25");
    await user.type(screen.getByLabelText("Nome"), "José da Silva");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    await user.type(await screen.findByLabelText("Função"), "Operador de secador");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    await user.type(await screen.findByLabelText("Salário mensal bruto"), "250000");
    await user.click(await screen.findByRole("combobox", { name: /Categoria do salário/ }));
    await user.click(await screen.findByRole("option", { name: "Salários" }));
    await user.click(screen.getByRole("button", { name: "Cadastrar funcionário" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/funcionarios/new-employee"));
    expect(calls.partners[0]).toEqual({ document: "52998224725", name: "José da Silva", types: ["employee"] });
  });

  it("adds the type to a partner found by CPF and changes the words for a diarista", async () => {
    const producer = aPartner({ id: "p-joao", name: "João da Silva", document: "52998224725", types: ["producer"] });
    const calls = servePartnerFlow({ found: [producer] });
    renderPage(<EmployeeCreatePage />);
    const user = userEvent.setup();

    await user.type(await screen.findByLabelText("CPF ou CNPJ"), "529.982.247-25");
    expect(await screen.findByText(/Já existe um cadastro com este CPF: João da Silva \(Produtor\)/)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    await user.click(await screen.findByRole("radio", { name: "Diarista" }));
    expect(screen.getByLabelText("Início")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Cadastrar funcionário" }));
    expect(await screen.findByText("Informe a função.")).toBeInTheDocument();
    await user.type(screen.getByLabelText("Função"), "Colheita");
    await user.click(screen.getByRole("button", { name: "Cadastrar funcionário" }));

    await waitFor(() => expect(calls.employees).toHaveLength(1));
    expect(calls.partners).toHaveLength(0);
    expect(calls.patches[0]).toEqual({ types: ["producer", "employee"] });
    expect(calls.employees[0]).toMatchObject({ partner_id: "p-joao", kind: "day_laborer" });
  });

  it("finds the partner by CPF even when another listed partner has no document", async () => {
    const producer = aPartner({ id: "p-joao", name: "João da Silva", document: "52998224725", types: ["producer"] });
    const incomplete = aPartner({ id: "p-sem", name: "Sem Documento", document: null, types: ["producer"] });
    servePartnerFlow({ found: [incomplete, producer] });
    renderPage(<EmployeeCreatePage />);
    const user = userEvent.setup();

    await user.type(await screen.findByLabelText("CPF ou CNPJ"), "529.982.247-25");
    expect(await screen.findByText(/Já existe um cadastro com este CPF: João da Silva \(Produtor\)/)).toBeInTheDocument();
  });

  it("keeps the saved partner when the employee fails, and the next try only registers the employee", async () => {
    let fail = true;
    const calls = servePartnerFlow({
      employeeError: () => (fail ? errorBody("employee_exists", "Esta pessoa já é funcionário ativo desta companhia.") : null),
    });
    renderPage(<EmployeeCreatePage />);
    const user = userEvent.setup();
    await fillPerson(user);
    await user.click(await screen.findByRole("radio", { name: "Diarista" }));
    await user.type(await screen.findByLabelText("Função"), "Colheita");
    await user.click(screen.getByRole("button", { name: "Cadastrar funcionário" }));

    expect(await screen.findByText("Esta pessoa já é funcionário ativo desta companhia.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver os funcionários" })).toHaveAttribute(
      "href",
      "/funcionarios?parceiro=new-partner&situacao=all",
    );
    fail = false;
    await user.click(screen.getByRole("button", { name: "Cadastrar funcionário" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/funcionarios/new-employee"));
    expect(calls.partners).toHaveLength(1);
    expect(calls.employees).toHaveLength(2);
  });

  it("links to the employees from the salary step when the person is already one", async () => {
    servePartnerFlow({ employeeError: () => errorBody("employee_exists", "Esta pessoa já é funcionário ativo desta companhia.") });
    renderPage(<EmployeeCreatePage />);
    const user = userEvent.setup();
    await fillPerson(user);
    await user.type(await screen.findByLabelText("Função"), "Operador de secador");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    await user.type(await screen.findByLabelText("Salário mensal bruto"), "250000");
    await user.click(await screen.findByRole("combobox", { name: /Categoria do salário/ }));
    await user.click(await screen.findByRole("option", { name: "Salários" }));
    await user.click(screen.getByRole("button", { name: "Cadastrar funcionário" }));

    expect(await screen.findByRole("link", { name: "Ver os funcionários" })).toBeInTheDocument();
    expect(screen.getByLabelText("Salário mensal bruto")).toBeInTheDocument();
  });

  it("validates the person's step", async () => {
    servePartnerFlow();
    renderPage(<EmployeeCreatePage />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("Informe o CPF ou CNPJ.")).toBeInTheDocument();
    expect(screen.getByText("Informe o nome.")).toBeInTheDocument();
    expect(screen.queryByText("Informe o celular com DDD.")).toBeNull();
  });

  it("still requires the document when a listed partner has none, and does not advance", async () => {
    servePartnerFlow({ found: [aPartner({ id: "p-sem", name: "Sem Documento", document: null, types: ["producer"] })] });
    renderPage(<EmployeeCreatePage />);
    const user = userEvent.setup();
    await user.type(await screen.findByLabelText("Nome"), "Maria Souza");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("Informe o CPF ou CNPJ.")).toBeInTheDocument();
  });

  it("ignores a listed partner without document: the CPF is registered as a new partner, nothing is patched", async () => {
    const calls = servePartnerFlow({ found: [aPartner({ id: "p-sem", name: "Sem Documento", document: null, types: ["producer"] })] });
    renderPage(<EmployeeCreatePage />);
    const user = userEvent.setup();

    await fillPerson(user);
    expect(screen.queryByText(/Já existe um cadastro com este CPF/)).toBeNull();
    await user.type(await screen.findByLabelText("Função"), "Operador de secador");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    await user.type(await screen.findByLabelText("Salário mensal bruto"), "250000");
    await user.click(await screen.findByRole("combobox", { name: /Categoria do salário/ }));
    await user.click(await screen.findByRole("option", { name: "Salários" }));
    await user.click(screen.getByRole("button", { name: "Cadastrar funcionário" }));

    await waitFor(() => expect(calls.employees).toHaveLength(1));
    expect(calls.partners[0]).toMatchObject({ document: "52998224725" });
    expect(calls.patches).toHaveLength(0);
    expect(calls.employees[0]).toMatchObject({ partner_id: "new-partner" });
  });
});

describe("EmployeeEditPage", () => {
  beforeEach(() => resetNavigation());

  it("sends only what changed, with the version, and never the kind", async () => {
    const employee = anEmployee({ notes: "Turno da noite" });
    serveEmployee(employee);
    const bodies: Record<string, unknown>[] = [];
    server.use(
      http.patch("/employees/{id}", async ({ request, response }) => {
        bodies.push(await jsonOf(request));
        return response(200).json({ data: employee });
      }),
    );
    renderPage(<EmployeeEditPage id={employee.id} />);
    const user = userEvent.setup();
    expect(await screen.findByText("Para trocar o tipo, use Mudar tipo na página do funcionário.")).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
    const notes = screen.getByLabelText(/Observações/);
    await user.clear(notes);
    await user.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(bodies).toEqual([{ notes: null, version: 3 }]));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/funcionarios/${employee.id}`));
  });

  it.each([
    { saved: true, from: "Aparece mesmo sem marcação", to: "Conforme o tipo", sent: null },
    { saved: null, from: "Conforme o tipo", to: "Aparece só quando bate o ponto", sent: false },
  ])("changes who shows in the day's list with the keyboard, from $from to $to", async ({ saved, from, to, sent }) => {
    const employee = anEmployee({ expected_to_punch: saved });
    serveEmployee(employee);
    const bodies: Record<string, unknown>[] = [];
    server.use(
      http.patch("/employees/{id}", async ({ request, response }) => {
        bodies.push(await jsonOf(request));
        return response(200).json({ data: employee });
      }),
    );
    renderPage(<EmployeeEditPage id={employee.id} />);
    const user = userEvent.setup();
    const chosen = await screen.findByRole("radio", { name: from });
    expect(screen.getByRole("group", { name: "Ponto do dia" })).toContainElement(chosen);
    expect(chosen).toBeChecked();
    act(() => chosen.focus());
    await user.keyboard("{ArrowUp}");
    expect(screen.getByRole("radio", { name: to })).toBeChecked();
    await user.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(bodies).toEqual([{ expected_to_punch: sent, version: 3 }]));
  });

  it("clears the sector, and names one that was removed", async () => {
    const employee = anEmployee({ cost_center_id: "01960000-0000-7000-8000-00000000cc99" });
    serveEmployee(employee);
    const bodies: Record<string, unknown>[] = [];
    server.use(
      http.get("/payroll/cost-centers", ({ response }) => response(200).json({ data: [SECTOR] })),
      http.patch("/employees/{id}", async ({ request, response }) => {
        bodies.push(await jsonOf(request));
        return response(200).json({ data: employee });
      }),
    );
    renderPage(<EmployeeEditPage id={employee.id} />);
    const user = userEvent.setup();
    const sector = await screen.findByRole("combobox", { name: /Setor/ });
    expect(sector).toHaveTextContent("Setor removido");
    await user.click(sector);
    await user.click(await screen.findByRole("option", { name: "Sem setor" }));
    await user.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(bodies).toEqual([{ cost_center_id: null, version: 3 }]));
  });

  it("saves in the company of the form", async () => {
    const employee = anEmployee();
    serveEmployee(employee);
    const companies: (string | null)[] = [];
    server.use(
      http.patch("/employees/{id}", ({ request, response }) => {
        companies.push(request.headers.get("X-Company-Id"));
        return response(200).json({ data: employee });
      }),
    );
    renderInCompany(<EmployeeEditPage id={employee.id} />, { company: aCompany({ id: "c1" }) });
    const user = userEvent.setup();
    await user.type(await screen.findByLabelText("Função"), " chefe");
    act(() => setActiveCompanyId("c2"));
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(companies).toEqual(["c1"]));
    act(() => setActiveCompanyId("c1"));
  });

  it("keeps the refusal of a closed month on the page", async () => {
    const message =
      "O ponto de 09/2026 já está fechado, e esta alteração mudaria o que ele mostra. Escolha outra data ou peça ao dono para reabrir o mês.";
    serveEmployee(anEmployee());
    server.use(http.patch("/employees/{id}", ({ response }) => response(422).json(errorBody("month_closed", message))));
    renderPage(<EmployeeEditPage id={anEmployee().id} />);
    const user = userEvent.setup();
    await user.type(await screen.findByLabelText("Função"), " chefe");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText(message)).toBeInTheDocument();
  });

  it("shows the conflict with a refresh", async () => {
    serveEmployee(anEmployee());
    server.use(
      http.patch("/employees/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "O registro foi alterado por outra pessoa. Atualize e tente de novo.")),
      ),
    );
    renderPage(<EmployeeEditPage id={anEmployee().id} />);
    const user = userEvent.setup();
    await user.type(await screen.findByLabelText("Função"), " chefe");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("O registro foi alterado por outra pessoa. Atualize e tente de novo.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });
});
