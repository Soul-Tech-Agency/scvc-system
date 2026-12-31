import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { periodDateParams, todayInBrasilia } from "@/lib/period";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import {
  CONTRACT_ID,
  PURCHASE_ID,
  TITLE_ID,
  aBoardPrice,
  aPurchase,
  aPurchaseAboveContract,
  sacks,
} from "../test/factories";
import { lastQuery, renderPage, serveBoardPrices, servePurchases } from "../test/helpers";
import { PurchasesPage } from "./purchases-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

const MOVEMENT = "01960000-0000-7000-8000-0000000004a1";

const spot = aPurchase({
  id: "01960000-0000-7000-8000-0000000002e2",
  producer_name: "João da Silva",
  product_name: "Milho",
  harvest_name: "Milho 2025",
  contract_id: null,
  contract_pricing: null,
  contract_partner_name: null,
  quantity: sacks(360),
  value: 2_196_000,
  spot_price: { board_price_id: "bp1", board_price: 5_900, board_price_effective_at: null, premium: 200 },
  items: [
    {
      quantity: sacks(360),
      price_per_sack: 6_100,
      value: 2_196_000,
      board_price: 5_900,
      board_price_effective_at: null,
      board_price_id: "bp1",
    },
  ],
  stock_movement_id: MOVEMENT,
  title_id: TITLE_ID,
});

const pending = aPurchase({
  status: "pending",
  producer_name: "Magno",
  harvest_id: null,
  harvest_name: null,
  contract_id: null,
  contract_pricing: null,
  value: null,
  items: [
    { quantity: sacks(100), price_per_sack: null, value: null, board_price: null, board_price_effective_at: null, board_price_id: null },
  ],
});

function pendingCount(count: number) {
  return (query: URLSearchParams, rows: unknown[]) =>
    query.get("status") === "pending" && query.get("per_page") === "1" ? count : rows.length;
}

