import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { openTotals, aFigure, aSide, aTotalsGroup, aTotalsProduct, serveContractsTotals } from "../test/contracts-totals";
import { renderPage } from "../test/helpers";
import { ContractsTotalsCard } from "./contracts-totals-card";
import { ContractsTotalsPanel } from "./contracts-totals-panel";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const SACK = 60_000;
const group = (product = aTotalsProduct()) => aTotalsGroup({ products: [product] });

describe("ContractsTotalsPanel (QA boundaries)", () => {
  it("AC-8(a): Tipo = Venda draws only the Venda row, no Compra row, no Situação row, and the kind note", async () => {
    const product = aTotalsProduct({
      open: { sale: aSide(aFigure(4500, 490_800_00, 400), aFigure(3000, 310_800_00, 400)), purchase: null },
      closed: { sale: aFigure(0, 0), purchase: null },
      situation: null,
      situation_unavailable: "kind_filter",
    });
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [group(product)] }));
    renderPage(<ContractsTotalsPanel params={{ kind: "sale" }} />);
    await openTotals();

    const grid = within(await screen.findByRole("table", { name: /Totais de Soja/ }));
    expect(grid.getByRole("rowheader", { name: "Venda" })).toBeInTheDocument();
    expect(grid.queryByRole("rowheader", { name: "Compra" })).not.toBeInTheDocument();
    expect(grid.queryByRole("rowheader", { name: "Situação" })).not.toBeInTheDocument();
    expect(screen.getByText("Situação indisponível com o filtro de tipo")).toBeInTheDocument();
    expect(screen.queryByText("Compra", { selector: "li span" })).not.toBeInTheDocument();
  });

  it("null is not drawn, zero is drawn: a present purchase side with zeros keeps its row and '0,00 sc'", async () => {
    const product = aTotalsProduct({
      open: { sale: aSide(aFigure(1000, 100_000_00), aFigure(1000, 100_000_00)), purchase: aSide(aFigure(0, 0)) },
      closed: { sale: null, purchase: null },
      situation: {
        contracted: { direction: "sale_over", difference: 1000 * SACK },
        to_move: { direction: "sale_over", difference: 1000 * SACK },
      },
      has_closed: false,
    });
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [group(product)] }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    await openTotals();

    const grid = within(await screen.findByRole("table", { name: /Totais de Soja/ }));
    const purchase = grid.getByRole("rowheader", { name: "Compra" }).closest("tr");
    expect(purchase).not.toBeNull();
    expect((purchase as HTMLElement).textContent).toMatch(/0,00\s*sc/);
    expect(within(purchase as HTMLElement).getAllByText("R$ 0,00").length).toBe(2);
    expect(screen.queryByText("Encerrados")).not.toBeInTheDocument();
  });

  it("Situação: Todos does not print the 'sections' line even when has_closed is true", async () => {
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [group()] }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    await openTotals();

    await screen.findByRole("table", { name: /Totais de Soja/ });
    expect(screen.queryByText(/Os contratos encerrados aparecem/)).not.toBeInTheDocument();
    expect(screen.getByText("Encerrados")).toBeInTheDocument();
  });

  it("Situação: Abertos hides the Encerrados lines when the server sends closed as null", async () => {
    const product = aTotalsProduct({ closed: { sale: null, purchase: null }, has_closed: true });
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [group(product)] }));
    renderPage(<ContractsTotalsPanel params={{ status: "open" }} />);
    await openTotals();

    await screen.findByRole("table", { name: /Totais de Soja/ });
    expect(screen.queryByText("Encerrados")).not.toBeInTheDocument();
    expect(screen.getByText(/Os contratos encerrados aparecem/)).toBeInTheDocument();
  });

  it("AC-3/AC-4: every direction has its sentence and the balanced cases carry no figure", async () => {
    const product = aTotalsProduct({
      situation: {
        contracted: { direction: "purchase_over", difference: 250 * SACK },
        to_move: { direction: "balanced", difference: 0 },
      },
    });
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [group(product)] }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    await openTotals();

    const grid = within(await screen.findByRole("table", { name: /Totais de Soja/ }));
    expect(grid.getByText("Mais compra do que venda")).toBeInTheDocument();
    expect(grid.getByText("250,00 sc")).toBeInTheDocument();
    expect(grid.getByText("Equilibrado")).toBeInTheDocument();
    expect(grid.queryByText(/sem venda|faltam/)).not.toBeInTheDocument();
  });

  it("AC-3: balanced on the contracted base reads 'Compra e venda equilibradas'", async () => {
    const product = aTotalsProduct({
      situation: {
        contracted: { direction: "balanced", difference: 0 },
        to_move: { direction: "purchase_over", difference: 700 * SACK },
      },
    });
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [group(product)] }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    await openTotals();

    const grid = within(await screen.findByRole("table", { name: /Totais de Soja/ }));
    expect(grid.getByText("Compra e venda equilibradas")).toBeInTheDocument();
    expect(grid.getByText("700,00 sc sem venda")).toBeInTheDocument();
  });

  it("never draws an R$ difference or an R$ verdict", async () => {
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [group()] }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    await openTotals();

    const grid = within(await screen.findByRole("table", { name: /Totais de Soja/ }));
    expect(grid.getAllByText("Só em sacas")).toHaveLength(1);
    expect(screen.queryByText(/diferença/i)).not.toBeInTheDocument();
  });

  it("a fully priced figure carries no 'parcial' and no 'sem preço'", async () => {
    const product = aTotalsProduct({
      open: {
        sale: aSide(aFigure(100, 12_000_00), aFigure(100, 12_000_00)),
        purchase: aSide(aFigure(100, 11_500_00), aFigure(100, 11_500_00)),
      },
      closed: { sale: null, purchase: null },
      has_closed: false,
    });
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [group(product)] }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    await openTotals();

    await screen.findByRole("table", { name: /Totais de Soja/ });
    expect(screen.queryByText(/parcial/)).not.toBeInTheDocument();
    expect(screen.queryByText(/sem preço/)).not.toBeInTheDocument();
  });

  it("AC-7: two products of one safra stay in separate blocks with their own situation", async () => {
    const milho = aTotalsProduct({
      product_id: "00000000-0000-4000-8000-0000000000a2",
      product_name: "Milho",
      situation: {
        contracted: { direction: "purchase_over", difference: 10 * SACK },
        to_move: { direction: "purchase_over", difference: 10 * SACK },
      },
    });
    serveContractsTotals(() => ({
      company_kind: "grain_merchant",
      groups: [aTotalsGroup({ products: [aTotalsProduct(), milho] })],
    }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    await openTotals();

    const soja = await screen.findByRole("region", { name: "Soja, Soja 2025/26" });
    const corn = screen.getByRole("region", { name: "Milho, Soja 2025/26" });
    expect(within(soja).getAllByText("Mais venda do que compra").length).toBeGreaterThan(0);
    expect(within(corn).getAllByText("Mais compra do que venda").length).toBeGreaterThan(0);
  });

  it("retry reloads only the totals and the block recovers on success", async () => {
    let calls = 0;
    server.use(
      http.get("/finance/reports/contracts-totals", ({ response }) => {
        calls += 1;
        if (calls === 1) {
          return response(500).json({ error: { code: "internal", message: "Falhou.", field: null } });
        }
        return response(200).json({ company_kind: "grain_merchant", groups: [aTotalsGroup()] });
      }),
    );
    renderPage(<ContractsTotalsPanel params={{}} />);

    expect(await screen.findByText("Não foi possível carregar os totais.")).toBeInTheDocument();
    const retry = await screen.findByRole("button", { name: "Tentar de novo" });
    await userEvent.click(retry);
    await openTotals();
    expect(await screen.findByRole("table", { name: /Totais de Soja/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Tentar de novo" })).not.toBeInTheDocument();
    expect(calls).toBe(2);
  });

  it("the collapsed safra opens from the keyboard (Enter) and exposes aria-expanded", async () => {
    const older = aTotalsGroup({
      harvest_id: "00000000-0000-4000-8000-0000000000b2",
      harvest_name: "Milho 2024/25",
      products: [aTotalsProduct({ product_name: "Milho" })],
    });
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup(), older] }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    await openTotals();

    const trigger = await screen.findByRole("button", { name: /Milho 2024\/25/ });
    expect(trigger).toHaveAttribute("aria-expanded", "false");
    trigger.focus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(trigger).toHaveAttribute("aria-expanded", "true"));
    expect(trigger).toHaveFocus();
  });
});

