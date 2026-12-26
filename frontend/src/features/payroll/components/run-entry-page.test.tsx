import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { router } from "@/test/navigation";
import { aDraftEmployee, aRubric, aRunData, aRunEmployee } from "@/test/payroll/factories";
import { anError, serveRubrics, serveRunEntry } from "@/test/payroll/handlers";
import { renderPayrollPage } from "@/test/payroll/render";
import { restrictedTo } from "@/test/render";
import { failTheReread } from "@/test/reread";

import { RunEntryPage } from "./run-entry-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 120_000 });

const days = aRubric({ id: "01960000-0000-7000-8000-00000000r878", code: "8781", description: "Dias normais", management_category: "salary" });
const overtime = aRubric();
const inss = aRubric({
  id: "01960000-0000-7000-8000-00000000r998",
  code: "998",
  description: "INSS",
  nature: "deduction",
  in_inss_base: false,
  in_fgts_base: false,
  in_irrf_base: false,
  management_category: "employee_inss",
});
const RUBRICS = [days, overtime, inss];

const ana = aDraftEmployee();
const bruno = aDraftEmployee({
  employee_id: "01960000-0000-7000-8000-0000000e1002",
  partner_id: "01960000-0000-7000-8000-0000000e2002",
  employee_name: "Bruno Lima",
  job_title: "Operador de secador",
  base_salary: 280_000,
});

async function pickOption(trigger: HTMLElement, name: string | RegExp) {
  await userEvent.click(trigger);
  await userEvent.click(await screen.findByRole("option", { name }));
}

async function typeMoney(name: string, cents: string, scope: HTMLElement = document.body) {
  const input = within(scope).getByRole("textbox", { name });
  await userEvent.clear(input);
  await userEvent.type(input, cents);
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-11-14T13:00:00Z") });
});

afterEach(() => {
  vi.useRealTimers();
  router.push.mockReset();
});

