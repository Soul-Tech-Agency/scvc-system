import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aHarvest, aPartner, aProduct, aStockBalance, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import {
  isNegativeCountQuery,
  lastQuery,
  renderPage,
  serveBalances,
  serveHarvests,
  serveProducts,
  servePartners,
} from "../test/helpers";
import { StockBalancesPage } from "./stock-balances-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const soja = aStockBalance();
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
const ureia = aStockBalance({
  product_id: "u1",
  product_name: "Ureia 46%",
  category: "fertilizer",
  subcategory: "urea",
  unit: "kilogram",
  harvest_id: null,
  harvest_name: null,
  quantity: 5_000_000,
  value: 1_100_000,
  average_cost: 220,
});
const seeds = aStockBalance({
  product_id: "s1",
  product_name: "Semente de milho",
  category: "seed",
  subcategory: "corn",
  unit: "unit",
  harvest_id: null,
  harvest_name: null,
  quantity: 40,
  value: 124_000,
  average_cost: 3_100,
});

describe("StockBalancesPage filters and formats", () => {
  beforeEach(() => resetNavigation());

  it("asks for the first page with no filter and without include_zero", async () => {
    const served = serveBalances(() => [soja], 41);
    renderPage(<StockBalancesPage />);

    await screen.findByRole("table", { name: "Saldos de estoque" });
    const query = lastQuery(served);
    expect(query.get("page")).toBe("1");
    expect(query.get("per_page")).toBe("20");
    for (const key of [
      "product_id",
      "owner_id",
      "company_stock",
      "harvest_id",
      "without_harvest",
      "category",
      "subcategory",
      "include_zero",
    ]) {
      expect(query.has(key)).toBe(false);
    }
    expect(screen.queryByText("Saldos zerados aparecem em cinza.")).toBeNull();
  });

  it("maps every URL filter to its API parameter", async () => {
    const served = serveBalances(() => [diesel]);
    renderPage(<StockBalancesPage />, {
      searchParams: "?produto=d1&dono=p1&safra=h1&categoria=fuel&tipo=diesel_s10&zerados=true",
    });

    await screen.findByRole("table", { name: "Saldos de estoque" });
    const query = lastQuery(served);
    expect(query.get("product_id")).toBe("d1");
    expect(query.get("owner_id")).toBe("p1");
    expect(query.get("harvest_id")).toBe("h1");
    expect(query.get("category")).toBe("fuel");
    expect(query.get("subcategory")).toBe("diesel_s10");
    expect(query.get("include_zero")).toBe("true");
    expect(query.has("company_stock")).toBe(false);
    expect(query.has("without_harvest")).toBe(false);
  });

  it("ignores a zerados value that is not true", async () => {
    const served = serveBalances(() => [diesel]);
    renderPage(<StockBalancesPage />, { searchParams: "?zerados=talvez" });

    await screen.findByRole("table", { name: "Saldos de estoque" });
    expect(lastQuery(served).has("include_zero")).toBe(false);
    await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
    expect(screen.getByRole("switch", { name: "Mostrar saldos zerados" })).not.toBeChecked();
  });

  it("goes back to page 1 when a filter changes", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    serveBalances(() => [diesel], 90);
    renderPage(<StockBalancesPage />, { searchParams: "?pagina=3", onUrlUpdate });

    await userEvent.click(await screen.findByRole("button", { name: /^Mais filtros/ }));
    await userEvent.click(await screen.findByRole("switch", { name: "Mostrar saldos zerados" }));

    await waitFor(() => expect(onUrlUpdate).toHaveBeenCalled());
    const queryString = onUrlUpdate.mock.lastCall?.[0].queryString ?? "";
    expect(queryString).toContain("zerados=true");
    expect(queryString).not.toContain("pagina=3");
  });

  it("clears every filter and the switch with Limpar filtros", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveBalances(() => [diesel]);
    renderPage(<StockBalancesPage />, {
      searchParams: "?produto=d1&dono=companhia&safra=sem-safra&categoria=fuel&zerados=true&pagina=2",
      onUrlUpdate,
    });

    await userEvent.click(await screen.findByRole("button", { name: "Limpar filtros" }));

    await waitFor(() => expect(lastQuery(served).has("category")).toBe(false));
    const query = lastQuery(served);
    for (const key of ["product_id", "company_stock", "without_harvest", "include_zero"]) {
      expect(query.has(key)).toBe(false);
    }
    expect(query.get("page")).toBe("1");
    await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
    expect(screen.getByRole("switch", { name: "Mostrar saldos zerados" })).not.toBeChecked();
  });

  it("disables the type until a category is chosen and says why", async () => {
    serveBalances(() => [diesel]);
    renderPage(<StockBalancesPage />);

    await screen.findByRole("table", { name: "Saldos de estoque" });
    await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
    const type = screen.getByRole("combobox", { name: "Tipo: Todos" });
    expect(type).toBeDisabled();
    expect(type).toHaveAccessibleDescription("Escolha uma categoria.");
  });

  it("sends the product chosen in the filter as product_id", async () => {
    const served = serveBalances(() => [diesel]);
    serveProducts(() => [aProduct({ id: "d1", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" })]);
    renderPage(<StockBalancesPage />);

    await userEvent.click(await screen.findByRole("combobox", { name: "Produto: Todos" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Diesel S10/ }));

    await waitFor(() => expect(lastQuery(served).get("product_id")).toBe("d1"));
  });

  it("sends a harvest chosen in the filter as harvest_id and never with without_harvest", async () => {
    const served = serveBalances(() => [soja]);
    serveHarvests(() => [aHarvest({ id: "h1" })]);
    renderPage(<StockBalancesPage />, { searchParams: "?safra=sem-safra" });

    await userEvent.click(await screen.findByRole("combobox", { name: "Safra: Sem safra" }));
    await userEvent.click(await screen.findByRole("option", { name: /Soja 2025\/26/ }));

    await waitFor(() => expect(lastQuery(served).get("harvest_id")).toBe("h1"));
    expect(lastQuery(served).has("without_harvest")).toBe(false);
  });

  it("shows liters and units without sacas, and a supply in kilos without them", async () => {
    serveBalances(() => [diesel, ureia, seeds, soja]);
    renderPage(<StockBalancesPage />);

    const rows = within(await screen.findByRole("table", { name: "Saldos de estoque" })).getAllByRole("row");
    expect(rows[1]).toHaveTextContent("3.000 L");
    expect(rows[1]).not.toHaveTextContent("sc");
    expect(rows[2]).toHaveTextContent("5.000 kg");
    expect(rows[2]).not.toHaveTextContent(/\d sc/);
    expect(rows[2]).toHaveTextContent("R$ 11.000,00");
    expect(rows[2]).toHaveTextContent("R$ 2,20 / kg");
    expect(rows[3]).toHaveTextContent("40 un");
    expect(rows[3]).toHaveTextContent("R$ 1.240,00");
    expect(rows[3]).toHaveTextContent("R$ 31,00 / un");
    expect(rows[4]).toHaveTextContent("12.500 kg");
    expect(rows[4]).toHaveTextContent("208,33 sc");
  });

  it("shows a dash and no average cost for an empty supply balance", async () => {
    serveBalances(() => [aStockBalance({ ...ureia, quantity: 0, value: 0, average_cost: null })]);
    renderPage(<StockBalancesPage />, { searchParams: "?zerados=true" });

    const row = within(await screen.findByRole("table", { name: "Saldos de estoque" })).getAllByRole("row")[1];
    expect(row).toHaveTextContent("0 kg");
    expect(row).toHaveTextContent("R$ 0,00");
    expect(row).not.toHaveTextContent("/ kg");
  });

  it("marks the sacas with its meaning only on the first grain row", async () => {
    serveBalances(() => [soja, aStockBalance({ harvest_id: null, harvest_name: null })]);
    renderPage(<StockBalancesPage />);

    await screen.findByRole("table", { name: "Saldos de estoque" });
    expect(screen.getAllByTitle("saca de 60 kg")).toHaveLength(1);
  });

  it("announces the count politely", async () => {
    serveBalances(() => [diesel], 41);
    renderPage(<StockBalancesPage />);

    expect(await screen.findByText("41 saldos")).toHaveAttribute("aria-live", "polite");
  });

  it("says 1 saldo in the singular", async () => {
    serveBalances(() => [diesel], 1);
    renderPage(<StockBalancesPage />);

    expect(await screen.findByText("1 saldo")).toBeInTheDocument();
  });

  it("shows the API's error with a retry that loads the balances", async () => {
    let calls = 0;
    server.use(
      http.get("/stock-balances", ({ request, response }) => {
        if (isNegativeCountQuery(new URL(request.url).searchParams)) {
          return response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 0 } });
        }
        calls += 1;
        return calls === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: [diesel], meta: { page: 1, per_page: 20, total: 1 } });
      }),
    );
    renderPage(<StockBalancesPage />);

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(await screen.findByRole("table", { name: "Saldos de estoque" })).toBeInTheDocument();
  });

  it("keeps the other filters working when a picker is not allowed", async () => {
    const served = serveBalances(() => [diesel]);
    servePartners([aPartner({ id: "p1" })]);
    renderPage(<StockBalancesPage />, { searchParams: "?categoria=fuel" });

    await screen.findByRole("table", { name: "Saldos de estoque" });
    await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
    await userEvent.click(screen.getByRole("switch", { name: "Mostrar saldos zerados" }));

    await waitFor(() => expect(lastQuery(served).get("include_zero")).toBe("true"));
    expect(lastQuery(served).get("category")).toBe("fuel");
  });
});

