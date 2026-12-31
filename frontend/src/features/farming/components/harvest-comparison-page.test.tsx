import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { restrictedTo } from "@/test/render";

import {
  HARVEST_ID,
  PLANTING_ID,
  aComparison,
  holdField,
  lastQuery,
  leaveWindowAndComeBack,
  renderPage,
  serveComparison,
  serveFarmFilters,
  serveHarvests,
  servePlantings,
} from "../test/helpers";
import { HarvestComparisonPage } from "./harvest-comparison-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

beforeEach(() => {
  serveHarvests();
  servePlantings();
  serveFarmFilters();
});

describe("HarvestComparisonPage", () => {
  it("compares every plantio of the safra with the API's totals, in alqueire paulista (AC-25, AC-28)", async () => {
    const report = serveComparison(() => aComparison());
    renderPage(<HarvestComparisonPage />);

    const table = await screen.findByRole("table", { name: "Talhões da safra Soja 2025/26: custo e produtividade" });
    expect(lastQuery(report).get("harvest_id")).toBe(HARVEST_ID);
    expect(screen.getByText("2 talhões na safra")).toBeInTheDocument();
    const first = within(table).getByRole("link", { name: "Talhão A" }).closest("tr");
    if (!first) throw new Error("No row");
    expect(within(first).getAllByText("100,00 alq. paulista").length).toBeGreaterThan(0);
    expect(within(first).getByText("R$ 653.400,00")).toBeInTheDocument();
    expect(within(first).getByText("R$ 6.534,00")).toBeInTheDocument();
    expect(first).toHaveTextContent(/14\.520,00\ssc/);
    expect(within(first).getByText("145,20 sc/alq. paulista")).toBeInTheDocument();
    expect(within(first).getByText("R$ 45,00")).toBeInTheDocument();
    expect(within(first).getByText("Paraúna")).toBeInTheDocument();

    const second = within(table).getByRole("link", { name: "Baixada" }).closest("tr");
    if (!second) throw new Error("No row");
    expect(within(second).getByText("Sem propriedade")).toBeInTheDocument();
    expect(within(second).getAllByText("sem colheita").length).toBe(3);
    expect(within(table).getByRole("rowheader", { name: "Total da safra" })).toBeInTheDocument();
    expect(
      screen.getByText(/A produtividade do total conta a área de todos os talhões da safra/),
    ).toBeInTheDocument();
    expect(screen.getByText(/O custo é o que o talhão gastou na safra/)).toBeInTheDocument();
  });

  it("says the word safra once when the harvest's name already has it", async () => {
    serveComparison(() => aComparison({ harvest_name: "Safra 2025/26" }));
    renderPage(<HarvestComparisonPage />);
    expect(
      await screen.findByRole("table", { name: "Talhões da Safra 2025/26: custo e produtividade" }),
    ).toBeInTheDocument();
    expect(screen.getByText(/^Comparação atualizada para a Safra 2025\/26, em /)).toBeInTheDocument();
  });

  it("shows what is of no talhão apart from the costs, and says when payroll is hidden", async () => {
    let payrollHidden = false;
    serveComparison(() => aComparison({ payroll_hidden: payrollHidden }));
    const { unmount } = renderPage(<HarvestComparisonPage />);

    const outside = await screen.findByRole("region", { name: "Fora dos talhões" });
    for (const [label, value] of [
      ["Produtos aplicados nos talhões", "R$ 500,00"],
      ["Usado na safra, fora dos talhões", "R$ 70,00"],
      ["Despesas gerais do período", "R$ 230,00"],
      ["Juros e multas das contas dos talhões", "R$ 90,00"],
    ]) {
      expect(within(outside).getByText(label).closest("div")).toHaveTextContent(value);
    }
    expect(within(outside).getByText(/^Destes valores, só os produtos aplicados entram no custo dos talhões\./)).toBeInTheDocument();
    expect(within(outside).getByText(/a conta dela digitada à parte contam nas duas linhas/)).toBeInTheDocument();
    expect(screen.queryByText(/Sem os gastos com pessoal/)).not.toBeInTheDocument();
    unmount();

    payrollHidden = true;
    renderPage(<HarvestComparisonPage />);
    expect(await screen.findByText(/Sem os gastos com pessoal/)).toBeInTheDocument();
  });

  it("falls back to the safra in progress when ?safra is unknown, without asking for the unknown one", async () => {
    const report = serveComparison(() => aComparison());
    renderPage(<HarvestComparisonPage />, { searchParams: "?safra=01960000-0000-7000-8000-00000000dead" });

    await screen.findByRole("table", { name: /Talhões da safra/ });
    expect(report.queries.map((query) => query.get("harvest_id"))).toEqual([HARVEST_ID]);
  });

  it("switches the area unit without asking again, and keeps it in the URL", async () => {
    const report = serveComparison(() => aComparison());
    renderPage(<HarvestComparisonPage />);
    const table = await screen.findByRole("table", { name: /Talhões da safra/ });
    expect(within(table).getByRole("columnheader", { name: "Custo por alq. paulista" })).toBeInTheDocument();
    const calls = report.queries.length;

    await userEvent.click(screen.getByRole("combobox", { name: "Área: Alqueire paulista" }));
    await userEvent.click(await screen.findByRole("option", { name: "Hectare" }));
    await waitFor(() => expect(within(table).getByRole("columnheader", { name: "Custo por ha" })).toBeInTheDocument());
    expect(within(table).getAllByText("242,00 ha").length).toBeGreaterThan(0);
    expect(within(table).getAllByText("R$ 2.700,00").length).toBeGreaterThan(0);
    expect(within(table).getAllByText("60,00 sc/ha").length).toBeGreaterThan(0);
    expect(report.queries.length).toBe(calls);
  });

  it("opens the plantio and offers the colheita from the row's menu", async () => {
    serveComparison(() => aComparison());
    renderPage(<HarvestComparisonPage />);
    await screen.findByRole("table", { name: /Talhões da safra/ });
    await userEvent.click(screen.getByRole("button", { name: "Ações do plantio Talhão A" }));
    expect(await screen.findByRole("menuitem", { name: "Ver custos e aplicações" })).toHaveAttribute(
      "href",
      `/lavoura/plantios/${PLANTING_ID}`,
    );
    expect(screen.getByRole("menuitem", { name: "Registrar colheita" })).toHaveAttribute(
      "href",
      `/lavoura/colheitas/nova?plantio=${PLANTING_ID}`,
    );
    expect(screen.getByRole("menuitem", { name: "Registrar aplicação" })).toHaveAttribute(
      "href",
      `/lavoura/aplicacoes/nova?plantio=${PLANTING_ID}`,
    );
  });

  it("leaves the application out of the row's menu for who can't read the products its form asks for", async () => {
    serveComparison(() => aComparison());
    renderPage(<HarvestComparisonPage />, {
      membership: restrictedTo(
        "field_cost:read",
        "harvest:read",
        "field:read",
        "field_application:create",
        "field_harvest:create",
      ),
    });
    await screen.findByRole("table", { name: /Talhões da safra/ });
    await userEvent.click(screen.getByRole("button", { name: "Ações do plantio Talhão A" }));
    expect(await screen.findByRole("menuitem", { name: "Registrar colheita" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Registrar aplicação" })).not.toBeInTheDocument();
  });

  it("shows the empty state when the safra has no plantio", async () => {
    serveComparison(() => aComparison({ rows: [] }));
    renderPage(<HarvestComparisonPage />);
    expect(await screen.findByText("Nenhum talhão nesta safra")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "Adicionar plantio" }).length).toBeGreaterThan(0);
  });

  it("is forbidden without field_cost:read", () => {
    renderPage(<HarvestComparisonPage />, { membership: restrictedTo("field:read") });
    expect(screen.getByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });

  it("keeps the plantio's dialog and what was typed when the talhão's area is read again (AC-6)", async () => {
    serveComparison(() => aComparison());
    const field = holdField();
    const { queryClient } = renderPage(<HarvestComparisonPage />);
    await screen.findByRole("table", { name: /Talhões da safra/ });
    await userEvent.click(screen.getByRole("button", { name: "Ações do plantio Talhão A" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Editar plantio" }));
    await field.answer("failed");
    const dialog = await screen.findByRole("dialog", { name: "Editar plantio" });
    const cultivar = await within(dialog).findByRole("textbox", { name: "Cultivar (opcional)" });
    await userEvent.clear(cultivar);
    await userEvent.type(cultivar, "TMG 7063");

    leaveWindowAndComeBack();
    await field.waiting();
    expect(cultivar).toBeInTheDocument();
    await field.answer("failed");
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(cultivar).toBeInTheDocument();

    leaveWindowAndComeBack();
    await field.answer("found");
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(cultivar).toBeInTheDocument();
    expect(cultivar).toHaveValue("TMG 7063");
  });
});