describe("RunEntryPage, new run", () => {
  it("prefills the current employees, adds up the lines and records the whole run", async () => {
    const success = vi.spyOn(notify, "success");
    serveRubrics(RUBRICS);
    const served = serveRunEntry({ draft: [ana, bruno] });
    const { container } = renderPayrollPage(<RunEntryPage />);

    const anaBlock = await screen.findByRole("region", { name: "Ana Souza" });
    expect(served.drafts[0].get("competence")).toBe("2026-10-01");
    expect(served.drafts[0].get("run_type")).toBe("monthly");
    expect(screen.getByRole("heading", { level: 1, name: "Registrar folha" })).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Competência" })).toHaveValue("10/2026");
    expect(within(anaBlock).getByRole("textbox", { name: "Cargo" })).toHaveValue("Tratorista");
    expect(within(anaBlock).getByRole("textbox", { name: "Horas/mês" })).toHaveValue("220,00");
    expect(screen.getByRole("region", { name: "Bruno Lima" })).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Remover Bruno Lima da folha" }));
    await waitFor(() => expect(screen.queryByRole("region", { name: "Bruno Lima" })).not.toBeInTheDocument());

    await pickOption(within(anaBlock).getByRole("combobox", { name: "Rubrica 1" }), /^8781 Dias normais/);
    await userEvent.type(within(anaBlock).getByRole("textbox", { name: "Referência 1 (opcional)" }), "30");
    await typeMoney("Valor 1", "310000", anaBlock);
    await userEvent.click(within(anaBlock).getByRole("button", { name: "Adicionar rubrica" }));
    await pickOption(within(anaBlock).getByRole("combobox", { name: "Rubrica 2" }), /^998 INSS/);
    await typeMoney("Valor 2", "34000", anaBlock);
    expect(within(anaBlock).getByText("Desconto")).toBeInTheDocument();
    for (const [name, value] of [
      ["Base INSS", "310000"],
      ["Base FGTS", "310000"],
      ["Valor FGTS", "24800"],
      ["Base IRRF", "276000"],
    ] as const) {
      await typeMoney(name, value, anaBlock);
    }
    expect(within(anaBlock).getByText(/Líquido/).closest("p")).toHaveTextContent("2.760,00");

    await userEvent.click(screen.getByRole("button", { name: "Registrar folha" }));
    expect(await screen.findAllByText("Informe os três totais do contador.")).toHaveLength(1);
    expect(screen.getByRole("textbox", { name: "Proventos do contador" })).toHaveFocus();
    expect(screen.getByRole("textbox", { name: "Líquido do contador" })).toHaveAccessibleDescription(
      "Informe os três totais do contador.",
    );
    expect(served.recorded).toEqual([]);

    await typeMoney("Proventos do contador", "310000");
    await typeMoney("Descontos do contador", "34000");
    await typeMoney("Líquido do contador", "276000");
    expect((await screen.findAllByText("Confere")).length).toBeGreaterThan(0);
    await userEvent.click(screen.getByRole("button", { name: "Registrar folha" }));

    await waitFor(() => expect(served.recorded).toHaveLength(1));
    expect(served.recorded[0]).toEqual({
      competence: "2026-10-01",
      run_type: "monthly",
      label: null,
      reported: { earnings: 310_000, deductions: 34_000, net: 276_000 },
      employees: [
        {
          employee_id: ana.employee_id,
          job_title: "Tratorista",
          base_salary: 310_000,
          monthly_hours: 22_000,
          inss_base: 310_000,
          fgts_base: 310_000,
          fgts_amount: 24_800,
          irrf_base: 276_000,
          lines: [
            { rubric_id: days.id, reference: 30_000, amount: 310_000 },
            { rubric_id: inss.id, reference: null, amount: 34_000 },
          ],
        },
      ],
    });
    await waitFor(() => expect(success).toHaveBeenCalledWith("Folha de 10/2026 registrada."));
    expect(router.push).toHaveBeenCalledWith("/folha/run-new");
  });

  it("warns when the typed totals differ from the accountant's, without blocking", async () => {
    serveRubrics(RUBRICS);
    serveRunEntry({ draft: [ana] });
    renderPayrollPage(<RunEntryPage />);

    const anaBlock = await screen.findByRole("region", { name: "Ana Souza" });
    await pickOption(within(anaBlock).getByRole("combobox", { name: "Rubrica 1" }), /^8781 Dias normais/);
    await typeMoney("Valor 1", "310000", anaBlock);
    await typeMoney("Proventos do contador", "311200");
    await typeMoney("Descontos do contador", "0");
    await typeMoney("Líquido do contador", "311200");
    expect(
      await screen.findByText(
        "Os totais que você digitou não batem com os do contador. Você pode registrar assim; a diferença fica marcada na folha.",
      ),
    ).toBeInTheDocument();
  });

  it("shows run_exists with the link to the existing run", async () => {
    serveRubrics(RUBRICS);
    serveRunEntry({
      draft: [ana],
      recordFailure: {
        status: 409,
        body: { error: { code: "run_exists", message: "Já existe.", field: null, run_id: "run-existing" } },
      },
    });
    renderPayrollPage(<RunEntryPage />);

    const anaBlock = await screen.findByRole("region", { name: "Ana Souza" });
    await pickOption(within(anaBlock).getByRole("combobox", { name: "Rubrica 1" }), /^8781 Dias normais/);
    await typeMoney("Valor 1", "310000", anaBlock);
    for (const name of ["Base INSS", "Base FGTS", "Valor FGTS", "Base IRRF"]) await typeMoney(name, "0", anaBlock);
    await typeMoney("Proventos do contador", "310000");
    await typeMoney("Descontos do contador", "0");
    await typeMoney("Líquido do contador", "310000");
    await userEvent.click(screen.getByRole("button", { name: "Registrar folha" }));

    expect(
      await screen.findByText("Já existe uma folha Mensal de 10/2026. Para mudar, corrija a que existe."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Abrir a folha" })).toHaveAttribute("href", "/folha/run-existing");
  });

  it("puts an indexed 422 field under that line", async () => {
    serveRubrics(RUBRICS);
    const served422 = serveRunEntry({
      draft: [ana],
      recordFailure: {
        status: 422,
        body: anError("rubric_inactive", "Rubrica 8781 inativa.", "employees[0].lines[0].rubric_id"),
      },
    });
    renderPayrollPage(<RunEntryPage />);

    const anaBlock = await screen.findByRole("region", { name: "Ana Souza" });
    await pickOption(within(anaBlock).getByRole("combobox", { name: "Rubrica 1" }), /^8781 Dias normais/);
    await typeMoney("Valor 1", "310000", anaBlock);
    for (const name of ["Base INSS", "Base FGTS", "Valor FGTS", "Base IRRF"]) await typeMoney(name, "0", anaBlock);
    await typeMoney("Proventos do contador", "310000");
    await typeMoney("Descontos do contador", "0");
    await typeMoney("Líquido do contador", "310000");
    await userEvent.click(screen.getByRole("button", { name: "Registrar folha" }));

    await waitFor(() => expect(served422.recorded).toHaveLength(1));
    expect(await within(anaBlock).findByText("Rubrica 8781 inativa.")).toBeInTheDocument();
  });

  it("asks for the label of a vacation run", async () => {
    serveRubrics(RUBRICS);
    serveRunEntry({ draft: [ana] });
    renderPayrollPage(<RunEntryPage />);

    await pickOption(await screen.findByRole("combobox", { name: "Tipo da folha" }), "Férias");
    expect(
      screen.getByText("Os valores desta folha consomem as provisões de férias e de 13º dos funcionários."),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Registrar folha" }));
    expect(await screen.findByText("Informe a identificação da folha.")).toBeInTheDocument();
  });

  it("sends to the rubrics when the catalog is empty, and forbids without payroll:create", async () => {
    serveRubrics([]);
    serveRunEntry({ draft: [ana] });
    const { unmount } = renderPayrollPage(<RunEntryPage />);
    expect(await screen.findByRole("heading", { name: "Nenhuma rubrica cadastrada" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar rubricas" })).toHaveAttribute("href", "/folha/configuracoes/rubricas");
    unmount();

    renderPayrollPage(<RunEntryPage />, { membership: restrictedTo("payroll:read") });
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });
});

describe("RunEntryPage, correction", () => {
  const removed = aRunEmployee({
    id: "re-2",
    employee_id: "01960000-0000-7000-8000-0000000e1003",
    partner_id: "01960000-0000-7000-8000-0000000e2003",
    employee_name: null,
    employee_purged: true,
    job_title: null,
  });
  const run = aRunData({ employees: [aRunEmployee(), removed], number: 2, current_number: 2 });

  it("loads the current version read-only in month and type, requires the reason and sends a new version", async () => {
    const success = vi.spyOn(notify, "success");
    serveRubrics(RUBRICS);
    const served = serveRunEntry({ run });
    renderPayrollPage(<RunEntryPage />, { searchParams: `?corrigir=${run.id}` });

    expect(await screen.findByRole("heading", { level: 1, name: "Corrigir folha de 10/2026" })).toBeInTheDocument();
    expect(screen.getByText("Você está corrigindo a versão 2. Salvar cria a versão 3.")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Competência" })).not.toBeInTheDocument();
    expect(screen.getByText("Mensal")).toBeInTheDocument();
    await waitFor(() => expect(served.drafts[0]?.get("competence")).toBe("2026-10-01"));

    const removedBlock = screen.getByRole("region", { name: "Funcionário removido" });
    expect(
      within(removedBlock).getByText("Este funcionário foi removido do cadastro. As linhas dele continuam na folha e nos totais."),
    ).toBeInTheDocument();
    expect(within(removedBlock).queryByRole("textbox", { name: "Cargo" })).not.toBeInTheDocument();
    expect(screen.getByText("Esta será a versão 3 da folha de 10/2026. A versão 2 continua no histórico.")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Registrar correção" }));
    expect(await screen.findByText("Informe o motivo da correção.")).toBeInTheDocument();
    expect(served.corrected).toEqual([]);

    await userEvent.type(screen.getByRole("textbox", { name: "Motivo da correção" }), "Contador corrigiu o IRRF");
    await userEvent.click(screen.getByRole("button", { name: "Registrar correção" }));

    await waitFor(() => expect(served.corrected).toHaveLength(1));
    const body = served.corrected[0].body;
    expect(served.corrected[0].id).toBe(run.id);
    expect(body.base_number).toBe(2);
    expect(body.reason).toBe("Contador corrigiu o IRRF");
    expect(body.reported).toEqual(run.reported);
    expect(body.employees.map((employee) => [employee.employee_id, employee.job_title])).toEqual([
      [run.employees[0].employee_id, "Tratorista"],
      [removed.employee_id, null],
    ]);
    expect(body.employees[0].lines).toEqual([
      { rubric_id: days.id, reference: 30_000, amount: 310_000 },
      { rubric_id: overtime.id, reference: 12_500, amount: 16_875 },
      { rubric_id: inss.id, reference: null, amount: 34_000 },
    ]);
    await waitFor(() =>
      expect(success).toHaveBeenCalledWith("Correção da folha de 10/2026 registrada. Agora ela está na versão 3."),
    );
    expect(router.push).toHaveBeenCalledWith(`/folha/${run.id}`);
  });

  it("keeps the typed values on run_changed and reloads the newer version on request", async () => {
    serveRubrics(RUBRICS);
    const served = serveRunEntry({ run, changedByOther: true });
    renderPayrollPage(<RunEntryPage />, { searchParams: `?corrigir=${run.id}` });

    const reason = await screen.findByRole("textbox", { name: "Motivo da correção" });
    await userEvent.type(reason, "Primeira tentativa");
    await userEvent.click(screen.getByRole("button", { name: "Registrar correção" }));

    expect(await screen.findByText("A folha mudou enquanto você corrigia")).toBeInTheDocument();
    expect(screen.getByText("A folha mudou desde que você a abriu. Abra de novo e refaça a correção.")).toBeInTheDocument();
    expect(screen.getByText("O que você digitou continua nesta tela até você recarregar.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a versão atual" })).toHaveAttribute("target", "_blank");
    expect(screen.getByRole("textbox", { name: "Motivo da correção" })).toHaveValue("Primeira tentativa");

    await userEvent.click(screen.getByRole("button", { name: "Recarregar a folha" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Recarregar e perder o que você digitou?" });
    await userEvent.click(within(confirm).getByRole("button", { name: "Recarregar" }));
    expect(await screen.findByText("Folha recarregada na versão 3.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Motivo da correção" })).toHaveValue("");

    await userEvent.type(screen.getByRole("textbox", { name: "Motivo da correção" }), "Segunda tentativa");
    await userEvent.click(screen.getByRole("button", { name: "Registrar correção" }));
    await waitFor(() => expect(served.corrected).toHaveLength(2));
    expect(served.corrected.map((each) => each.body.base_number)).toEqual([2, 3]);
  });

  it("shows the 422 on job_title as one form-level message", async () => {
    serveRubrics(RUBRICS);
    serveRunEntry({
      run,
      correctFailure: { status: 422, body: anError("invalid", "Informe o cargo, com até 120 caracteres.", "job_title") },
    });
    renderPayrollPage(<RunEntryPage />, { searchParams: `?corrigir=${run.id}` });

    await userEvent.type(await screen.findByRole("textbox", { name: "Motivo da correção" }), "Inclusão de funcionário");
    await userEvent.click(screen.getByRole("button", { name: "Registrar correção" }));
    expect(await screen.findByText("Informe o cargo dos funcionários incluídos nesta correção.")).toBeInTheDocument();
  });

  it("refuses to correct a reversed run", async () => {
    serveRubrics(RUBRICS);
    serveRunEntry({ run: aRunData({ void: true, kind: "reversal", employees: [] }) });
    renderPayrollPage(<RunEntryPage />, { searchParams: `?corrigir=${run.id}` });

    expect(
      await screen.findByText(
        "Esta folha foi estornada e não pode ser corrigida. Para registrar a folha certa, crie uma nova folha.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para a folha" })).toHaveAttribute("href", `/folha/${run.id}`);
    expect(screen.getByRole("link", { name: "Nova folha" })).toHaveAttribute("href", "/folha/nova");
  });

  it("keeps the typed values when reading the lists again fails", async () => {
    serveRubrics(RUBRICS);
    serveRunEntry({ draft: [ana] });
    const { queryClient } = renderPayrollPage(<RunEntryPage />);
    await screen.findByRole("region", { name: "Ana Souza" });
    await typeMoney("Proventos do contador", "310000");
    const typed = screen.getByRole("textbox", { name: "Proventos do contador" });
    await failTheReread(queryClient, "/payroll/rubrics");
    expect(typed).toBeInTheDocument();
    expect(typed).toHaveDisplayValue(/3\.100,00/);
  });
});
