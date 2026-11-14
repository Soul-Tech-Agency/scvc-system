import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { aRubric, aRunData, aRunEmployee } from "@/test/payroll/factories";
import { anError, serveMemberNames, serveRubrics, serveRunDetail } from "@/test/payroll/handlers";
import { renderPayrollPage } from "@/test/payroll/render";
import { restrictedTo } from "@/test/render";

import { RunPage } from "./run-page";

beforeEach(() => {
  serveMemberNames([{ user_id: "01960000-0000-7000-8000-0000000000a1", name: "Ana Clara" }]);
});

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });

const days = aRubric({ id: "01960000-0000-7000-8000-00000000r878", code: "8781", description: "Dias normais", management_category: "salary" });
const overtime = aRubric();
const inss = aRubric({
  id: "01960000-0000-7000-8000-00000000r998",
  code: "998",
  description: "INSS",
  nature: "deduction",
  management_category: "employee_inss",
});
const RUBRICS = [days, overtime, inss];

const removed = aRunEmployee({
  id: "re-2",
  employee_id: "e-removed",
  partner_id: "p-removed",
  employee_name: null,
  employee_purged: true,
  job_title: null,
  totals: { earnings: 100_000, deductions: 0, net: 100_000 },
  fgts_amount: 8_000,
  lines: [{ rubric_id: days.id, nature: "earning", reference: null, amount: 100_000, position: 0 }],
});
const v1 = aRunData({ number: 1, current_number: 1, created_at: "2026-11-03T12:00:00Z" });
const v2 = aRunData({
  number: 2,
  reason: "Contador corrigiu o IRRF",
  current_number: 2,
  source: "file_import",
  employees: [aRunEmployee(), removed],
  totals: { earnings: 426_875, deductions: 34_000, net: 392_875 },
  reported: { earnings: 426_875, deductions: 34_000, net: 391_675 },
  totals_status: "differs",
  created_at: "2026-11-04T18:10:00Z",
});