describe("ContractsTotalsCard (QA boundaries)", () => {
  it("shows only the first six products of the order the server sent and a link per row", async () => {
    const products = Array.from({ length: 8 }, (_, index) =>
      aTotalsProduct({ product_id: `00000000-0000-4000-8000-00000000010${index}`, product_name: `P${index}` }),
    );
    serveContractsTotals(() => ({
      company_kind: "grain_merchant",
      groups: [aTotalsGroup({ products })],
    }));
    renderPage(<ContractsTotalsCard />);

    const list = await screen.findByRole("list");
    expect(within(list).getAllByRole("listitem")).toHaveLength(6);
    expect(within(list).getAllByRole("link")).toHaveLength(6);
    expect(screen.getByText("Mostrando as 6 safras e produtos mais recentes.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver todos os contratos" })).toHaveAttribute("href", "/comercial/contratos");
  });

  it("exactly six rows prints no cut note", async () => {
    const products = Array.from({ length: 6 }, (_, index) =>
      aTotalsProduct({ product_id: `00000000-0000-4000-8000-00000000010${index}`, product_name: `P${index}` }),
    );
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup({ products })] }));
    renderPage(<ContractsTotalsCard />);

    await screen.findByRole("list");
    expect(screen.queryByText(/Mostrando as 6/)).not.toBeInTheDocument();
  });

  it("a product with open purchase only (sale zero) still appears; a safra left with no product disappears", async () => {
    const purchaseOnly = aTotalsProduct({
      product_name: "Milho",
      open: { sale: aSide(aFigure(0, 0)), purchase: aSide(aFigure(10, 1_000_00)) },
      situation: {
        contracted: { direction: "purchase_over", difference: 10 * SACK },
        to_move: { direction: "purchase_over", difference: 10 * SACK },
      },
    });
    const closedOnly = aTotalsGroup({
      harvest_id: "00000000-0000-4000-8000-0000000000b9",
      harvest_name: "Trigo 2023",
      products: [aTotalsProduct({ product_name: "Trigo", open: { sale: aSide(aFigure(0, 0)), purchase: aSide(aFigure(0, 0)) } })],
    });
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [group(purchaseOnly), closedOnly] }));
    renderPage(<ContractsTotalsCard />);

    expect(await screen.findByText("Milho · Soja 2025/26")).toBeInTheDocument();
    expect(screen.queryByText(/Trigo/)).not.toBeInTheDocument();
    expect(screen.getByText("10,00 sc sem venda")).toBeInTheDocument();
  });

  it("never prints R$ or 'parcial'", async () => {
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup()] }));
    renderPage(<ContractsTotalsCard />);

    await screen.findByRole("list");
    expect(screen.queryByText(/R\$|parcial/)).not.toBeInTheDocument();
  });

  it("retry brings the rows back", async () => {
    let calls = 0;
    server.use(
      http.get("/finance/reports/contracts-totals", ({ response }) => {
        calls += 1;
        if (calls === 1) return response(500).json({ error: { code: "internal", message: "Falhou.", field: null } });
        return response(200).json({ company_kind: "grain_merchant", groups: [aTotalsGroup()] });
      }),
    );
    renderPage(<ContractsTotalsCard />);

    await userEvent.click(await screen.findByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("list")).toBeInTheDocument();
  });
});
