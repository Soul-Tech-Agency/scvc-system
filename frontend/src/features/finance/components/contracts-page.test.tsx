import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { CONTRACT_ID, SALE_CONTRACT_ID, WITHOUT_QUANTITY, aContract, aSaleContract, sacks } from "../test/factories";
import { lastQuery, renderPage, serveContract, serveContracts } from "../test/helpers";
import { ContractsPage } from "./contracts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const saleFixed = aSaleContract({
  id: "s1",
  pricing: "fixed",
  price_per_sack: 6_500,
  payment_modality: "term",
  payment_term_days: 30,
  covered: sacks(500),
  uncovered: sacks(9_500),
  margin_per_sack: 500,
  margin_total: 250_000,
  average_linked_price: 6_000,
});
const purchase = aContract({
  partner_name: "Produtor A",
  payment_modality: "on_delivery",
  payment_term_days: null,
  covered: sacks(500),
  uncovered: 0,
  margin_per_sack: 500,
  margin_total: null,
  margin_partial: true,
  delivered: sacks(100),
});
const saleToBeFixed = aSaleContract({
  partner_name: "Ana",
  delivered: sacks(200),
  covered: sacks(100),
  margin_per_sack: null,
});

function plain(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/ /g, " ");
}

function rowOf(name: string): HTMLElement {
  const link = screen.getByRole("link", { name });
  const row = link.closest("tr");
  if (!row) throw new Error(`No row for ${name}`);
  return row;
}