describe("RunPage", () => {
  it("shows the header, the totals against the accountant's and the employees with the removed one", async () => {
    serveRubrics(RUBRICS);
    serveRunDetail({
      versions: [v1, v2],
      documents: [
        {
          document_id: "doc-1",
          media_type: "application/pdf",
          size_bytes: 217_088,
          document_date: null,
          retain_until: "2031-11-04",
          purged: false,
          attached_by: "u1",
          attached_at: "2026-11-04T18:11:00Z",
        },
      ],
    });
    const { container } = renderPayrollPage(<RunPage id={v2.id} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Folha de 10/2026" })).toBeInTheDocument();
    expect(screen.getByText("Mensal")).toBeInTheDocument();
    expect(screen.getByText("Importada")).toBeInTheDocument();
    expect(screen.getByText("Versão 2 · Atual")).toBeInTheDocument();
    expect(await screen.findByText(/por Ana Clara/)).toBeInTheDocument();
    expect(screen.getByText("Motivo: Contador corrigiu o IRRF")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Corrigir (nova versão)" })).toHaveAttribute("href", `/folha/nova?corrigir=${v2.id}`);
    expect(screen.getByRole("button", { name: "Baixar PDF" })).toBeInTheDocument();

    const totals = screen.getByRole("table", { name: "Totais calculados e do contador" });
    const net = within(totals).getByRole("row", { name: /Líquido/ });
    expect(within(net).getByText("Não confere")).toBeInTheDocument();
    expect(net).toHaveTextContent("R$ 12,00");
    expect(screen.getByText(/líquido, diferença de R\$\s12,00/)).toBeInTheDocument();

    const employees = screen.getByRole("table", { name: "Funcionários da folha de 10/2026" });
    const rows = within(employees).getAllByRole("row");
    expect(within(rows[1]).getByRole("button", { name: "Abrir as rubricas de Ana Souza" })).toBeInTheDocument();
    expect(within(rows[2]).getByText("Funcionário removido")).toBeInTheDocument();
    expect(within(rows[2]).getByText("Cargo não disponível")).toBeInTheDocument();
    expect(within(employees).getByRole("rowheader", { name: "Total (2)" })).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("opens the employee sheet with the lines named from the catalog, and the removed employee's notice", async () => {
    serveRubrics(RUBRICS);
    serveRunDetail({ versions: [v2] });
    renderPayrollPage(<RunPage id={v2.id} />);

    await userEvent.click((await screen.findAllByRole("button", { name: "Abrir as rubricas de Ana Souza" }))[0]);
    const sheet = await screen.findByRole("dialog", { name: "Ana Souza" });
    const lines = within(sheet).getByRole("table", { name: "Rubricas de Ana Souza" });
    expect(within(lines).getAllByRole("row").map((row) => within(row).queryAllByRole("cell")[1]?.textContent)).toEqual([
      undefined,
      "Dias normais",
      "Horas extras 50%",
      "INSS",
    ]);
    expect(within(lines).getByText("12,5")).toBeInTheDocument();
    await userEvent.click(within(sheet).getByRole("button", { name: "Fechar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    await userEvent.click(screen.getAllByRole("button", { name: "Abrir as rubricas de Funcionário removido" })[0]);
    const other = await screen.findByRole("dialog", { name: "Funcionário removido" });
    expect(
      within(other).getByText(
        "Este funcionário foi removido do cadastro. O nome e o cargo não estão mais disponíveis; os valores continuam na folha.",
      ),
    ).toBeInTheDocument();
  });

  it("sums by rubric and lists the versions, opens an older one and compares it with the current", async () => {
    serveRubrics(RUBRICS);
    const served = serveRunDetail({
      versions: [v1, v2],
      diff: {
        number: 2,
        against: 1,
        data: [
          {
            employee_id: "e-removed",
            partner_id: "p-removed",
            employee_name: null,
            employee_purged: true,
            change: "added",
            fields: [],
            before: null,
            after: { earnings: 100_000, deductions: 0, net: 100_000 },
          },
        ],
      },
    });
    renderPayrollPage(<RunPage id={v2.id} />);

    await userEvent.click(await screen.findByRole("tab", { name: "Rubricas" }));
    const rubrics = screen.getByRole("table", { name: "Rubricas da folha" });
    expect(within(rubrics).getByRole("row", { name: /8781 Dias normais 2/ })).toHaveTextContent("4.100,00");
    expect(within(rubrics).getByText("Subtotal de descontos")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("tab", { name: "Versões" }));
    const versions = screen.getByRole("table", { name: "Versões da folha" });
    const v2Row = within(versions).getAllByRole("row")[1];
    expect(within(v2Row).getByText("Importada")).toBeInTheDocument();
    expect(within(v2Row).getByText("Motivo: Contador corrigiu o IRRF")).toBeInTheDocument();
    expect(within(v2Row).getByText("Ana Clara")).toBeInTheDocument();
    expect(v2Row).toHaveTextContent("Líquido R$ 3.916,75");
    expect(screen.getByText("Para ver os totais calculados de uma versão, abra a versão.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Comparar a versão 1 com a atual" }));
    const dialog = await screen.findByRole("dialog", { name: "Mudanças da versão 1 para a 2" });
    expect(await within(dialog).findByText("1 entrou")).toBeInTheDocument();
    expect(within(dialog).getByText("Entrou na folha")).toBeInTheDocument();
    expect(within(dialog).getByText("Para conferir as rubricas, abra o funcionário em cada versão.")).toBeInTheDocument();
    expect(served.diffs).toEqual([{ number: 2, against: "1" }]);
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByRole("button", { name: "Ver a versão 1" }));
    expect(
      await screen.findByText("Você está vendo a versão 1, que foi substituída pela versão 2. Os relatórios usam a versão 2."),
    ).toBeInTheDocument();
    expect(served.reads[served.reads.length - 1].get("version")).toBe("1");
    expect(screen.getByText("Versão 1 · Substituída")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Corrigir (nova versão)" })).not.toBeInTheDocument();
  });

  it("reverses the run from the menu and shows the reversed notice", async () => {
    const success = vi.spyOn(notify, "success");
    serveRubrics(RUBRICS);
    const served = serveRunDetail({ versions: [v1] });
    renderPayrollPage(<RunPage id={v1.id} />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da folha de 10/2026" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Estornar folha" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar a folha de 10/2026?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Lançada em duplicidade");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    await waitFor(() => expect(served.reversed).toEqual([{ base_number: 1, reason: "Lançada em duplicidade" }]));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Folha de 10/2026 estornada."));
    expect(
      await screen.findByText("Esta folha foi estornada em 14/11/2026. Ela não entra mais nos relatórios; o registro continua aqui."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Corrigir (nova versão)" })).not.toBeInTheDocument();
  });

  it("is read-only without payroll:create, forbidden without payroll:read, and handles not found and errors", async () => {
    serveRubrics(RUBRICS);
    serveRunDetail({ versions: [v1] });
    const first = renderPayrollPage(<RunPage id={v1.id} />, { membership: restrictedTo("payroll:read") });
    expect(await screen.findByRole("heading", { level: 1, name: "Folha de 10/2026" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Corrigir (nova versão)" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ações da folha de 10/2026" }));
    expect(within(await screen.findByRole("menu")).queryByRole("menuitem", { name: "Estornar folha" })).not.toBeInTheDocument();
    first.unmount();

    const second = renderPayrollPage(<RunPage id={v1.id} />, { membership: restrictedTo("payroll_summary:read") });
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
    second.unmount();

    const third = renderPayrollPage(<RunPage id="other-company-run" />);
    expect(await screen.findByRole("link", { name: /Voltar para folhas/ })).toBeInTheDocument();
    third.unmount();

    serveRunDetail({ versions: [v1], failure: { status: 500, body: anError("internal", "Erro interno.") } });
    renderPayrollPage(<RunPage id={v1.id} />);
    expect(await screen.findByText("Não foi possível carregar a folha.")).toBeInTheDocument();
  });

  it("lists the employees as blocks at 360 px", async () => {
    setViewportWidth(360);
    serveRubrics(RUBRICS);
    serveRunDetail({ versions: [v2] });
    const { container } = renderPayrollPage(<RunPage id={v2.id} />);
    const list = await screen.findByRole("list", { name: "Funcionários da folha de 10/2026" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(2);
    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});
