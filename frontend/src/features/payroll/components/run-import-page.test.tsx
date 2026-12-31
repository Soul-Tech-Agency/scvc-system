import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { router } from "@/test/navigation";
import { aRunSummary } from "@/test/payroll/factories";
import { aValidatedImport, anError, serveImport } from "@/test/payroll/handlers";
import { renderPayrollPage } from "@/test/payroll/render";
import { restrictedTo } from "@/test/render";

import { RunImportPage } from "./run-import-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });

const CSV = [
  "Mês;Tipo;CPF do funcionário;cargo;salario_base;horas_mes;codigo_rubrica;referencia;valor;base_inss;base_fgts;valor_fgts;base_irrf",
  "10/2026;mensal;123.456.789-09;Tratorista;3.100,00;220,00;8781;30;3.100,00;3.268,75;3.268,75;261,50;2.928,75",
].join("\n");

function csvFile(text = CSV, name = "folha-outubro.csv") {
  return new File([text], name, { type: "text/csv" });
}

async function chooseFile(file: File) {
  await userEvent.upload(screen.getByLabelText(/Arquivo \(CSV ou Excel\)/), file);
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
}

function spyDownloads() {
  const blobs: Blob[] = [];
  const names: string[] = [];
  vi.spyOn(URL, "createObjectURL").mockImplementation((blob) => {
    blobs.push(blob as Blob);
    return "blob:download";
  });
  vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => undefined);
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
    names.push(this.download);
  });
  return { blobs, names };
}

beforeEach(() => {
  vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-11-14T13:00:00Z") });
});

afterEach(() => {
  vi.restoreAllMocks();
  vi.useRealTimers();
  vi.unstubAllGlobals();
  router.push.mockReset();
});