describe("ContractsPage", () => {
  it("lists the open contracts with delivery, coverage, and margin", async () => {
    const contracts = serveContracts(() => [saleFixed, purchase, saleToBeFixed]);
    renderPage(<ContractsPage />);

    await screen.findByRole("table", { name: "Lista de contratos de compra e venda" });
    expect(lastQuery(contracts).get("status")).toBe("open");
    expect(screen.getByText("3 contratos")).toBeInTheDocument();
    expect(screen.getByRole("columnheader", { name: "Margem bruta" })).toBeInTheDocument();
    expect(screen.getByText("Margem bruta: Diferença entre o preço de venda e o preço médio de compra. Não desconta frete, secagem, impostos, comissões nem o custo do prazo de pagamento.")).toBeInTheDocument();

    const sale = rowOf("Empresa B");
    expect(within(sale).getByRole("link", { name: "Empresa B" })).toHaveAttribute("href", "/comercial/contratos/s1");
    expect(plain(sale)).toContain("Venda");
    expect(plain(sale)).toContain("Soja · Soja 2025/26");
    expect(plain(sale)).toContain("R$ 65,00 / sc");
    expect(plain(sale)).toContain("A prazo · 30 dias");
    expect(plain(sale)).toContain("0,00 de 10.000,00 sc");
    expect(plain(sale)).toContain("500,00 de 10.000,00 sc · 5%");
    expect(plain(sale)).toContain("R$ 5,00 / sc");
    expect(plain(sale)).toContain("R$ 2.500,00 no total");
    expect(plain(sale)).toContain("Aberto");

    const bought = rowOf("Produtor A");
    expect(plain(bought)).toContain("Com destino · 500,00 sc");
    expect(plain(bought)).toContain("Sobre rodas");
    expect(within(bought).getAllByText("Parcial")[0]).toHaveAttribute("title", "A margem usa só a parte que já tem preço.");
    expect(within(bought).getAllByText("Valor muito grande").length).toBeGreaterThan(0);

    const toFix = rowOf("Ana");
    expect(within(toFix).getAllByText("A fixar").length).toBeGreaterThan(0);
    expect(plain(toFix)).toContain("Por fixação · 10 dias");
    expect(plain(toFix)).toContain("Fixado 0,00 sc");
    expect(within(toFix).getAllByText("Preço a fixar").length).toBeGreaterThan(0);
  });

  it("names the margin in the cell it shares with the coverage below 1280 px (#105)", async () => {
    serveContracts(() => [saleFixed]);
    renderPage(<ContractsPage />);
    await screen.findByRole("table", { name: "Lista de contratos de compra e venda" });

    const shared = within(rowOf("Empresa B")).getByText("Margem bruta").parentElement;
    expect(shared).toHaveClass("xl:hidden");
    expect(plain(shared)).toContain("R$ 5,00 / sc");
  });

  it("lists a contract without a quantity with what was delivered and no total", async () => {
    serveContracts(() => [{ ...saleToBeFixed, ...WITHOUT_QUANTITY }, purchase]);
    renderPage(<ContractsPage />);
    await screen.findByRole("table", { name: "Lista de contratos de compra e venda" });

    const row = rowOf("Ana");
    expect(plain(row)).toContain("200,00 sc");
    expect(plain(row)).not.toContain("de —");
    expect(plain(rowOf("Produtor A"))).toContain("100,00 de 500,00 sc");
  });

  it("filters by situation, kind and payment, and clears back to the open ones", async () => {
    const contracts = serveContracts(() => [saleFixed]);
    renderPage(<ContractsPage />, { searchParams: "?situacao=todos&tipo=sale&pagamento=term" });
    await screen.findByRole("table");
    const query = lastQuery(contracts);
    expect(query.has("status")).toBe(false);
    expect(query.get("kind")).toBe("sale");
    expect(query.get("payment_modality")).toBe("term");
    expect(screen.getByRole("combobox", { name: "Situação: Todos" })).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Limpar filtros" }));
    await waitFor(() => expect(lastQuery(contracts).get("status")).toBe("open"));
    expect(lastQuery(contracts).has("kind")).toBe(false);
  });

  it("tells apart no contract at all, no open contract, and a filter that finds nothing", async () => {
    serveContracts(() => [], (query) => (query.has("status") ? 0 : 0));
    const { unmount } = renderPage(<ContractsPage />);
    expect(await screen.findByRole("heading", { name: "Nenhum contrato cadastrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar contrato" })).toHaveAttribute("href", "/comercial/contratos/novo");
    unmount();

    serveContracts(() => [], (query) => (query.has("status") ? 0 : 4));
    const second = renderPage(<ContractsPage />);
    expect(await screen.findByRole("heading", { name: "Nenhum contrato aberto" })).toBeInTheDocument();
    expect(screen.getByText("Os contratos encerrados aparecem em “Situação: Todos”.")).toBeInTheDocument();
    second.unmount();

    serveContracts(() => []);
    renderPage(<ContractsPage />, { searchParams: "?tipo=sale" });
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
  });

  it("offers each contract the actions its kind allows", async () => {
    serveContracts(() => [purchase, saleToBeFixed]);
    renderPage(<ContractsPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações do contrato com Produtor A" }));
    let menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Registrar compra neste contrato" })).toHaveAttribute(
      "href",
      `/comercial/compras/nova?contrato=${CONTRACT_ID}`,
    );
    expect(within(menu).getByRole("menuitem", { name: "Ligar a contrato de venda" })).toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "Editar" })).toHaveAttribute(
      "href",
      `/comercial/contratos/${CONTRACT_ID}/editar`,
    );
    expect(within(menu).getByRole("menuitem", { name: "Remover" })).not.toHaveAttribute("aria-disabled");
    expect(within(menu).queryByRole("menuitem", { name: "Registrar fixação" })).not.toBeInTheDocument();
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByRole("button", { name: "Ações do contrato com Ana" }));
    menu = await screen.findByRole("menu");
    await userEvent.click(within(menu).getByRole("menuitem", { name: "Registrar fixação" }));
    const dialog = await screen.findByRole("dialog", { name: "Registrar fixação" });
    expect(dialog).toHaveAccessibleDescription(expect.stringContaining("Contrato de venda com Ana · Soja 2025/26"));
  });

  it("does not offer to edit a closed contract", async () => {
    serveContracts(() => [aContract({ status: "closed", partner_name: "Produtor Encerrado" })]);
    renderPage(<ContractsPage />, { searchParams: "?situacao=todos" });
    await userEvent.click(await screen.findByRole("button", { name: "Ações do contrato com Produtor Encerrado" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Ver contrato" })).toBeInTheDocument();
    expect(within(menu).queryByRole("menuitem", { name: "Editar" })).not.toBeInTheDocument();
    expect(within(menu).queryByRole("menuitem", { name: "Encerrar contrato" })).not.toBeInTheDocument();
  });

  it("hides what the member may not do", async () => {
    serveContracts(() => [purchase]);
    renderPage(<ContractsPage />, { membership: restrictedTo("contract:read") });
    await userEvent.click(await screen.findByRole("button", { name: "Ações do contrato com Produtor A" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Ver contrato"]);
    expect(screen.queryByRole("link", { name: "Novo contrato" })).not.toBeInTheDocument();
  });

  it("closes a contract, with what is missing read again, and focuses the heading", async () => {
    const success = vi.spyOn(notify, "success");
    serveContracts(() => [saleFixed]);
    serveContract(() => ({ ...saleFixed, delivered: sacks(2_000), missing: sacks(8_000) }));
    const closed: string[] = [];
    server.use(
      http.post("/contracts/{id}/close", ({ params, response }) => {
        closed.push(String(params.id));
        return response(200).json({ data: { ...saleFixed, status: "closed" } });
      }),
    );
    renderPage(<ContractsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações do contrato com Empresa B" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Encerrar contrato" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Encerrar o contrato de venda com Empresa B?" });
    await waitFor(() => expect(dialog).toHaveTextContent("Faltaram 8.000,00 sc."));
    await userEvent.click(within(dialog).getByRole("button", { name: "Encerrar contrato" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Contrato encerrado."));
    expect(closed).toEqual(["s1"]);
    await waitFor(() => expect(screen.getByRole("heading", { level: 1, name: "Contratos" })).toHaveFocus());
  });

  it("says what to undo first when the server refuses a removal the list saw nothing against", async () => {
    serveContracts(() => [aContract({ id: SALE_CONTRACT_ID, partner_name: "Cerealista Sul" })]);
    server.use(
      http.delete("/contracts/{id}", ({ response }) =>
        response(422).json(
          errorBody("contract_in_use", "O contrato já tem compras, vendas ou fixações e não pode ser removido."),
        ),
      ),
    );
    renderPage(<ContractsPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Ações do contrato com Cerealista Sul" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o contrato de compra com Cerealista Sul?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Digitado duas vezes.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
    const steps = await screen.findByRole("alertdialog", { name: "Ainda não dá para remover" });
    expect(steps).toHaveTextContent("O contrato já tem compras, vendas ou fixações e não pode ser removido.");
    expect(within(steps).getAllByRole("listitem").map((step) => step.textContent)).toEqual([
      "Estorne as baixas (pagamentos e recebimentos) das contas deste contrato e das cargas dele.",
    ]);
    expect(steps).toHaveTextContent(
      "Uma carga dividida e já desfeita ainda conta enquanto o pagamento da parte dela existir.",
    );
  });

  it("shows the forbidden state without contract:read", () => {
    renderPage(<ContractsPage />, { membership: restrictedTo("board_price:read") });
    expect(screen.getByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });
});
