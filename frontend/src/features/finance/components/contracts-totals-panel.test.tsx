import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { aCompany } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";

import { lastQuery, renderPage } from "../test/helpers";
import { openTotals, aFigure, aSide, aTotalsGroup, aTotalsProduct, serveContractsTotals } from "../test/contracts-totals";
import { ContractsTotalsPanel } from "./contracts-totals-panel";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

function table() {
  return screen.findByRole("table", { name: "Totais de Soja na safra Soja 2025/26: venda, compra e situação" });
}

describe("ContractsTotalsPanel", () => {
  it("draws the spec example: sacks, R$ side by side, partial marks and the two situations", async () => {
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup()] }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    await openTotals();

    const grid = within(await table());
    expect(grid.getByRole("columnheader", { name: "Contratado" })).toBeInTheDocument();
    expect(grid.getByRole("rowheader", { name: "Venda" })).toBeInTheDocument();
    expect(grid.getByRole("rowheader", { name: "Compra" })).toBeInTheDocument();
    const sale = grid.getByRole("row", { name: /^Venda/ });
    expect(sale).toHaveTextContent("4.500,00 sc");
    expect(sale).toHaveTextContent("3.000,00 sc");
    expect(sale).toHaveTextContent("R$ 490.800,00");
    expect(sale).toHaveTextContent("R$ 310.800,00");
    expect(sale).toHaveTextContent("400,00 sc sem preço");
    const purchase = grid.getByRole("row", { name: /^Compra/ });
    expect(purchase).toHaveTextContent("R$ 172.500,00");
    expect(purchase).toHaveTextContent("2.000,00 sc sem preço");
    const situation = grid.getByRole("row", { name: /^Situação/ });
    expect(situation).toHaveTextContent("Mais venda do que compra");
    expect(situation).toHaveTextContent("1.000,00 sc");
    expect(situation).toHaveTextContent("faltam 500,00 sc");
    expect(situation).toHaveTextContent("Só em sacas");
    expect(situation).not.toHaveTextContent("R$");
    expect(screen.getByText(/R\$ parcial: conta só as sacas/)).toBeInTheDocument();
    expect(screen.getByText(/Os valores são brutos/)).toBeInTheDocument();
  });

  it("shows the closed lines, with a zero written out", async () => {
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup()] }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    await openTotals();

    await table();
    expect(screen.getByText("Encerrados")).toBeInTheDocument();
    expect(screen.getByText("Não entram na situação.")).toBeInTheDocument();
    expect(screen.getByText(/Venda/, { selector: "li span" })).toBeInTheDocument();
    expect(screen.getAllByText("R$ 0,00").length).toBeGreaterThan(0);
    expect(screen.getByText("R$ 91.200,00")).toBeInTheDocument();
  });

  it("draws no situation row and the kind note when the server answers kind_filter", async () => {
    const product = aTotalsProduct({
      open: { sale: aSide(aFigure(100)), purchase: null },
      closed: { sale: null, purchase: null },
      situation: null,
      situation_unavailable: "kind_filter",
      has_closed: false,
    });
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup({ products: [product] })] }));
    renderPage(<ContractsTotalsPanel params={{ kind: "sale" }} />);
    await openTotals();

    const grid = within(await table());
    expect(grid.queryByRole("rowheader", { name: "Situação" })).not.toBeInTheDocument();
    expect(grid.queryByRole("rowheader", { name: "Compra" })).not.toBeInTheDocument();
    expect(screen.getByText("Situação indisponível com o filtro de tipo")).toBeInTheDocument();
    expect(screen.queryByText("Encerrados")).not.toBeInTheDocument();
  });

  it("draws only the closed lines and the closed-only note for Situação: Encerrados", async () => {
    const product = aTotalsProduct({
      open: { sale: null, purchase: null },
      situation: null,
      situation_unavailable: "closed_only",
    });
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup({ products: [product] })] }));
    renderPage(<ContractsTotalsPanel params={{ status: "closed" }} />);
    await openTotals();

    expect(await screen.findByText("Situação indisponível: o filtro mostra só contratos encerrados.")).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(screen.getByText("Encerrados")).toBeInTheDocument();
  });

  it("with Abertos, says closed contracts exist only when has_closed, and writes zeros as 'Nenhum contrato aberto'", async () => {
    const product = aTotalsProduct({
      open: { sale: aSide(aFigure(0, 0)), purchase: aSide(aFigure(0, 0)) },
      closed: { sale: null, purchase: null },
      situation: { contracted: { direction: "balanced", difference: 0 }, to_move: { direction: "balanced", difference: 0 } },
      has_closed: true,
    });
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup({ products: [product] })] }));
    renderPage(<ContractsTotalsPanel params={{ status: "open" }} />);
    await openTotals();

    expect(await screen.findByText("Nenhum contrato aberto.")).toBeInTheDocument();
    expect(
      screen.getByText("Os contratos encerrados aparecem em «Situação: Todos» ou «Situação: Encerrados»."),
    ).toBeInTheDocument();
  });

  it("names a closed safra's product with only closed contracts as 'Nenhum contrato aberto' on Abertos", async () => {
    const milho = aTotalsProduct({
      product_id: "00000000-0000-4000-8000-0000000000c2",
      product_name: "Milho",
      open: { sale: aSide(aFigure(0, 0)), purchase: aSide(aFigure(0, 0)) },
      closed: { sale: null, purchase: null },
      situation: { contracted: { direction: "balanced", difference: 0 }, to_move: { direction: "balanced", difference: 0 } },
      has_closed: true,
    });
    serveContractsTotals(() => ({
      company_kind: "grain_merchant",
      groups: [aTotalsGroup(), aTotalsGroup({ harvest_id: "00000000-0000-4000-8000-0000000000b2", harvest_name: "Milho 2024/25", products: [milho] })],
    }));
    renderPage(<ContractsTotalsPanel params={{ status: "open" }} />);
    await openTotals();

    const line = await screen.findByText(/^Milho: /);
    expect(line).toHaveTextContent(/^Milho: Nenhum contrato aberto$/);
  });

  it("does not mention closed contracts with Abertos when has_closed is false", async () => {
    const product = aTotalsProduct({ closed: { sale: null, purchase: null }, has_closed: false });
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup({ products: [product] })] }));
    renderPage(<ContractsTotalsPanel params={{ status: "open" }} />);
    await openTotals();

    await table();
    expect(screen.queryByText(/Os contratos encerrados aparecem/)).not.toBeInTheDocument();
  });

  it("draws the sale side only on a farm, with the farm wording and no situation", async () => {
    const product = aTotalsProduct({
      open: { sale: aSide(aFigure(4500, 490_800_00, 400), aFigure(3000, 310_800_00, 400)), purchase: null },
      closed: { sale: aFigure(0, 0), purchase: null },
      situation: null,
      situation_unavailable: "farm",
    });
    serveContractsTotals(() => ({ company_kind: "farm", groups: [aTotalsGroup({ products: [product] })] }));
    renderPage(<ContractsTotalsPanel params={{ kind: "sale" }} />, { company: aCompany({ kind: "farm" }) });
    await openTotals();

    const grid = within(await table());
    expect(grid.getByRole("rowheader", { name: "Contratos de venda" })).toBeInTheDocument();
    expect(grid.getByRole("columnheader", { name: "A entregar nas vendas" })).toBeInTheDocument();
    expect(grid.queryByRole("rowheader", { name: "Compra" })).not.toBeInTheDocument();
    expect(grid.queryByRole("rowheader", { name: "Situação" })).not.toBeInTheDocument();
    expect(screen.queryByText(/Situação indisponível/)).not.toBeInTheDocument();
    expect(screen.queryByText(/Compra/)).not.toBeInTheDocument();
    expect(screen.getByText("Soma dos contratos de venda do filtro. A posição da safra mostra o que falta vender.")).toBeInTheDocument();
  });

  it("says 'Valor muito grande' for a value the server could not fit", async () => {
    const product = aTotalsProduct({
      open: { sale: aSide(aFigure(10, null)), purchase: aSide(aFigure(10)) },
    });
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup({ products: [product] })] }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    await openTotals();

    await table();
    expect(screen.getAllByText("Valor muito grande").length).toBeGreaterThan(0);
  });

  it("opens only the newest safra and keeps one summary line for the others", async () => {
    const older = aTotalsGroup({
      harvest_id: "00000000-0000-4000-8000-0000000000b2",
      harvest_name: "Milho 2024/25",
      products: [
        aTotalsProduct({
          product_name: "Milho",
          open: { sale: aSide(aFigure(100)), purchase: aSide(aFigure(300)) },
          situation: {
            contracted: { direction: "purchase_over", difference: 200 * SACK },
            to_move: { direction: "purchase_over", difference: 200 * SACK },
          },
        }),
      ],
    });
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup(), older] }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    await openTotals();

    await table();
    expect(screen.getByRole("heading", { level: 3, name: /^Soja 2025\/26/ })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 3, name: /^Milho 2024\/25/ })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 4, name: "Soja" })).toBeInTheDocument();
    expect(screen.getAllByRole("table")).toHaveLength(1);
    expect(
      screen.getByText("Milho: Venda 100,00 sc · Compra 300,00 sc · Mais compra do que venda"),
    ).toBeInTheDocument();
  });

  it("says there is no contract, never an error, for an empty answer", async () => {
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [] }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    await openTotals();

    expect(await screen.findByText("Nenhum contrato")).toBeInTheDocument();
    expect(screen.getByText("Venda 0,00 sc · Compra 0,00 sc")).toBeInTheDocument();
  });

  it("writes the empty answer for a farm, for closed-only, and for one kind", async () => {
    serveContractsTotals(() => ({ company_kind: "farm", groups: [] }));
    renderPage(<ContractsTotalsPanel params={{ status: "closed", kind: "sale" }} />, { company: aCompany({ kind: "farm" }) });
    await openTotals();

    expect(await screen.findByText("Nenhum contrato encerrado")).toBeInTheDocument();
    expect(screen.getByText("Venda 0,00 sc")).toBeInTheDocument();
  });

  it("shows the zero table, not 'Nenhum contrato aberto', with Todos and only closed contracts", async () => {
    const product = aTotalsProduct({
      open: { sale: aSide(aFigure(0, 0)), purchase: aSide(aFigure(0, 0)) },
      situation: { contracted: { direction: "balanced", difference: 0 }, to_move: { direction: "balanced", difference: 0 } },
    });
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup({ products: [product] })] }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    await openTotals();

    await table();
    expect(screen.queryByText("Nenhum contrato aberto.")).not.toBeInTheDocument();
  });

  it("answers a 403 with the forbidden state", async () => {
    serveContractsTotals(() => ({ status: 403 }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    await openTotals();

    expect(await screen.findByText(/permiss/i)).toBeInTheDocument();
    expect(screen.queryByText("Não foi possível carregar os totais.")).not.toBeInTheDocument();
  });

  it("sends the filters it was given and offers a retry on error", async () => {
    const served = serveContractsTotals(() => ({ status: 500 }));
    renderPage(<ContractsTotalsPanel params={{ harvest_id: "h1", status: "open" }} />);
    await openTotals();

    expect(await screen.findByText("Não foi possível carregar os totais.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    expect(lastQuery(served).get("harvest_id")).toBe("h1");
    expect(lastQuery(served).get("status")).toBe("open");
    expect(lastQuery(served).get("page")).toBeNull();
  });
  it("names a removed safra and a removed product, with no position link and no empty name", async () => {
    serveContractsTotals(() => ({
      company_kind: "farm",
      groups: [aTotalsGroup({ harvest_name: "", products: [aTotalsProduct({ product_name: "" })] })],
    }));
    renderPage(<ContractsTotalsPanel params={{}} />, { company: aCompany({ kind: "farm" }) });
    await openTotals();

    expect(await screen.findByRole("heading", { level: 3, name: /Safra removida/ })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 4, name: "Produto removido" })).toBeInTheDocument();
    expect(
      screen.getByRole("table", { name: "Totais de Produto removido em uma safra removida: venda, compra e situação" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Produto removido, Safra removida" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver posição da safra" })).not.toBeInTheDocument();
  });

  it("keeps the name of a safra that exists when only its product was removed", async () => {
    serveContractsTotals(() => ({
      company_kind: "grain_merchant",
      groups: [aTotalsGroup({ products: [aTotalsProduct({ product_name: "  " })] })],
    }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    await openTotals();

    expect(await screen.findByRole("heading", { level: 4, name: "Produto removido" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 3, name: /Soja 2025\/26/ })).toBeInTheDocument();
  });
});

const SACK = 60_000;

describe("ContractsTotalsPanel: collapsed by default", () => {
  it("shows one summary line and opens with Ver totais, keeping the state", async () => {
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup()] }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    const trigger = await screen.findByRole("button", { name: "Ver totais dos contratos" });
    expect(trigger).toHaveAttribute("aria-expanded", "false");
    expect(await screen.findByTitle(/^Soja: Venda /)).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();

    await userEvent.click(trigger);
    expect(screen.getByRole("button", { name: "Ocultar totais dos contratos" })).toHaveFocus();
    expect(await screen.findByRole("table", { name: /Totais de Soja/ })).toBeInTheDocument();
  });

  it("describes the Ver totais button with the summary line", async () => {
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup()] }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    const trigger = await screen.findByRole("button", { name: "Ver totais dos contratos" });
    const summary = await screen.findByTitle(/^Soja: Venda /);
    expect(trigger).toHaveAttribute("aria-describedby", summary.id);
  });

  it("puts the product and the situation first on a phone so a clamped line keeps them", async () => {
    setViewportWidth(360);
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup()] }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    expect(await screen.findByTitle(/^Soja: Mais venda do que compra · Venda /)).toBeInTheDocument();
  });

  it("says Nenhum contrato aberto on Abertos when the only product has just closed contracts", async () => {
    const product = aTotalsProduct({
      open: { sale: aSide(aFigure(0, 0)), purchase: aSide(aFigure(0, 0)) },
      closed: { sale: null, purchase: null },
      situation: { contracted: { direction: "balanced", difference: 0 }, to_move: { direction: "balanced", difference: 0 } },
      has_closed: true,
    });
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup({ products: [product] })] }));
    renderPage(<ContractsTotalsPanel params={{ status: "open" }} />);
    const summary = await screen.findByTitle("Nenhum contrato aberto");
    expect(summary).toHaveTextContent(/^Nenhum contrato aberto$/);
    expect(screen.getByRole("button", { name: "Ver totais dos contratos" })).toHaveAttribute("aria-describedby", summary.id);
  });

  it.each([
    [{ status: "open" as const }, "Nenhum contrato · Venda 0,00 sc · Compra 0,00 sc"],
    [{ status: "closed" as const }, "Nenhum contrato encerrado · Venda 0,00 sc · Compra 0,00 sc"],
    [{ kind: "purchase" as const }, "Nenhum contrato · Compra 0,00 sc"],
  ])("writes the empty answer on the closed line as the open block does (%o)", async (params, line) => {
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [] }));
    renderPage(<ContractsTotalsPanel params={params} />);
    expect(await screen.findByTitle(line)).toBeInTheDocument();
  });

  it("writes a farm's empty purchase filter without a dangling separator", async () => {
    serveContractsTotals(() => ({ company_kind: "farm", groups: [] }));
    renderPage(<ContractsTotalsPanel params={{ kind: "purchase" }} />, { company: aCompany({ kind: "farm" }) });
    expect(await screen.findByTitle("Nenhum contrato")).toHaveTextContent(/^Nenhum contrato$/);
  });

  it("never adds two products: says how many products in how many safras", async () => {
    serveContractsTotals(() => ({
      company_kind: "grain_merchant",
      groups: [aTotalsGroup(), aTotalsGroup({ harvest_id: "00000000-0000-4000-8000-0000000000b2", harvest_name: "Milho 2024/25", products: [aTotalsProduct({ product_name: "Milho" })] })],
    }));
    renderPage(<ContractsTotalsPanel params={{}} />);
    expect(await screen.findByText("2 produtos em 2 safras")).toBeInTheDocument();
  });
});
