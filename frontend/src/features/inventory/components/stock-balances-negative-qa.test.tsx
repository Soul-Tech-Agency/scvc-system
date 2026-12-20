import { QueryClient } from "@tanstack/react-query";
import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setDefaultHarvestId } from "@/lib/default-harvest";
import { stockBalanceKeys } from "@/lib/records/stock-balances";
import { aHarvest, aStockBalance } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { activeCompany, isNegativeCountQuery, lastQuery, renderPage, serveBalances, serveHarvests } from "../test/helpers";
import { StockBalancesPage } from "./stock-balances-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const NOTICE =
  "Algum saldo está abaixo de zero. Para cobrir o de um parceiro, registre a entrada do produto para ele, a venda da empresa para ele ou uma transferência de outro parceiro. Para cobrir o do estoque da companhia, registre uma entrada ou um ajuste de «Aumentar o saldo»; no fechamento da safra, você escolhe se ele vira sobra técnica ou se cobre com uma entrada.";

const negativeUrea = aStockBalance({
  product_id: "u1",
  product_name: "Ureia 46%",
  category: "fertilizer",
  subcategory: "urea",
  harvest_id: null,
  harvest_name: null,
  owner_id: "p1",
  owner_name: "João da Silva",
  quantity: -250_000,
  negative: true,
  value: 0,
  average_cost: null,
});
const diesel = aStockBalance({
  product_id: "d1",
  product_name: "Diesel S10",
  category: "fuel",
  subcategory: "diesel_s10",
  unit: "liter",
  harvest_id: null,
  harvest_name: null,
  quantity: 3_000_000,
  value: 1_830_000,
  average_cost: 610,
});

