import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aPartner, aStockBalance, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { lastQuery, renderPage, serveBalances, serveHarvests, servePartners } from "../test/helpers";
import { StockBalancesPage } from "./stock-balances-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const joao = aPartner({ id: "p1" });
const sojaJoao = aStockBalance({ owner_id: "p1", owner_name: "João da Silva" });
const sojaLoose = aStockBalance({ harvest_id: null, harvest_name: null, quantity: 3_000_000 });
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
const ureiaEmpty = aStockBalance({
  product_id: "u1",
  product_name: "Ureia 46%",
  category: "fertilizer",
  subcategory: "urea",
  unit: "kilogram",
  harvest_id: null,
  harvest_name: null,
  quantity: 0,
  value: 0,
  average_cost: null,
});
const removedOwner = aStockBalance({ owner_id: "p9", owner_name: null });

describe("StockBalancesPage", () => {
  beforeEach(() => resetNavigation());

  it("shows each balance with its owner, harvest, quantity in kg and sc, value, and average cost", async () => {
    serveBalances(() => [sojaJoao, sojaLoose, diesel, removedOwner], 41);
    renderPage(<StockBalancesPage />);

    const table = await screen.findByRole("table", { name: "Saldos de estoque" });
    const rows = within(table).getAllByRole("row");
    expect(within(rows[1]).getByRole("link", { name: "Soja" })).toHaveAttribute(
      "href",
      "/estoque/movimentos?produto=01960000-0000-7000-8000-0000000000d1&dono=p1&safra=01960000-0000-7000-8000-0000000000f1",
    );
    expect(rows[1]).toHaveTextContent("Grãos · Soja");
    expect(rows[1]).toHaveTextContent("João da Silva");
    expect(rows[1]).toHaveTextContent("Soja 2025/26");
    expect(rows[1]).toHaveTextContent("12.500 kg");
    expect(rows[1]).toHaveTextContent("208,33 sc");
    expect(within(rows[1]).getByTitle("saca de 60 kg")).toBeInTheDocument();
    expect(within(rows[1]).getAllByText("não se aplica a grãos").length).toBeGreaterThan(0);
    expect(rows[2]).toHaveTextContent("Estoque da companhia");
    expect(rows[2]).toHaveTextContent("Sem safra");
    expect(within(rows[2]).getByRole("link", { name: "Soja" })).toHaveAttribute(
      "href",
      "/estoque/movimentos?produto=01960000-0000-7000-8000-0000000000d1&dono=companhia&safra=sem-safra",
    );
    expect(rows[3]).toHaveTextContent("3.000 L");
    expect(rows[3]).toHaveTextContent("R$ 18.300,00");
    expect(rows[3]).toHaveTextContent("R$ 6,10 / L");
    expect(rows[4]).toHaveTextContent("Parceiro removido");
    expect(screen.getByText("41 saldos")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Custo médio: o valor do estoque dividido pela quantidade. Vale para o que não é grão; os preços dos grãos ficam no financeiro.",
      ),
    ).toBeInTheDocument();
  });

  it("sends company_stock and without_harvest for the special choices, and include_zero with the switch", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveBalances(() => [ureiaEmpty]);
    servePartners([joao]);
    serveHarvests(() => []);
    renderPage(<StockBalancesPage />, {
      searchParams: "?dono=companhia&safra=sem-safra",
      onUrlUpdate,
    });

    await screen.findByRole("table", { name: "Saldos de estoque" });
    let query = lastQuery(served);
    expect(query.get("company_stock")).toBe("true");
    expect(query.get("without_harvest")).toBe("true");
    expect(query.has("owner_id")).toBe(false);
    expect(query.has("harvest_id")).toBe(false);
    await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
expect(screen.getByRole("combobox", { name: "Dono: Estoque da companhia" })).toBeInTheDocument();

    await userEvent.click(screen.getByRole("switch", { name: "Mostrar saldos zerados" }));
    await waitFor(() => expect(lastQuery(served).get("include_zero")).toBe("true"));
    expect(screen.getByText("Saldos zerados aparecem em cinza.")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("combobox", { name: "Dono: Estoque da companhia" }));
    await userEvent.click(await screen.findByRole("option", { name: /João da Silva/ }));
    await waitFor(() => expect(lastQuery(served).get("owner_id")).toBe("p1"));
    query = lastQuery(served);
    expect(query.has("company_stock")).toBe(false);
    expect(onUrlUpdate.mock.lastCall?.[0].queryString).toContain("dono=p1");
  });

  it("clears the type when the category changes", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    serveBalances(() => [diesel]);
    renderPage(<StockBalancesPage />, { searchParams: "?categoria=fuel&tipo=diesel_s10", onUrlUpdate });

    await userEvent.click(await screen.findByRole("combobox", { name: "Categoria: Combustíveis" }));
    await userEvent.click(await screen.findByRole("option", { name: "Fertilizantes" }));

    await waitFor(() => expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?categoria=fertilizer"));
  });

  it("invites to register the first movement when there is no stock", async () => {
    serveBalances(() => []);
    renderPage(<StockBalancesPage />);

    expect(await screen.findByRole("heading", { name: "Nenhum saldo ainda" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Registrar movimento" })).toHaveAttribute(
      "href",
      "/estoque/movimentos/novo",
    );
  });

  it("explains that zero balances are hidden when the filters find nothing", async () => {
    serveBalances(() => []);
    renderPage(<StockBalancesPage />, { searchParams: "?categoria=fuel" });

    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(
      screen.getByText(/Saldos zerados não aparecem; ligue "Mostrar saldos zerados" para vê-los./),
    ).toBeInTheDocument();
  });

  it("writes a zero balance and leaves it gray", async () => {
    serveBalances(() => [ureiaEmpty]);
    renderPage(<StockBalancesPage />, { searchParams: "?zerados=true" });

    const row = within(await screen.findByRole("table", { name: "Saldos de estoque" })).getAllByRole("row")[1];
    expect(within(row).getByText("0 kg")).toHaveClass("text-muted-foreground");
    expect(row).toHaveTextContent("R$ 0,00");
  });

  it("offers the movements and the register only to who may", async () => {
    serveBalances(() => [sojaJoao]);
    renderPage(<StockBalancesPage />, { membership: restrictedTo("stock_balance:read", "movement:create") });

    expect(await screen.findByText("Soja", { selector: "span" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Soja" })).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Ações de Soja, João da Silva, Soja 2025/26" }));
    const item = screen.getByRole("menuitem", { name: "Registrar movimento" });
    expect(item).toHaveAttribute(
      "href",
      "/estoque/movimentos/novo?produto=01960000-0000-7000-8000-0000000000d1&dono=p1&safra=01960000-0000-7000-8000-0000000000f1",
    );
    expect(screen.queryByRole("menuitem", { name: "Ver movimentos" })).toBeNull();
  });

  it.each([
    [
      "Soja, João da Silva, Soja 2025/26",
      { ...sojaJoao, quantity: -1_200_000, negative: true },
      `produto=${sojaJoao.product_id}&destino=p1&safra=${sojaJoao.harvest_id}&quantidade=1200000`,
    ],
    [
      "Soja, Estoque da companhia, Sem safra",
      { ...sojaLoose, quantity: -500, negative: true },
      `produto=${sojaLoose.product_id}&destino=companhia&safra=sem-safra&quantidade=500`,
    ],
    [
      "Diesel S10, João da Silva",
      { ...diesel, owner_id: "p1", owner_name: "João da Silva", quantity: -300_000, negative: true },
      "produto=d1&destino=p1&quantidade=300000",
    ],
  ])("offers the transfer that covers a balance below zero: %s", async (name, balance, address) => {
    serveBalances(() => [balance]);
    renderPage(<StockBalancesPage />);

    await userEvent.click(await screen.findByRole("button", { name: `Ações de ${name}` }));
    const items = within(await screen.findByRole("menu")).getAllByRole("menuitem");
    expect(items.map((item) => item.textContent)).toEqual([
      "Ver movimentos",
      "Registrar transferência",
      "Registrar movimento",
    ]);
    expect(items[1]).toHaveAttribute("href", `/estoque/movimentos/novo?tipo=transfer&${address}`);
  });

  it.each([
    ["a balance above zero", sojaJoao, ["stock_balance:read", "movement:create"]],
    [
      "who can't make every transfer",
      { ...sojaJoao, quantity: -1_200_000, negative: true },
      ["stock_balance:read", "stock_entry_exit:create"],
    ],
  ] as const)("offers no transfer to cover on %s", async (_why, balance, permissions) => {
    serveBalances(() => [balance]);
    renderPage(<StockBalancesPage />, { membership: restrictedTo(...permissions) });

    await userEvent.click(await screen.findByRole("button", { name: "Ações de Soja, João da Silva, Soja 2025/26" }));
    expect(await screen.findByRole("menuitem", { name: "Registrar movimento" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Registrar transferência" })).toBeNull();
  });

  it("replaces a picker the member may not read with the reason", async () => {
    serveBalances(() => [sojaJoao]);
    renderPage(<StockBalancesPage />, { membership: restrictedTo("stock_balance:read") });

    expect(await screen.findByText("Você não tem permissão para ver os produtos.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
expect(screen.getByText("Você não tem permissão para ver os parceiros.")).toBeInTheDocument();
    expect(screen.getByText("Você não tem permissão para ver as safras.")).toBeInTheDocument();
  });

  it("shows the API's error, and the forbidden state", async () => {
    server.use(
      http.get("/stock-balances", ({ response }) =>
        response(422).json(errorBody("invalid", "Categoria desconhecida.", "category")),
      ),
    );
    const { unmount } = renderPage(<StockBalancesPage />);
    expect(await screen.findByText("Categoria desconhecida.")).toBeInTheDocument();
    unmount();

    renderPage(<StockBalancesPage />, { membership: restrictedTo("movement:read") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("shows list rows and puts the filters in a sheet on a phone", async () => {
    setViewportWidth(360);
    serveBalances(() => [diesel]);
    renderPage(<StockBalancesPage />);

    const list = await screen.findByRole("list", { name: "Saldos de estoque" });
    expect(list).toHaveTextContent("Estoque da companhia");
    expect(list).toHaveTextContent("Valor R$ 18.300,00 · Custo médio R$ 6,10 / L");
    expect(screen.getByRole("button", { name: "Filtros" })).toBeInTheDocument();
  });
});