describe("StockBalancesPage on a phone", () => {
  beforeEach(() => resetNavigation());

  it("puts the six filters, the switch included, in the Filtros sheet and applies them together", async () => {
    setViewportWidth(360);
    const served = serveBalances(() => [diesel]);
    renderPage(<StockBalancesPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Filtros" }));
    const sheet = await screen.findByRole("dialog", { name: "Filtros" });
    expect(within(sheet).getByRole("combobox", { name: "Produto: Todos" })).toBeInTheDocument();
    expect(within(sheet).getByRole("combobox", { name: "Dono: Todos" })).toBeInTheDocument();
    expect(within(sheet).getByRole("combobox", { name: "Safra: Todas" })).toBeInTheDocument();
    expect(within(sheet).getByRole("combobox", { name: "Categoria: Todas" })).toBeInTheDocument();
    expect(within(sheet).getByRole("combobox", { name: "Tipo: Todos" })).toBeInTheDocument();
    await userEvent.click(within(sheet).getByRole("switch", { name: "Mostrar saldos zerados" }));
    expect(lastQuery(served).has("include_zero")).toBe(false);
    await userEvent.click(within(sheet).getByRole("button", { name: "Aplicar" }));

    await waitFor(() => expect(lastQuery(served).get("include_zero")).toBe("true"));
    expect(screen.getByRole("button", { name: "Filtros (1)" })).toBeInTheDocument();
  });

  it("shows the quantity with the sacas under it on the right of the row, and the supply's value line", async () => {
    setViewportWidth(360);
    serveBalances(() => [soja, ureia]);
    renderPage(<StockBalancesPage />);

    const list = await screen.findByRole("list", { name: "Saldos de estoque" });
    const items = within(list).getAllByRole("listitem");
    expect(items[0]).toHaveTextContent("12.500 kg");
    expect(items[0]).toHaveTextContent("208,33 sc");
    expect(items[0]).not.toHaveTextContent("Valor");
    expect(items[1]).toHaveTextContent("Valor R$ 11.000,00 · Custo médio R$ 2,20 / kg");
  });
});