describe("StockBalancesPage: negative balances, QA regressions (AC-18 to AC-21)", () => {
  beforeEach(() => resetNavigation());

  it("clears the badge and the notice by itself once the balance is back to 0 or more (AC-21)", async () => {
    let rows = [negativeUrea, diesel];
    serveBalances(() => rows);
    const queryClient = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    renderPage(<StockBalancesPage />, { queryClient });

    expect(await screen.findByText("1 saldo negativo.")).toBeInTheDocument();
    const table = screen.getByRole("table", { name: "Saldos de estoque" });
    expect(within(table).getByText("Saldo negativo")).toBeInTheDocument();

    // An entry covers the partner: the balance is zero (hidden by default) and nothing is negative.
    rows = [diesel];
    await queryClient.invalidateQueries({ queryKey: stockBalanceKeys.all });

    await waitFor(() => expect(screen.queryByText(NOTICE)).toBeNull());
    expect(screen.queryByText("1 saldo negativo.")).toBeNull();
    expect(screen.queryByRole("button", { name: "Ver saldos negativos" })).toBeNull();
    expect(within(screen.getByRole("table", { name: "Saldos de estoque" })).queryByText("Saldo negativo")).toBeNull();
  });

  it("keeps the list working and shows no notice when the count request fails", async () => {
    serveBalances(() => [negativeUrea, diesel]);
    server.use(
      http.get("/stock-balances", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        if (isNegativeCountQuery(query)) {
          return response(500).json({
            error: { code: "internal", message: "Algo deu errado.", field: null },
          });
        }
        return response(200).json({
          data: [negativeUrea, diesel],
          meta: { page: 1, per_page: 20, total: 2 },
        });
      }),
    );
    renderPage(<StockBalancesPage />);

    const table = await screen.findByRole("table", { name: "Saldos de estoque" });
    expect(within(table).getAllByRole("row")).toHaveLength(3);
    expect(within(table).getByText("Saldo negativo")).toBeInTheDocument();
    expect(screen.queryByText(NOTICE)).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("uses the generic empty state, not the negative one, when the negative filter meets another filter", async () => {
    serveBalances(() => [diesel]);
    renderPage(<StockBalancesPage />, { searchParams: "?negativo=sim&categoria=fuel" });

    expect(await screen.findByText("Nada encontrado")).toBeInTheDocument();
    expect(screen.queryByText("Nenhum saldo está negativo agora.")).toBeNull();
  });

  it("never sends include_zero with the negative filter, even for a stale zerados in the URL", async () => {
    const served = serveBalances(() => [negativeUrea]);
    renderPage(<StockBalancesPage />, { searchParams: "?negativo=sim&zerados=true" });

    await screen.findByRole("table", { name: "Saldos de estoque" });
    for (const query of [...served.queries, ...served.countQueries]) {
      expect(query.has("include_zero")).toBe(false);
    }
  });

  it("keeps a negative row visible with the zerados switch on (it hides nothing negative)", async () => {
    serveBalances(() => [negativeUrea, diesel]);
    renderPage(<StockBalancesPage />, { searchParams: "?zerados=true" });

    const table = await screen.findByRole("table", { name: "Saldos de estoque" });
    expect(within(table).getByText("Saldo negativo")).toBeInTheDocument();
    expect(within(table).getAllByRole("row")[1]).toHaveTextContent("−250 kg");
  });

  it("labels the quantity for a screen reader as negative and keeps the notice a status region", async () => {
    serveBalances(() => [negativeUrea, diesel]);
    renderPage(<StockBalancesPage />);

    const table = await screen.findByRole("table", { name: "Saldos de estoque" });
    const row = within(table).getAllByRole("row")[1];
    expect(row.textContent).toMatch(/negativo:\s*−250\s+kg/);
    const notice = (await screen.findByText(NOTICE)).closest("[role=status]");
    expect(notice).not.toBeNull();
  });

  describe("AC-20a: turning the negative filter on clears the harvest, default included", () => {
    const USER = "01960000-0000-7000-8000-0000000000b1";
    const soy = aHarvest();
    const corn = aHarvest({ id: "01960000-0000-7000-8000-0000000000f2", name: "Milho 2025/26" });
    // The server honours harvest_id as the real API does: a harvest-less (non-grain) balance never matches one.
    const byHarvest = (query: URLSearchParams) => {
      const wanted = query.get("harvest_id");
      return [negativeUrea, diesel].filter((row) => wanted === null || row.harvest_id === wanted);
    };

    function withDefaultHarvest() {
      serveHarvests(() => [soy, corn]);
      setDefaultHarvestId({ userId: USER, companyId: activeCompany.id }, soy.id);
    }

    it("the notice action shows every harvest, so the non-grain negative row appears", async () => {
      withDefaultHarvest();
      const served = serveBalances(byHarvest);
      renderPage(<StockBalancesPage />, { userId: USER });
      await waitFor(() => expect(lastQuery(served).get("harvest_id")).toBe(soy.id));

      await userEvent.click(await screen.findByRole("button", { name: "Ver saldos negativos" }));

      await waitFor(() => expect(lastQuery(served).get("negative")).toBe("true"));
      expect(lastQuery(served).has("harvest_id")).toBe(false);
      const table = await screen.findByRole("table", { name: "Saldos de estoque" });
      expect(within(table).getByText("Ureia 46%")).toBeInTheDocument();
      expect(screen.queryByText("Nada encontrado")).toBeNull();
      expect(await screen.findByRole("combobox", { name: "Safra: Todas" })).toBeInTheDocument();
    });

    it("the switch shows every harvest too", async () => {
      withDefaultHarvest();
      const served = serveBalances(byHarvest);
      renderPage(<StockBalancesPage />, { userId: USER });
      await waitFor(() => expect(lastQuery(served).get("harvest_id")).toBe(soy.id));

      await userEvent.click(await screen.findByRole("switch", { name: "Só saldos negativos" }));

      await waitFor(() => expect(lastQuery(served).get("negative")).toBe("true"));
      expect(lastQuery(served).has("harvest_id")).toBe(false);
      const table = await screen.findByRole("table", { name: "Saldos de estoque" });
      expect(within(table).getByText("Ureia 46%")).toBeInTheDocument();
      expect(screen.queryByText("Nada encontrado")).toBeNull();
    });

    it("a harvest on top of the negative filter still narrows the list (the member may narrow again)", async () => {
      withDefaultHarvest();
      const served = serveBalances(byHarvest);
      renderPage(<StockBalancesPage />, { userId: USER, searchParams: `?negativo=sim&safra=${corn.id}` });

      await waitFor(() => expect(lastQuery(served).get("harvest_id")).toBe(corn.id));
      expect(lastQuery(served).get("negative")).toBe("true");
    });

    it("turning the filter off does not bring the default harvest back by itself", async () => {
      withDefaultHarvest();
      const served = serveBalances(byHarvest);
      renderPage(<StockBalancesPage />, { userId: USER });
      await userEvent.click(await screen.findByRole("switch", { name: "Só saldos negativos" }));
      await waitFor(() => expect(lastQuery(served).get("negative")).toBe("true"));

      await userEvent.click(screen.getByRole("switch", { name: "Só saldos negativos" }));

      await waitFor(() => expect(lastQuery(served).has("negative")).toBe(false));
      expect(lastQuery(served).has("harvest_id")).toBe(false);
    });
  });
});