describe("PurchasesPage", () => {
  it("lists the purchases of the last 30 days with the price and where it came from", async () => {
    const purchases = servePurchases((query) => (query.get("per_page") === "1" ? [] : [spot, pending]), pendingCount(0));
    renderPage(<PurchasesPage />);

    const table = await screen.findByRole("table", { name: "Lista de compras de grão" });
    expect(within(table).getByRole("link", { name: "João da Silva" })).toHaveAttribute(
      "href",
      `/comercial/compras/${spot.id}`,
    );
    expect(within(table).getAllByText("Milho · Milho 2025").length).toBeGreaterThan(0);
    expect(within(table).getAllByText("Soja · Sem safra").length).toBeGreaterThan(0);
    expect(plain(within(table).getByText(/^Lousa R\$/))).toBe("Lousa R$ 59,00 + R$ 2,00");
    expect(within(table).getByText("Sem preço")).toBeInTheDocument();
    expect(screen.getByText("2 compras")).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Compras que precisam de você" })).not.toBeInTheDocument();
    const range = periodDateParams({ preset: "30d", from: null, to: null }, todayInBrasilia());
    const list = purchases.queries.find((query) => query.get("per_page") === "20");
    expect(list?.get("from")).toBe(range.from);
    expect(list?.get("to")).toBe(range.to);
    expect(screen.getByRole("link", { name: "Registrar compra" })).toHaveAttribute("href", "/comercial/compras/nova");
  });

  it.each([
    ["the table", 1280, () => screen.findByRole("table", { name: "Lista de compras de grão" })],
    ["a phone", 320, () => screen.findByRole("list", { name: "Lista de compras de grão" })],
  ])("shows both prices of a purchase above its contract, never the average, on %s", async (_where, width, find) => {
    setViewportWidth(width);
    servePurchases((query) => (query.get("per_page") === "1" ? [] : [aPurchaseAboveContract()]));
    renderPage(<PurchasesPage />);
    const list = plain(await find());
    expect(list).toContain("300,00 sc a R$ 110,00 (preço do contrato)100,00 sc a R$ 120,00 (acima do contrato)");
    expect(list).toContain("R$ 45.000,00");
    expect(list).not.toContain("112,50");
  });

  it("leaves the line of the price out of a phone's card when the purchase has neither price nor value", async () => {
    setViewportWidth(390);
    servePurchases((query) => (query.get("per_page") === "1" ? [] : [pending, spot]));
    renderPage(<PurchasesPage />);

    const list = await screen.findByRole("list", { name: "Lista de compras de grão" });
    const [withoutPrice, priced] = within(list).getAllByRole("listitem");
    expect(withoutPrice).toHaveTextContent("Sem preço");
    expect(withoutPrice).not.toHaveTextContent("—");
    expect(plain(priced)).toContain("R$ 21.960,00");
  });

  it("points to the purchases without price and filters them over the whole period", async () => {
    const purchases = servePurchases((query) => (query.get("per_page") === "1" ? [] : [pending]), pendingCount(2));
    renderPage(<PurchasesPage />);
    expect(await screen.findByText("2 compras estão sem preço e ainda não geraram conta a pagar.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ver compras" }));
    await waitFor(() => expect(lastQuery(purchases).get("status")).toBe("pending"));
    expect(lastQuery(purchases).has("from")).toBe(false);
    await waitFor(() =>
      expect(screen.queryByText("2 compras estão sem preço e ainda não geraram conta a pagar.")).not.toBeInTheDocument(),
    );
  });

  it("opens with only the purchases of a contract and no period", async () => {
    const purchases = servePurchases((query) => (query.get("per_page") === "1" ? [] : [aPurchase({ contract_partner_name: "Ana" })]));
    renderPage(<PurchasesPage />, { searchParams: `?contrato=${CONTRACT_ID}` });
    const chip = await screen.findByRole("button", { name: "Só deste contrato: Ana (remover filtro)" });
    const list = purchases.queries.find((query) => query.get("contract_id") === CONTRACT_ID);
    expect(list?.has("from")).toBe(false);
    await userEvent.click(chip);
    await waitFor(() => expect(lastQuery(purchases).has("contract_id")).toBe(false));
    await waitFor(() => expect(screen.getByRole("button", { name: /^Mais filtros/ })).toHaveFocus());
  });

  it("tells an empty period from a filter that finds nothing", async () => {
    servePurchases(() => []);
    const first = renderPage(<PurchasesPage />);
    expect(await screen.findByRole("heading", { name: "Nenhuma compra neste período" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Mudar o período" })).toBeInTheDocument();
    first.unmount();

    renderPage(<PurchasesPage />, { searchParams: "?situacao=canceled" });
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Nenhuma compra corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
      ),
    ).toBeInTheDocument();
  });

  it("offers each purchase the actions its situation allows", async () => {
    servePurchases((query) => (query.get("per_page") === "1" ? [] : [spot, pending]));
    serveBoardPrices(() => [aBoardPrice()]);
    renderPage(<PurchasesPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações da compra de João da Silva" }));
    let menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Ver compra",
      "Ver conta a pagar",
      "Ver movimento",
      "Estornar compra",
      "Ver histórico",
    ]);
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByRole("button", { name: "Ações da compra de Magno" }));
    menu = await screen.findByRole("menu");
    expect(within(menu).queryByRole("menuitem", { name: "Estornar compra" })).not.toBeInTheDocument();
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Definir preço" }));
    expect(await screen.findByRole("dialog", { name: "Definir o preço da compra de Soja" })).toBeInTheDocument();
  });

  it("hides what the member may not do", async () => {
    servePurchases((query) => (query.get("per_page") === "1" ? [] : [pending]));
    renderPage(<PurchasesPage />, { membership: restrictedTo("purchase:read") });
    await userEvent.click(await screen.findByRole("button", { name: "Ações da compra de Magno" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Ver compra"]);
    expect(screen.queryByRole("link", { name: "Registrar compra" })).not.toBeInTheDocument();
  });

  it("shows the list error and the permission state", async () => {
    server.use(
      http.get("/purchases", ({ response }) =>
        response(500).json({ error: { code: "internal", message: "Erro interno. Tente novamente.", field: null } }),
      ),
    );
    const first = renderPage(<PurchasesPage />);
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    first.unmount();
    renderPage(<PurchasesPage />, { membership: restrictedTo("sale:read") });
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("opens a purchase by its link", async () => {
    servePurchases((query) => (query.get("per_page") === "1" ? [] : [aPurchase()]));
    renderPage(<PurchasesPage />);
    expect(await screen.findByRole("link", { name: "Produtor A" })).toHaveAttribute("href", `/comercial/compras/${PURCHASE_ID}`);
  });
});