describe("RunImportPage", () => {
  it("maps the columns, validates, takes the accountant's totals and imports", async () => {
    const success = vi.spyOn(notify, "success");
    const served = serveImport(aValidatedImport());
    const { container } = renderPayrollPage(<RunImportPage />);

    expect(await screen.findByText("Etapa 1 de 3")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Competência" })).toHaveValue("10/2026");
    await chooseFile(csvFile());

    expect(await screen.findByText("Etapa 2 de 3")).toBeInTheDocument();
    const mapping = screen.getByRole("table", { name: "Colunas do arquivo" });
    expect(within(mapping).getByRole("combobox", { name: "Coluna do arquivo para Cargo" })).toHaveTextContent("cargo");
    expect(within(mapping).getByRole("combobox", { name: "Coluna do arquivo para CPF" })).toHaveTextContent("Escolha a coluna");
    expect(within(mapping).getByRole("combobox", { name: "Coluna do arquivo para Nome" })).toHaveTextContent("Não usar");
    expect(await seriousAxeViolations(container)).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await within(mapping).findAllByText("Escolha a coluna.")).toHaveLength(3);
    expect(served.validations).toEqual([]);

    for (const [field, column] of [
      ["Competência", "Mês"],
      ["Tipo da folha", "Tipo"],
      ["CPF", "CPF do funcionário"],
    ] as const) {
      await userEvent.click(within(mapping).getByRole("combobox", { name: `Coluna do arquivo para ${field}` }));
      await userEvent.click(await screen.findByRole("option", { name: column }));
    }
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

    expect(await screen.findByText("Etapa 3 de 3")).toBeInTheDocument();
    expect(served.validations).toHaveLength(1);
    const sent = served.validations[0];
    expect(sent.fileName).toBe("folha-outubro.csv");
    expect(sent.fields.competence).toBe("2026-10-01");
    expect(sent.fields.run_type).toBe("monthly");
    expect(JSON.parse(sent.fields.columns)).toMatchObject({
      competencia: "Mês",
      tipo_folha: "Tipo",
      cpf: "CPF do funcionário",
      cargo: "cargo",
    });
    expect(screen.getByText("O arquivo tem 5 funcionários.")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Importar folha" }));
    expect(await screen.findAllByText("Informe os três totais do contador.")).toHaveLength(1);
    expect(screen.getByRole("textbox", { name: "Proventos" })).toHaveFocus();
    expect(served.commits).toEqual([]);

    await userEvent.type(screen.getByRole("textbox", { name: "Proventos" }), "1514970");
    await userEvent.click(screen.getByRole("button", { name: "Importar folha" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Descontos" })).toHaveFocus());
    expect(screen.getAllByText("Informe os três totais do contador.")).toHaveLength(1);
    expect(screen.getByRole("textbox", { name: "Proventos" })).not.toHaveAttribute("aria-invalid");
    expect(served.commits).toEqual([]);

    await userEvent.type(screen.getByRole("textbox", { name: "Descontos" }), "195249");
    await userEvent.type(screen.getByRole("textbox", { name: "Líquido" }), "1319721");
    expect(await screen.findByText("Confere")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Importar folha" }));

    await waitFor(() => expect(served.commits).toHaveLength(1));
    expect(served.commits[0].body).toEqual({ reported: { earnings: 1_514_970, deductions: 195_249, net: 1_319_721 } });
    await waitFor(() => expect(success).toHaveBeenCalledWith("Folha de 10/2026 importada."));
    expect(router.push).toHaveBeenCalledWith("/folha/run-imported");
  });

  it("lists the problems by line, blocks the import and downloads them with formulas neutralized", async () => {
    const downloads = spyDownloads();
    serveImport(
      aValidatedImport({}, [
        { row: 14, column: "codigo_rubrica", code: "rubric_not_found", severity: "error", message: "Rubrica 9999 não cadastrada." },
        { row: 22, column: "cpf", code: "employee_not_found", severity: "error", message: "=CPF 987.***.***-00 sem funcionário." },
        { row: 3, column: "nome", code: "name_mismatch", severity: "warning", message: "O nome não confere com o cadastro." },
      ]),
    );
    renderPayrollPage(<RunImportPage />);

    await chooseFile(csvFile(CSV.replace("Mês;Tipo;CPF do funcionário", "competencia;tipo_folha;cpf")));
    await screen.findByText("Etapa 2 de 3");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

    expect(
      await screen.findByText("2 problemas no arquivo. Nada foi importado. Corrija o arquivo e escolha-o de novo."),
    ).toBeInTheDocument();
    const table = screen.getByRole("table", { name: "Problemas do arquivo" });
    const rows = within(table).getAllByRole("row");
    expect(rows).toHaveLength(3);
    expect(within(rows[1]).getAllByRole("cell").map((cell) => cell.textContent)).toEqual([
      "14",
      "codigo_rubrica",
      "Rubrica 9999 não cadastrada.",
    ]);
    expect(screen.getByText("Linha 3: O nome não confere com o cadastro.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Importar folha" })).toBeDisabled();
    expect(screen.getByText("Corrija os 2 problemas do arquivo para importar.")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Proventos" })).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Baixar lista de problemas (CSV)" }));
    await waitFor(() => expect(downloads.names).toEqual(["problemas-da-importacao.csv"]));
    const text = await downloads.blobs[0].text();
    expect(text).toContain('"\'=CPF 987.***.***-00 sem funcionário."');
    expect(text).toContain('"14";"codigo_rubrica";"Erro";"Rubrica 9999 não cadastrada."');

    await userEvent.click(screen.getByRole("button", { name: "Trocar o arquivo" }));
    expect(await screen.findByText("Etapa 1 de 3")).toBeInTheDocument();
  });

  it.each([
    [51, "Mais 1 problema. Baixe a lista para ver todos."],
    [52, "Mais 2 problemas. Baixe a lista para ver todos."],
  ])("shows 50 of %i problems and says how many are left", async (count, text) => {
    serveImport(
      aValidatedImport(
        {},
        Array.from({ length: count }, (_, index) => ({
          row: index + 2,
          column: "codigo_rubrica",
          code: "rubric_not_found",
          severity: "error" as const,
          message: "Rubrica 9999 não cadastrada.",
        })),
      ),
    );
    renderPayrollPage(<RunImportPage />);

    await chooseFile(csvFile(CSV.replace("Mês;Tipo;CPF do funcionário", "competencia;tipo_folha;cpf")));
    await screen.findByText("Etapa 2 de 3");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(within(screen.getByRole("table", { name: "Problemas do arquivo" })).getAllByRole("row")).toHaveLength(51);
  });

  it("shows the problems found again at commit", async () => {
    serveImport(aValidatedImport(), {
      commitFailure: {
        status: 422,
        body: {
          error: { code: "import_problems", message: "O arquivo tem problemas.", field: null },
          problems: [{ row: 5, column: "codigo_rubrica", code: "rubric_inactive", severity: "error", message: "Rubrica 937 inativa." }],
        },
      },
    });
    renderPayrollPage(<RunImportPage />);

    await chooseFile(csvFile(CSV.replace("Mês;Tipo;CPF do funcionário", "competencia;tipo_folha;cpf")));
    await screen.findByText("Etapa 2 de 3");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await userEvent.type(await screen.findByRole("textbox", { name: "Proventos" }), "1514970");
    await userEvent.type(screen.getByRole("textbox", { name: "Descontos" }), "195249");
    await userEvent.type(screen.getByRole("textbox", { name: "Líquido" }), "1319720");
    expect(
      await screen.findByText(
        "Os totais que você digitou não batem com os do arquivo. Você pode importar assim; a diferença fica marcada na folha.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Importar folha" }));

    expect(await screen.findByText("Rubrica 937 inativa.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Importar folha" })).toBeDisabled();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows an expired import with 'Validar o arquivo de novo', back to step 1", async () => {
    serveImport(aValidatedImport(), {
      commitFailure: { status: 410, body: anError("import_expired", "A importação expirou. Envie o arquivo de novo.") },
    });
    renderPayrollPage(<RunImportPage />);

    await chooseFile(csvFile(CSV.replace("Mês;Tipo;CPF do funcionário", "competencia;tipo_folha;cpf")));
    await screen.findByText("Etapa 2 de 3");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await userEvent.type(await screen.findByRole("textbox", { name: "Proventos" }), "1");
    await userEvent.type(screen.getByRole("textbox", { name: "Descontos" }), "0");
    await userEvent.type(screen.getByRole("textbox", { name: "Líquido" }), "1");
    await userEvent.click(screen.getByRole("button", { name: "Importar folha" }));
    expect(await screen.findByText("A importação expirou. Envie o arquivo de novo.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Validar o arquivo de novo" }));
    expect(await screen.findByText("Etapa 1 de 3")).toBeInTheDocument();
  });

  it("validates an Excel file with the template's names, without the columns step", async () => {
    const served = serveImport(aValidatedImport());
    renderPayrollPage(<RunImportPage />);
    expect(await screen.findByText("No Excel, só a primeira aba visível é lida, com as linhas escondidas. As colunas precisam ter os nomes do modelo, e as horas vão como número (220,00), não como hora (220:00).")).toBeInTheDocument();
    await chooseFile(new File(["x"], "folha.xlsx", { type: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" }));
    expect(await screen.findByText("Etapa 3 de 3")).toBeInTheDocument();
    expect(served.validations).toHaveLength(1);
    expect(served.validations[0].fileName).toBe("folha.xlsx");
    expect(served.validations[0].fields.columns).toBeUndefined();
    expect(served.commits).toEqual([]);
  });

  it("shows the API's message under the file when the server refuses it", async () => {
    serveImport(aValidatedImport(), {
      validateFailure: { status: 422, body: anError("invalid", "Arquivos .xls ou com senha não são aceitos.", "file") },
    });
    renderPayrollPage(<RunImportPage />);
    await chooseFile(new File(["x"], "folha.xlsx", { type: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" }));
    expect(await screen.findByText("Arquivos .xls ou com senha não são aceitos.")).toBeInTheDocument();
    expect(screen.getByText("Etapa 1 de 3")).toBeInTheDocument();
  });

  it("asks for the label of a vacation run and sends it at commit", async () => {
    const served = serveImport(aValidatedImport());
    renderPayrollPage(<RunImportPage />);

    await userEvent.click(await screen.findByRole("combobox", { name: "Tipo da folha" }));
    await userEvent.click(await screen.findByRole("option", { name: "Férias" }));
    await chooseFile(csvFile(CSV.replace("Mês;Tipo;CPF do funcionário", "competencia;tipo_folha;cpf")));
    expect(await screen.findByText("Informe a identificação da folha.")).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Identificação da folha" }), "Ana Souza");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await screen.findByText("Etapa 2 de 3");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await userEvent.type(await screen.findByRole("textbox", { name: "Proventos" }), "1");
    await userEvent.type(screen.getByRole("textbox", { name: "Descontos" }), "0");
    await userEvent.type(screen.getByRole("textbox", { name: "Líquido" }), "1");
    await userEvent.click(screen.getByRole("button", { name: "Importar folha" }));

    await waitFor(() => expect(served.commits).toHaveLength(1));
    expect(served.validations[0].fields.run_type).toBe("vacation");
    expect(served.commits[0].body.label).toBe("Ana Souza");
  });

  it("imports over an existing run as a new version with the reason", async () => {
    const served = serveImport(aValidatedImport(), {
      existingRuns: [aRunSummary({ id: "run-oct", competence: "2026-10-01", current_number: 2 })],
    });
    renderPayrollPage(<RunImportPage />);

    await chooseFile(csvFile(CSV.replace("Mês;Tipo;CPF do funcionário", "competencia;tipo_folha;cpf")));
    await screen.findByText("Etapa 2 de 3");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(
      await screen.findByText(
        "Já existe uma folha Mensal de 10/2026. Esta importação será a versão 3; a versão 2 continua no histórico.",
      ),
    ).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Proventos" }), "1");
    await userEvent.type(screen.getByRole("textbox", { name: "Descontos" }), "0");
    await userEvent.type(screen.getByRole("textbox", { name: "Líquido" }), "1");
    await userEvent.click(screen.getByRole("button", { name: "Importar folha" }));
    expect(await screen.findByText("Informe o motivo da correção.")).toBeInTheDocument();
    expect(served.commits).toEqual([]);

    await userEvent.type(screen.getByRole("textbox", { name: "Motivo da correção" }), "Contador mandou a planilha corrigida");
    await userEvent.click(screen.getByRole("button", { name: "Importar folha" }));
    await waitFor(() => expect(served.commits).toHaveLength(1));
    expect(served.commits[0].body).toEqual({
      reported: { earnings: 1, deductions: 0, net: 1 },
      base_number: 2,
      reason: "Contador mandou a planilha corrigida",
    });
  });

  it.each([
    ["UTF-8 with BOM", (text: string) => new Uint8Array([0xef, 0xbb, 0xbf, ...new TextEncoder().encode(text)])],
    [
      "Windows-1252",
      (text: string) => Uint8Array.from([...text].map((character) => character.charCodeAt(0))),
    ],
  ])("reads accented headers of a %s file the way the server does", async (_encoding, encode) => {
    const served = serveImport(aValidatedImport());
    const header =
      "Competência;Tipo da folha;CPF;Cargo;Salário base;Horas mês;Código rubrica;Referência;Valor;Base INSS;Base FGTS;Valor FGTS;Base IRRF";
    const row = "10/2026;mensal;12345678909;Tratorista;3.100,00;220;8781;30;3.100,00;0;0;0;0";
    renderPayrollPage(<RunImportPage />);

    await chooseFile(new File([encode(`${header}\r\n${row}\r\n`)], "folha.csv", { type: "text/csv" }));
    const mapping = await screen.findByRole("table", { name: "Colunas do arquivo" });
    expect(within(mapping).getByRole("combobox", { name: "Coluna do arquivo para Salário base" })).toHaveTextContent("Salário base");
    expect(within(mapping).getByRole("combobox", { name: "Coluna do arquivo para Competência" })).toHaveTextContent("Competência");
    expect(within(mapping).getByRole("combobox", { name: "Coluna do arquivo para Referência" })).toHaveTextContent("Referência");
    for (const [field, column] of [
      ["Tipo da folha", "Tipo da folha"],
      ["Horas/mês", "Horas mês"],
      ["Código da rubrica", "Código rubrica"],
    ] as const) {
      await userEvent.click(within(mapping).getByRole("combobox", { name: `Coluna do arquivo para ${field}` }));
      await userEvent.click(await screen.findByRole("option", { name: column }));
    }
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

    await waitFor(() => expect(served.validations).toHaveLength(1));
    expect(JSON.parse(served.validations[0].fields.columns)).toMatchObject({
      competencia: "Competência",
      salario_base: "Salário base",
      horas_mes: "Horas mês",
      codigo_rubrica: "Código rubrica",
      referencia: "Referência",
    });
  });

  it("refuses a file with only the header row", async () => {
    const served = serveImport(aValidatedImport());
    renderPayrollPage(<RunImportPage />);
    await chooseFile(csvFile("cpf;cargo\n"));
    expect(await screen.findByText("O arquivo não tem linhas de dados.")).toBeInTheDocument();
    expect(served.validations).toEqual([]);
  });

  it("downloads the template", async () => {
    const downloads = spyDownloads();
    const served = serveImport(aValidatedImport());
    renderPayrollPage(<RunImportPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Baixar modelo (CSV)" }));
    await waitFor(() => expect(downloads.names).toEqual(["modelo-folha.csv"]));
    expect(served.templates).toBe(1);
  });

  it("is forbidden without payroll:create", async () => {
    renderPayrollPage(<RunImportPage />, { membership: restrictedTo("payroll:read") });
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });
});
