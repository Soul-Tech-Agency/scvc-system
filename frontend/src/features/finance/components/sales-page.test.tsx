import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { setViewportWidth } from "@/test/match-media";
import { restrictedTo } from "@/test/render";

import { TICKET_ID, TITLE_ID, aSale, aTicket, sacks } from "../test/factories";
import { farmCompany, lastQuery, renderPage, serveSales, serveTickets } from "../test/helpers";
import { SalesPage } from "./sales-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

const unpriced = {
  quantity: sacks(400),
  price_per_sack: null,
  value: null,
  board_price: null,
  board_price_effective_at: null,
  board_price_id: null,
  fixation_id: null,
  fixation_fixed_on: null,
  fixation_receivable_id: null,
  fixation_receivable_amount: null,
  fixation_receivable_status: null,
};

const ticketSale = aSale({
  ticket_id: TICKET_ID,
  ticket_scale_code: "48213",
  title_id: TITLE_ID,
  contract_pricing: "fixed",
});
const noBuyer = aSale({
  id: "01960000-0000-7000-8000-0000000002f2",
  status: "pending",
  buyer_id: null,
  buyer_name: null,
  sold_on: "2026-03-11",
  contract_id: null,
  contract_pricing: null,
  value: null,
  unpriced_quantity: sacks(450),
  items: [{ ...unpriced, quantity: sacks(450) }],
});
const partly = aSale({
  id: "01960000-0000-7000-8000-0000000002f3",
  status: "pending",
  buyer_name: "Cerealista Sul",
  quantity: sacks(1_000),
  unpriced_quantity: sacks(400),
  items: [aSale().items[0]!, unpriced],
});
const transfer = aSale({
  id: "01960000-0000-7000-8000-0000000002f4",
  buyer_name: "João da Silva",
  movement_kind: "transfer",
  contract_id: null,
  contract_pricing: null,
});

function pendingCount(count: number) {
  return (query: URLSearchParams, rows: unknown[]) =>
    query.get("status") === "pending" && query.get("per_page") === "1" ? count : rows.length;
}

