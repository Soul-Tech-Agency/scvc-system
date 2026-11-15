import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { setViewportWidth } from "@/test/match-media";
import { aRubric, aRunData, aRunEmployee } from "@/test/payroll/factories";
import { anError, serveMemberNames, serveRubrics, serveRunDetail } from "@/test/payroll/handlers";
import { renderPayrollPage } from "@/test/payroll/render";
import { restrictedTo } from "@/test/render";

import { RunPage } from "./run-page";

afterEach(() => {
  vi.unstubAllGlobals();
});

beforeEach(() => {
  vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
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
    const { container } = renderPayrollPage(<RunPage id={v2.id} />);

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
    expect(lines.parentElement).toBe(within(sheet).getByRole("region", { name: "Rubricas de Ana Souza" }));
    await userEvent.click(within(sheet).getByRole("button", { name: "Fechar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    await userEvent.click(screen.getAllByRole("button", { name: "Abrir as rubricas de Funcionário removido" })[0]);
    const other = await screen.findByRole("dialog", { name: "Funcionário removido" });
    expect(
      within(other).getByText(
        "Este funcionário foi removido do cadastro. O nome e o cargo não estão mais disponíveis; os valores continuam na folha.",
      ),
    ).toBeInTheDocument();
    // D2b (axe scrollable-region-focusable at 360 px): the lines scroll in their own named, focusable region.
    const removedLines = within(other).getByRole("table", { name: "Rubricas de Funcionário removido" });
    const scroller = within(other).getByRole("region", { name: "Rubricas de Funcionário removido" });
    expect(scroller).toHaveAttribute("tabindex", "0");
    expect(removedLines.parentElement).toBe(scroller);
    expect(await seriousAxeViolations(container, { modalOpen: true })).toEqual([]);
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
            employee_id: "e-ana",
            partner_id: "p-ana",
            employee_name: "Ana Souza",
            employee_purged: false,
            change: "changed",
            fields: ["lines", "bases"],
            before: { earnings: 325_000, deductions: 34_000, net: 291_000 },
            after: { earnings: 326_875, deductions: 34_000, net: 292_875 },
          },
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
    expect(await within(dialog).findByText("1 alterado · 1 entrou")).toBeInTheDocument();
    const ana = within(dialog).getByRole("heading", { name: /Ana Souza/ }).closest("li") as HTMLElement;
    expect(within(ana).getByText("Alterado")).toBeInTheDocument();
    expect(within(ana).getByText("Mudou: Rubricas, Bases")).toBeInTheDocument();
    expect(within(ana).getByText(/^Proventos/)).toHaveTextContent("Proventos R$ 3.250,00 → passou para R$ 3.268,75");
    expect(within(ana).getByText(/^Descontos/)).toHaveTextContent(/^Descontos R\$\s340,00$/);
    const added = within(dialog).getByRole("heading", { name: /Funcionário removido/ }).closest("li") as HTMLElement;
    expect(within(added).getByText("Entrou na folha")).toBeInTheDocument();
    expect(within(added).getByText(/^Proventos/)).toHaveTextContent("Proventos R$ 1.000,00 · Descontos R$ 0,00 · Líquido R$ 1.000,00");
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

  it("offers 'Tentar de novo' when the comparison fails", async () => {
    serveRubrics(RUBRICS);
    const served = serveRunDetail({ versions: [v1, v2], diffFailsOnce: true });
    renderPayrollPage(<RunPage id={v2.id} />);

    await userEvent.click(await screen.findByRole("tab", { name: "Versões" }));
    await userEvent.click(screen.getByRole("button", { name: "Comparar a versão 1 com a atual" }));
    const dialog = await screen.findByRole("dialog", { name: "Mudanças da versão 1 para a 2" });
    expect(await within(dialog).findByText("Não foi possível comparar as versões.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Tentar de novo" }));
    expect(
      await within(dialog).findByText(
        "Nenhuma mudança nos funcionários entre a versão 1 e a 2. Os totais do contador de cada versão estão na lista de versões.",
      ),
    ).toBeInTheDocument();
    expect(served.diffs).toHaveLength(2);
  });

  it("attaches the accountant's PDF, retrying after a busy server", async () => {
    const success = vi.spyOn(notify, "success");
    serveRubrics(RUBRICS);
    const served = serveRunDetail({
      versions: [v1],
      uploadFailures: [{ status: 503, body: anError("busy", "O servidor está ocupado. Tente de novo em instantes.") }],
    });
    renderPayrollPage(<RunPage id={v1.id} />);

    expect(await screen.findByText("Nenhum PDF do contador anexado.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Anexar PDF" }));
    expect(await screen.findByText("Escolha o arquivo PDF.")).toBeInTheDocument();
    expect(served.uploads).toEqual([]);

    await userEvent.upload(screen.getByLabelText("PDF do contador", { selector: "input" }), new File(["%PDF-1.7"], "folha-outubro.pdf", { type: "application/pdf" }));
    await userEvent.click(screen.getByRole("button", { name: "Anexar PDF" }));
    expect(
      await screen.findByText("O servidor está ocupado. Tente de novo em instantes. Nada foi guardado deste arquivo."),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    await waitFor(() => expect(served.uploads).toEqual([{ fileName: "folha-outubro.pdf" }, { fileName: "folha-outubro.pdf" }]));
    await waitFor(() => expect(success).toHaveBeenCalledWith("PDF do contador anexado."));
    expect(await screen.findByRole("button", { name: "Baixar PDF" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Anexar PDF" })).not.toBeInTheDocument();
  });

  it("puts the API's file refusal under the field, and hides the upload without payroll:create", async () => {
    serveRubrics(RUBRICS);
    serveRunDetail({
      versions: [v1],
      uploadFailures: [{ status: 422, body: anError("invalid", "O arquivo não é um PDF válido.", "file") }],
    });
    const { unmount } = renderPayrollPage(<RunPage id={v1.id} />);
    await userEvent.upload(await screen.findByLabelText("PDF do contador", { selector: "input" }), new File(["x"], "folha.pdf", { type: "application/pdf" }));
    await userEvent.click(screen.getByRole("button", { name: "Anexar PDF" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("O arquivo não é um PDF válido.");
    unmount();

    renderPayrollPage(<RunPage id={v1.id} />, { membership: restrictedTo("payroll:read") });
    expect(await screen.findByText("Nenhum PDF do contador anexado.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Anexar PDF" })).not.toBeInTheDocument();
  });

  it("puts a 422 on another field under the PDF field, not in the retry alert", async () => {
    serveRubrics(RUBRICS);
    serveRunDetail({
      versions: [v1],
      uploadFailures: [{ status: 422, body: anError("invalid", "Informe uma data válida.", "document_date") }],
    });
    renderPayrollPage(<RunPage id={v1.id} />);
    await userEvent.upload(
      await screen.findByLabelText("PDF do contador", { selector: "input" }),
      new File(["%PDF"], "folha.pdf", { type: "application/pdf" }),
    );
    await userEvent.click(screen.getByRole("button", { name: "Anexar PDF" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("Informe uma data válida.");
    expect(screen.queryByRole("button", { name: "Tentar de novo" })).not.toBeInTheDocument();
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
    const totals = screen.getByRole("table", { name: "Totais calculados e do contador" });
    const scroller = screen.getByRole("region", { name: "Totais calculados e do contador" });
    expect(scroller).toHaveAttribute("tabindex", "0");
    expect(scroller).toContainElement(totals);
    expect(totals.parentElement).toBe(scroller);
    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});
