import { act, configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { aUser, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { anExpenseReport, serveExpenseReport } from "../test/expense-report";
import { lastQuery, renderPage } from "../test/helpers";
import { ExpenseReportPage } from "./expense-report-page";
import { ExpenseReportPrintPage } from "./expense-report-print-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-11-07T15:42:00Z") });
  server.use(http.get("/me", ({ response }) => response(200).json({ data: aUser({ name: "Ana Souza" }) })));
});
afterEach(() => {
  vi.useRealTimers();
});

function plain(text: string | null): string {
  return (text ?? "").replace(/ /g, " ");
}

describe("ExpenseReportPrintPage", () => {
  it("prints the chosen period with the running header and footer, summary first", async () => {
    const served = serveExpenseReport();
    renderPage(<ExpenseReportPrintPage />, { searchParams: "?periodo=mes&mes=2026-10" });

    const paper = await screen.findByRole("article", { name: "Relatório de gastos de outubro de 2026" });
    expect(lastQuery(served).get("from")).toBe("2026-10-01");
    expect(within(paper).getByText("Relatório de gastos · outubro de 2026 · Valores pagos")).toBeInTheDocument();
    expect(within(paper).getByText(/CNPJ/)).toBeInTheDocument();
    expect(await within(paper).findByText("Gerado em 07/11/2026 às 12:42 por Ana Souza")).toBeInTheDocument();
    expect(within(paper).getByRole("region", { name: "Gastos pagos em outubro de 2026" })).toHaveTextContent(
      "R$ 132.580,00",
    );
    expect(
      within(paper).getByText("Pago: o que saiu no período, com juros, multa e desconto, mais os lançamentos manuais."),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Imprimir" })).toBeEnabled();
    expect(screen.getByRole("link", { name: "Voltar ao relatório" })).toHaveAttribute(
      "href",
      "/financeiro/relatorio-de-gastos?periodo=mes&mes=2026-10",
    );
  });

  it("prints the tables without R$ in each cell, one comparison per line, and no menus", async () => {
    serveExpenseReport();
    renderPage(<ExpenseReportPrintPage />, {
      searchParams: "?periodo=mes&mes=2026-10",
      membership: restrictedTo("finance_report:read", "transaction:read", "title:read"),
    });

    const table = await screen.findByRole("table", { name: "Gastos por categoria em outubro de 2026" });
    expect(within(table).getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual([
      "Categoria",
      "Pago (R$)",
      "%",
      "Comparado com setembro de 2026",
      "Comparado com outubro de 2025",
      "Venceu (R$)",
    ]);
    const energy = within(table).getByRole("rowheader", { name: "Energia" }).closest("tr");
    expect(plain(energy?.textContent ?? null)).toBe("Energia41.880,0031,6%+9.880,00 +30,9%−1.200,00 −2,8%44.000,00");
    expect(screen.queryByRole("button", { name: /Ver o que compõe/ })).not.toBeInTheDocument();

    const suppliers = screen.getByRole("table", { name: "Maiores fornecedores em outubro de 2026" });
    expect(within(suppliers).getAllByRole("rowheader").map((cell) => cell.textContent)).toEqual([
      "Copel",
      "Sem favorecido",
      "Outros (23 fornecedores)",
    ]);
  });

  it("keeps each table in its own keyboard-scrollable region on screen and lets it print whole", async () => {
    serveExpenseReport();
    renderPage(<ExpenseReportPrintPage />, { searchParams: "?periodo=mes&mes=2026-10" });

    const paper = await screen.findByRole("article", { name: "Relatório de gastos de outubro de 2026" });
    for (const name of ["Gastos por categoria", "Maiores fornecedores"]) {
      const region = within(paper).getByRole("region", { name });
      expect(region).toHaveAttribute("tabindex", "0");
      expect(within(region).getByRole("table")).toBeInTheDocument();
    }
    const css = document.querySelector("style")?.textContent ?? "";
    expect(css).toMatch(/@media print[^]*\.expense-report-frame \{ table-layout: auto; \}/);
    expect(css).toMatch(/@media print[^]*\.expense-report-scroll \{ overflow: visible; \}/);
  });

  it("prints only what the member sees, in words", async () => {
    serveExpenseReport(anExpenseReport({ personnel: null, suppliers: null }));
    renderPage(<ExpenseReportPrintPage />, {
      searchParams: "?periodo=mes&mes=2026-10",
      membership: restrictedTo("finance_report:read"),
    });

    const paper = await screen.findByRole("article");
    expect(within(paper).getByText("Pessoal: sem permissão para ver. O total não inclui o pessoal.")).toBeInTheDocument();
    expect(within(paper).getByRole("rowheader", { name: "Total sem pessoal" })).toBeInTheDocument();
    expect(within(paper).getByText("Fornecedores: sem permissão para ver as contas a pagar.")).toBeInTheDocument();
    expect(paper.querySelector("svg")).toBeNull();
  });

  it("marks a period in progress in the header and prints the cut", async () => {
    serveExpenseReport(
      anExpenseReport({
        period: { from: "2026-11-01", to: "2026-11-30" },
        previous: { from: "2026-10-01", to: "2026-10-07" },
        year_before: { from: "2025-11-01", to: "2025-11-07" },
        compared_until: "2026-11-07",
      }),
    );
    renderPage(<ExpenseReportPrintPage />, { searchParams: "?periodo=mes&mes=2026-11" });

    const paper = await screen.findByRole("article");
    expect(
      within(paper).getByText("Relatório de gastos · novembro de 2026 (em andamento) · Valores pagos"),
    ).toBeInTheDocument();
    expect(within(paper).getAllByText("Comparado até o mesmo dia: 07/11/2026.")).toHaveLength(2);
  });

  it("calls the browser print and keeps it disabled until the figures load", async () => {
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.get("/finance/reports/expenses", async ({ response }) => {
        await gate;
        return response(200).json({ data: anExpenseReport() });
      }),
    );
    const print = vi.spyOn(window, "print").mockImplementation(() => undefined);
    const user = userEvent.setup();
    renderPage(<ExpenseReportPrintPage />, { searchParams: "?periodo=mes&mes=2026-10" });

    expect(await screen.findByRole("button", { name: "Carregando…" })).toBeDisabled();
    release();
    await user.click(await screen.findByRole("button", { name: "Imprimir" }));
    expect(print).toHaveBeenCalledTimes(1);
  });

  it("waits for the member's name before allowing print", async () => {
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    serveExpenseReport();
    server.use(
      http.get("/me", async ({ response }) => {
        await gate;
        return response(200).json({ data: aUser({ name: "Ana Souza" }) });
      }),
    );
    renderPage(<ExpenseReportPrintPage />, { searchParams: "?periodo=mes&mes=2026-10" });

    await screen.findByRole("article");
    expect(screen.getByRole("button", { name: "Carregando…" })).toBeDisabled();
    release();
    expect(await screen.findByRole("button", { name: "Imprimir" })).toBeEnabled();
    expect(screen.getByText("Gerado em 07/11/2026 às 12:42 por Ana Souza")).toBeInTheDocument();
  });

  it("stamps the generation time when the browser prints", async () => {
    serveExpenseReport();
    renderPage(<ExpenseReportPrintPage />, { searchParams: "?periodo=mes&mes=2026-10" });
    expect(await screen.findByText("Gerado em 07/11/2026 às 12:42 por Ana Souza")).toBeInTheDocument();

    vi.setSystemTime(new Date("2026-11-07T17:05:00Z"));
    act(() => {
      window.dispatchEvent(new Event("beforeprint"));
    });
    expect(screen.getByText("Gerado em 07/11/2026 às 14:05 por Ana Souza")).toBeInTheDocument();
  });

  it("shows the API error and keeps Imprimir disabled", async () => {
    server.use(
      http.get("/finance/reports/expenses", ({ response }) =>
        response(500).json(errorBody("internal", "Algo deu errado. Tente de novo.")),
      ),
    );
    renderPage(<ExpenseReportPrintPage />, { searchParams: "?periodo=mes&mes=2026-10" });

    expect(await screen.findByText("Algo deu errado. Tente de novo.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Imprimir" })).toBeDisabled();
  });

  it("refuses a member without the report permission", () => {
    renderPage(<ExpenseReportPrintPage />, { membership: restrictedTo("title:read") });
    expect(screen.getByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });
});

describe("ExpenseReportPage print action", () => {
  it("links to the print page with the same period", async () => {
    serveExpenseReport();
    renderPage(<ExpenseReportPage />, { searchParams: "?periodo=trimestre&trimestre=2026-3" });

    expect(await screen.findByRole("link", { name: "Imprimir ou salvar PDF" })).toHaveAttribute(
      "href",
      "/financeiro/relatorio-de-gastos/imprimir?periodo=trimestre&trimestre=2026-3",
    );
  });
});
