import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { periodDateParams, todayInBrasilia } from "@/lib/period";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { aReportLine } from "../test/factories";
import { lastQuery, renderPage, serveReport } from "../test/helpers";
import { CategoryReportPage } from "./category-report-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const lines = [
  aReportLine({ category_id: "g", category_name: "Compra de grão", system_key: "grain_purchase", due: 4_392_000, done: 2_196_000 }),
  aReportLine({ category_id: "f", category_name: "Combustível", due: 310_000, done: 310_000 }),
  aReportLine({ category_id: "e", category_name: "Energia", due: 184_000, done: 0 }),
  aReportLine({ category_id: "m", category_name: "Manutenção", due: 0, done: 0 }),
  aReportLine({ category_id: "s", category_name: "Venda de grão", kind: "income", due: 12_000_000, done: 7_800_000 }),
  aReportLine({ category_id: "t", category_name: "Taxa de secagem e limpeza", kind: "income", due: 240_000, done: 240_000 }),
];

const month = periodDateParams({ preset: "mes", from: null, to: null }, todayInBrasilia());

describe("CategoryReportPage", () => {
  it("splits this month's report into despesas and receitas with their totals", async () => {
    const served = serveReport(lines);
    renderPage(<CategoryReportPage />);

    const expenses = await screen.findByRole("table", { name: "Despesas por categoria no período" });
    expect(lastQuery(served).get("from")).toBe(month.from);
    expect(lastQuery(served).get("to")).toBe(month.to);
    expect(screen.getByRole("heading", { level: 2, name: "Despesas" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Receitas" })).toBeInTheDocument();
    const header = within(expenses).getAllByRole("columnheader").map((cell) => cell.textContent);
    expect(header).toEqual(["Categoria", "Vence no período", "Pago no período"]);
    const total = within(expenses).getByRole("rowheader", { name: "Total das despesas" }).closest("tr");
    expect(total).toHaveTextContent("R$ 48.860,00");
    expect(total).toHaveTextContent("R$ 25.060,00");
    expect(within(expenses).getByText("Manutenção").closest("tr")).toHaveClass("text-muted-foreground");

    const incomes = screen.getByRole("table", { name: "Receitas por categoria no período" });
    expect(within(incomes).getAllByRole("columnheader").map((cell) => cell.textContent)).toEqual([
      "Categoria",
      "Vence no período",
      "Recebido no período",
    ]);
    expect(within(incomes).getByRole("rowheader", { name: "Total das receitas" }).closest("tr")).toHaveTextContent(
      "R$ 80.400,00",
    );
    expect(screen.getByText(/Recebido menos pago no período:/)).toHaveTextContent(
      "Recebido menos pago no período: R$ 55.340,00",
    );
    expect(
      screen.getByText(
        "Vence: o valor das parcelas com data no período. Pago ou recebido: o que entrou ou saiu das contas no período, com juros, multa e desconto, mais os lançamentos manuais.",
      ),
    ).toBeInTheDocument();
  });

  it("hides the difference when nothing was paid or received", async () => {
    serveReport([aReportLine({ due: 100, done: 0 })]);
    renderPage(<CategoryReportPage />);
    await screen.findByRole("table", { name: "Despesas por categoria no período" });
    expect(screen.queryByText(/Recebido menos pago/)).not.toBeInTheDocument();
  });

  it("shows two skeleton tables while it loads", () => {
    server.use(http.get("/finance/reports/categories", () => new Promise(() => undefined)));
    renderPage(<CategoryReportPage />);
    expect(screen.getByRole("heading", { level: 1, name: "Resumo por categoria" })).toBeInTheDocument();
    expect(screen.getAllByTestId("loading-row")).toHaveLength(8);
  });

  it("invites to change the period when no category has a number", async () => {
    serveReport([aReportLine({ due: 0, done: 0 })]);
    renderPage(<CategoryReportPage />);
    expect(await screen.findByRole("heading", { name: "Nada neste período" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Nenhuma conta venceu e nada foi pago ou recebido neste período. Escolha outro período.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Mudar o período" }));
    expect(await screen.findByRole("radio", { name: "Este mês" })).toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "Todo o período" })).not.toBeInTheDocument();
  });

  it("asks again with the chosen period and announces it", async () => {
    const served = serveReport(lines);
    renderPage(<CategoryReportPage />);
    await screen.findByRole("table", { name: "Despesas por categoria no período" });
    await userEvent.click(screen.getByRole("button", { name: /Período/ }));
    await userEvent.click(await screen.findByRole("radio", { name: "Hoje" }));
    const today = todayInBrasilia();
    await waitFor(() => expect(lastQuery(served).get("from")).toBe(today));
    expect(lastQuery(served).get("to")).toBe(today);
    expect(await screen.findByText("Resumo atualizado para Hoje")).toBeInTheDocument();
  });

  it("shows the API's message with a retry when it fails", async () => {
    server.use(
      http.get("/finance/reports/categories", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderPage(<CategoryReportPage />);
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("closes the page without finance_report:read", () => {
    renderPage(<CategoryReportPage />, { membership: restrictedTo("category:read") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("turns each table into labelled rows on a phone", async () => {
    setViewportWidth(360);
    serveReport(lines);
    renderPage(<CategoryReportPage />);
    const list = await screen.findByRole("list", { name: "Receitas por categoria no período" });
    const items = within(list).getAllByRole("listitem");
    expect(within(items[0]).getByRole("heading", { level: 3, name: "Venda de grão" })).toBeInTheDocument();
    expect(within(items[0]).getByText("Vence")).toBeInTheDocument();
    expect(within(items[0]).getByText("Recebido")).toBeInTheDocument();
    expect(within(items[items.length - 1]).getByRole("heading", { name: "Total das receitas" })).toBeInTheDocument();
  });
});