describe("SalesPage", () => {
  it("lists the sales with the price, the value, and the origin", async () => {
    serveSales((query) => (query.get("per_page") === "1" ? [] : [ticketSale, noBuyer, partly, transfer]), pendingCount(4));
    renderPage(<SalesPage />);

    const table = await screen.findByRole("table", { name: "Lista de vendas" });
    expect(within(table).getByRole("link", { name: "Sem comprador" })).toHaveAttribute("href", `/comercial/vendas/${noBuyer.id}`);
    expect(within(table).getAllByRole("link", { name: "Ticket 48213" })[0]).toHaveAttribute("href", `/balanca/tickets/${TICKET_ID}`);
    expect(within(table).getAllByText("Transferência").length).toBeGreaterThan(0);
    expect(within(table).getAllByText("Saída manual").length).toBeGreaterThan(0);
    expect(within(table).getByText("Por fixação")).toBeInTheDocument();
    expect(within(table).getAllByText((_, element) => element?.textContent?.replace(/ /g, " ") === "400,00 sc sem preço").length).toBeGreaterThan(0);
    expect(screen.getByText("4 vendas estão pendentes e ainda não geraram conta a receber.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Registrar/ })).not.toBeInTheDocument();
    expect(screen.getByText("4 vendas")).toBeInTheDocument();
  });

  it("leaves the line of the price out of a phone's card when the sale has neither price nor value", async () => {
    setViewportWidth(390);
    serveSales((query) => (query.get("per_page") === "1" ? [] : [noBuyer, ticketSale]));
    renderPage(<SalesPage />);

    const list = await screen.findByRole("list", { name: "Lista de vendas" });
    const [withoutPrice, priced] = within(list).getAllByRole("listitem");
    expect(withoutPrice).toHaveTextContent("Sem comprador");
    expect(withoutPrice).not.toHaveTextContent("—");
    expect(plain(priced)).toContain("R$ 78.000,00");
  });

  it.each([
    ["a transfer", transfer],
    ["a canceled sale without a contract", aSale({ status: "canceled", contract_id: null, contract_pricing: null })],
  ])("leaves the line of the contract out of a phone's card of %s", async (_which, sale) => {
    setViewportWidth(390);
    serveSales((query) => (query.get("per_page") === "1" ? [] : [sale]));
    renderPage(<SalesPage />);

    const list = await screen.findByRole("list", { name: "Lista de vendas" });
    const card = within(list).getByRole("listitem");
    expect(card).toHaveTextContent(sale.buyer_name!);
    expect(card).not.toHaveTextContent("—");
  });

  it("draws the dash of a sale that takes no contract only in the table's own column", async () => {
    serveSales((query) => (query.get("per_page") === "1" ? [] : [transfer]));
    renderPage(<SalesPage />);

    const table = await screen.findByRole("table", { name: "Lista de vendas" });
    expect(within(table).getAllByRole("columnheader")[5]).toHaveTextContent("Contrato");
    const cells = within(within(table).getAllByRole("row")[1]!).getAllByRole("cell");
    expect(cells[0]).toHaveTextContent("João da Silva");
    expect(cells[0]).not.toHaveTextContent("—");
    expect(cells[5]).toHaveTextContent("—");
  });

  it("opens with only the sales of a ticket and no period, and shows pendings as good news", async () => {
    serveTickets([aTicket()]);
    const sales = serveSales(() => []);
    const first = renderPage(<SalesPage />, { searchParams: `?ticket=${TICKET_ID}` });
    expect(await screen.findByRole("button", { name: "Só deste ticket: 48213 (remover filtro)" })).toBeInTheDocument();
    const listed = sales.queries.find((query) => query.get("ticket_id") === TICKET_ID);
    expect(listed?.has("from")).toBe(false);
    first.unmount();

    renderPage(<SalesPage />, { searchParams: "?situacao=pending&periodo=todos" });
    expect(await screen.findByText("Nenhuma venda está pendente no período e nos filtros escolhidos.")).toBeInTheDocument();
    expect(lastQuery(sales).get("status")).toBe("pending");
  });

  it("looks for the pending ones in every period", async () => {
    serveSales(() => []);
    renderPage(<SalesPage />);
    await userEvent.click(await screen.findByRole("combobox", { name: "Situação: Todas" }));
    await userEvent.click(await screen.findByRole("option", { name: "Pendentes" }));
    expect(await screen.findByText("Nenhuma venda está pendente no período e nos filtros escolhidos.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Período: Todo o período" })).toBeInTheDocument();
  });

  it("offers the empty period a way to register an exit", async () => {
    serveSales(() => []);
    renderPage(<SalesPage />);
    expect(await screen.findByRole("heading", { name: "Nenhuma venda neste período" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Registrar saída" })).toHaveAttribute("href", "/estoque/movimentos/novo?tipo=exit");
  });

  it("speaks of the scale only where there is one", async () => {
    serveSales(() => []);
    const { unmount } = renderPage(<SalesPage />, { company: farmCompany });
    expect(await screen.findByText(/^As vendas nascem sozinhas/)).not.toHaveTextContent("balança");
    unmount();

    renderPage(<SalesPage />);
    expect(await screen.findByText(/^As vendas nascem sozinhas/)).toHaveTextContent("um ticket de saída da balança");
  });

  it("offers each sale the actions its situation allows", async () => {
    serveSales((query) => (query.get("per_page") === "1" ? [] : [noBuyer, transfer, partly]));
    renderPage(<SalesPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações da venda de 11/03/2026 para Sem comprador" }));
    let menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Ver venda",
      "Definir comprador e preço",
      "Ver movimento",
      "Ver histórico",
      "Cancelar venda",
    ]);
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Cancelar venda" }));
    expect(await screen.findByRole("dialog", { name: "Cancelar esta venda?" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));

    await userEvent.click(screen.getByRole("button", { name: "Ações da venda de 12/03/2026 para João da Silva" }));
    menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Estornar venda" })).toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "Ver conta a receber" })).toHaveAttribute(
      "href",
      `/comercial/vendas/${transfer.id}`,
    );
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByRole("button", { name: "Ações da venda de 12/03/2026 para Cerealista Sul" }));
    menu = await screen.findByRole("menu");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Definir comprador e preço" }));
    expect(await screen.findByRole("dialog", { name: "Definir o comprador e o preço" })).toBeInTheDocument();
  });

  it("points the sale of a grain-debt charge to the debts' history instead of offering the estorno", async () => {
    serveSales((query) => (query.get("per_page") === "1" ? [] : [{ ...transfer, grain_debt_charge: true }]));
    renderPage(<SalesPage />);
    await userEvent.click(await screen.findByRole("button", { name: /^Ações da venda de/ }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).queryByRole("menuitem", { name: "Estornar venda" })).not.toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "Ver o histórico das dívidas" })).toHaveAttribute(
      "href",
      "/estoque/dividas-de-grao?aba=historico",
    );
  });

  it("shows only what the member may do", async () => {
    serveSales((query) => (query.get("per_page") === "1" ? [] : [noBuyer]));
    renderPage(<SalesPage />, { membership: restrictedTo("sale:read") });
    await userEvent.click(await screen.findByRole("button", { name: /^Ações da venda de/ }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Ver venda"]);
    await userEvent.keyboard("{Escape}");
    expect(plain(screen.getByRole("heading", { level: 1 }))).toBe("Vendas");
    expect(screen.getByRole("link", { name: "Retiradas da companhia" })).toHaveAttribute(
      "href",
      "/comercial/vendas/retiradas",
    );
  });
});
