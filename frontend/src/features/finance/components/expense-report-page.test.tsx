import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import {
  anExpenseCategory,
  anExpenseReport,
  COPEL_ID,
  ENERGY_ID,
  OLD_ID,
  serveExpenseReport,
} from "../test/expense-report";
import { lastQuery, renderPage } from "../test/helpers";
import { ExpenseReportPage } from "./expense-report-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-11-07T15:00:00Z") });
});
afterEach(() => {
  vi.useRealTimers();
});

const READER = ["finance_report:read"];

function plain(text: string | null): string {
  return (text ?? "").replace(/\u00a0/g, " ");
}

describe("ExpenseReportPage", () => {
  it("opens on the last closed month and writes it into the address", async () => {
    const served = serveExpenseReport();
    const onUrlUpdate = vi.fn();
    renderPage(<ExpenseReportPage />, { onUrlUpdate });

    expect(await screen.findByRole("region", { name: "Gastos pagos em outubro de 2026" })).toHaveTextContent(
      "R$ 132.580,00",
    );
    expect(lastQuery(served).get("from")).toBe("2026-10-01");
    expect(lastQuery(served).get("to")).toBe("2026-10-31");
    const written = onUrlUpdate.mock.calls.at(0)?.[0] as { searchParams: URLSearchParams } | undefined;
    expect(written?.searchParams.get("periodo")).toBe("mes");
    expect(written?.searchParams.get("mes")).toBe("2026-10");
    expect(screen.queryByText(/Este período ainda não terminou/)).not.toBeInTheDocument();
  });

  it("shows the summary: total, both comparisons, the barter note, top lines and no outside block", async () => {
    serveExpenseReport();
    renderPage(<ExpenseReportPage />);

    const summary = await screen.findByRole("region", { name: "Gastos pagos em outubro de 2026" });
    expect(within(summary).getByText("R$ 132.580,00")).toBeInTheDocument();
    expect(
      within(summary).getByText("↑ R$ 11.980,00 a mais que setembro de 2026 (+9,9%)"),
    ).toBeInTheDocument();
    expect(
      within(summary).getByText("↑ R$ 31.100,00 a mais que outubro de 2025 (+30,6%)"),
    ).toBeInTheDocument();
    expect(
      within(summary).getByText("Inclui R$ 1.200,00 pagos em grão ou insumo (permuta)."),
    ).toBeInTheDocument();

    const bars = within(summary).getByRole("list");
    expect(within(bars).getAllByRole("listitem").map((item) => plain(item.getAttribute("aria-label")))).toEqual([
      "Pessoal: R$ 62.400,00, 47,1% do total.",
      "Energia: R$ 41.880,00, 31,6% do total.",
      "Frete: R$ 28.300,00, 21,3% do total.",
    ]);
    expect(screen.queryByRole("heading", { name: "Fora dos gastos (não entram no total)" })).not.toBeInTheDocument();
  });

  it("lists every category with Pessoal and the total row, and the suppliers with their buckets", async () => {
    serveExpenseReport();
    renderPage(<ExpenseReportPage />);

    const table = await screen.findByRole("table", { name: "Gastos por categoria em outubro de 2026" });
    const headers = within(table).getAllByRole("columnheader").map((cell) => cell.textContent);
    expect(headers).toEqual([
      "Categoria",
      "Pago no período",
      "% do total",
      "Comparado com setembro de 2026Comparado com outubro de 2025",
      "Comparado com outubro de 2025",
      "Venceu no período",
    ]);
    const names = within(table)
      .getAllByRole("rowheader")
      .map((cell) => cell.textContent);
    expect(names).toEqual(["PessoalPagamentos a funcionários e folha, sem nomes.", "Energia", "Frete", "Total"]);
    const total = within(table).getByRole("rowheader", { name: "Total" }).closest("tr");
    expect(total).toHaveTextContent("R$ 132.580,00");
    expect(total).toHaveTextContent("100%");

    const suppliers = screen.getByRole("table", { name: "Maiores fornecedores em outubro de 2026" });
    const supplierNames = within(suppliers)
      .getAllByRole("rowheader")
      .map((cell) => cell.textContent);
    expect(supplierNames).toEqual(["Copel", "Sem favorecido", "Outros (23 fornecedores)"]);
  });

  it("links a category to its payments and its payables, by permission", async () => {
    serveExpenseReport();
    const user = userEvent.setup();
    renderPage(<ExpenseReportPage />, {
      membership: restrictedTo(...READER, "transaction:read", "title:read"),
    });

    await user.click(await screen.findByRole("button", { name: "Ver o que compõe Frete" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Ver pagamentos no período" })).toHaveAttribute(
      "href",
      expect.stringContaining("categoria=01960000-0000-7000-8000-0000000007a2&sentido=out&periodo=personalizado&de=2026-10-01&ate=2026-10-31"),
    );
    expect(within(menu).getByRole("menuitem", { name: "Ver contas com vencimento no período" })).toHaveAttribute(
      "href",
      expect.stringContaining("/financeiro/contas-a-pagar?categoria="),
    );
    expect(within(menu).getByText("Permutas não aparecem no extrato: R$ 1.200,00.")).toBeInTheDocument();
  });

  it("shows category names as plain text without the list permissions", async () => {
    serveExpenseReport();
    renderPage(<ExpenseReportPage />, { membership: restrictedTo(...READER) });

    await screen.findByRole("table", { name: "Gastos por categoria em outubro de 2026" });
    expect(screen.queryByRole("button", { name: /Ver o que compõe/ })).not.toBeInTheDocument();
  });

  it("says when personnel and suppliers are hidden, and labels the total without personnel", async () => {
    serveExpenseReport(anExpenseReport({ personnel: null, suppliers: null }));
    renderPage(<ExpenseReportPage />, { membership: restrictedTo(...READER) });

    expect(
      await screen.findByRole("region", { name: "Gastos pagos em outubro de 2026, sem pessoal" }),
    ).toBeInTheDocument();
    expect(screen.getAllByText("Pessoal: sem permissão para ver. O total não inclui o pessoal.").length).toBeGreaterThan(0);
    const table = screen.getByRole("table", { name: "Gastos por categoria em outubro de 2026" });
    expect(within(table).getByRole("rowheader", { name: "Total sem pessoal" })).toBeInTheDocument();
    expect(within(table).queryByText("Pessoal")).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Maiores fornecedores" })).toBeInTheDocument();
    expect(screen.getByText("Fornecedores: sem permissão para ver as contas a pagar.")).toBeInTheDocument();
  });

  it("marks a removed category and a purged payee", async () => {
    const categories = [anExpenseCategory({ category_id: OLD_ID, category_name: "Arrendamento", removed: true })];
    serveExpenseReport(
      anExpenseReport({
        categories,
        personnel: null,
        suppliers: {
          top: [{ payee_id: COPEL_ID, payee_name: null, paid: 4_188_000, previous_paid: 0 }],
          none: null,
          others: null,
        },
      }),
    );
    renderPage(<ExpenseReportPage />);

    const table = await screen.findByRole("table", { name: "Gastos por categoria em outubro de 2026" });
    expect(within(table).getByRole("rowheader", { name: /Arrendamento/ })).toHaveTextContent("(removida)");
    const suppliers = screen.getByRole("table", { name: "Maiores fornecedores em outubro de 2026" });
    expect(within(suppliers).getAllByRole("rowheader").map((cell) => cell.textContent)).toEqual([
      "Parceiro removido",
    ]);
  });

  it("shows grain purchases and withheld taxes outside the total", async () => {
    serveExpenseReport(
      anExpenseReport({
        outside: {
          grain_purchase: { paid: 241_030_000, due: 241_030_000, previous_paid: 204_262_712, year_before_paid: 0 },
          withheld_taxes: null,
        },
      }),
    );
    renderPage(<ExpenseReportPage />);

    const outside = await screen.findByRole("region", { name: "Fora dos gastos (não entram no total)" });
    expect(within(outside).getByText("Compras de grão")).toBeInTheDocument();
    expect(within(outside).getByText("R$ 2.410.300,00")).toBeInTheDocument();
    expect(within(outside).getByText("↑ 18,0% que setembro de 2026")).toBeInTheDocument();
    expect(within(outside).getByText("A compra de grão é a mercadoria que a empresa revende.")).toBeInTheDocument();
    expect(within(outside).queryByText("Impostos retidos repassados")).not.toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Gastos pagos em outubro de 2026" })).toHaveTextContent(
      "R$ 132.580,00",
    );
  });

  it("draws one comparison for a calendar year", async () => {
    const served = serveExpenseReport(
      anExpenseReport({
        period: { from: "2025-01-01", to: "2025-12-31" },
        previous: { from: "2024-01-01", to: "2024-12-31" },
        year_before: { from: "2024-01-01", to: "2024-12-31" },
      }),
    );
    renderPage(<ExpenseReportPage />, { searchParams: "?periodo=ano&ano=2025" });

    const table = await screen.findByRole("table", { name: "Gastos por categoria em 2025" });
    expect(lastQuery(served).get("from")).toBe("2025-01-01");
    expect(lastQuery(served).get("to")).toBe("2025-12-31");
    expect(within(table).getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual([
      "Categoria",
      "Pago no período",
      "% do total",
      "Comparado com 2024",
      "Venceu no período",
    ]);
  });

  it("warns about a period in progress and names the cut comparisons", async () => {
    const served = serveExpenseReport(
      anExpenseReport({
        period: { from: "2026-11-01", to: "2026-11-30" },
        previous: { from: "2026-10-01", to: "2026-10-07" },
        year_before: { from: "2025-11-01", to: "2025-11-07" },
        compared_until: "2026-11-07",
      }),
    );
    renderPage(<ExpenseReportPage />, { searchParams: "?periodo=mes&mes=2026-11" });

    expect(await screen.findAllByText("Comparado até o mesmo dia: 07/11/2026.")).toHaveLength(2);
    expect(
      screen.getByText("Este período ainda não terminou: os valores vão mudar até 30/11/2026."),
    ).toBeInTheDocument();
    expect(lastQuery(served).get("from")).toBe("2026-11-01");
    expect(screen.getByText(/a mais que 01\/10\/2026 a 07\/10\/2026/)).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Próximo período (indisponível: o período atual é o último)" }),
    ).toBeDisabled();
  });

  it("steps to the previous month", async () => {
    const served = serveExpenseReport();
    const user = userEvent.setup();
    renderPage(<ExpenseReportPage />);

    await user.click(await screen.findByRole("button", { name: "Período anterior: setembro de 2026" }));
    await vi.waitFor(() => expect(lastQuery(served).get("from")).toBe("2026-09-01"));
    expect(lastQuery(served).get("to")).toBe("2026-09-30");
    expect(await screen.findByText("Relatório atualizado para setembro de 2026.")).toBeInTheDocument();
  });

  it("shows the empty state when no period has any expense", async () => {
    const zero = { paid: 0, due: 0, previous_paid: 0, year_before_paid: 0, offset_paid: 0 };
    serveExpenseReport(
      anExpenseReport({
        categories: [],
        personnel: zero,
        total: zero,
        suppliers: { top: [], none: null, others: null },
      }),
    );
    renderPage(<ExpenseReportPage />);

    expect(await screen.findByRole("heading", { level: 2, name: "Nenhum gasto neste período." })).toBeInTheDocument();
    expect(screen.getByText("Nem nos períodos comparados. Escolha outro período.")).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });

  it("keeps the comparisons when only the period is empty", async () => {
    serveExpenseReport(
      anExpenseReport({
        categories: [anExpenseCategory({ category_id: ENERGY_ID, paid: 0, due: 0, offset_paid: 0 })],
        personnel: null,
        suppliers: null,
      }),
    );
    renderPage(<ExpenseReportPage />);

    const summary = await screen.findByRole("region", { name: "Gastos pagos em outubro de 2026, sem pessoal" });
    expect(within(summary).getByText("Nenhum gasto neste período.")).toBeInTheDocument();
    expect(within(summary).getByText("↓ R$ 32.000,00 a menos que setembro de 2026 (−100,0%)")).toBeInTheDocument();
  });

  it("shows the API error with a retry", async () => {
    server.use(
      http.get("/finance/reports/expenses", ({ response }) =>
        response(500).json(errorBody("internal", "Algo deu errado. Tente de novo.")),
      ),
    );
    renderPage(<ExpenseReportPage />);

    expect(await screen.findByText("Algo deu errado. Tente de novo.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("shows the forbidden state on a 403 and without the permission", async () => {
    server.use(
      http.get("/finance/reports/expenses", ({ response }) =>
        response(403).json(errorBody("forbidden", "Sem permissão.")),
      ),
    );
    const { unmount } = renderPage(<ExpenseReportPage />);
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
    unmount();

    const served = serveExpenseReport();
    renderPage(<ExpenseReportPage />, { membership: restrictedTo("title:read") });
    expect(screen.getByText("Sem permissão para ver esta página")).toBeInTheDocument();
    expect(served.queries).toHaveLength(0);
  });
});
