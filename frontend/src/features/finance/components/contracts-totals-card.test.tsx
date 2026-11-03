import { configure, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { aCompany } from "@/test/factories";

import { aFigure, aSide, aTotalsGroup, aTotalsProduct, serveContractsTotals } from "../test/contracts-totals";
import { lastQuery, renderPage } from "../test/helpers";
import { ContractsTotalsCard } from "./contracts-totals-card";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

describe("ContractsTotalsCard", () => {
  it("reads the open contracts and shows to deliver, to receive, the sentence and a filtered link", async () => {
    const served = serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup()] }));
    renderPage(<ContractsTotalsCard />);

    const row = (await screen.findByText("Soja · Soja 2025/26")).closest("li");
    if (!row) throw new Error("row missing");
    expect(lastQuery(served).get("status")).toBe("open");
    expect(within(row).getByText("A entregar")).toBeInTheDocument();
    expect(row).toHaveTextContent("3.000,00 sc");
    expect(row).toHaveTextContent("2.500,00 sc");
    expect(row).toHaveTextContent("Mais venda do que compra");
    expect(row).toHaveTextContent("faltam 500,00 sc");
    expect(row).not.toHaveTextContent("R$");
    expect(within(row).getByRole("link", { name: "Ver contratos de Soja 2025/26" })).toHaveAttribute(
      "href",
      "/comercial/contratos?safra=00000000-0000-4000-8000-0000000000b1&produto=00000000-0000-4000-8000-0000000000a1",
    );
    expect(screen.getByRole("link", { name: "Ver todos os contratos" })).toHaveAttribute("href", "/comercial/contratos");
  });

  it("skips products whose open contracted is zero on both sides and shows the empty line when none is left", async () => {
    const zero = aTotalsProduct({
      open: { sale: aSide(aFigure(0, 0)), purchase: aSide(aFigure(0, 0)) },
      situation: null,
    });
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup({ products: [zero] })] }));
    renderPage(<ContractsTotalsCard />);

    expect(await screen.findByText("Nenhum contrato aberto.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver contratos" })).toHaveAttribute("href", "/comercial/contratos");
  });

  it("says 'Nenhum contrato aberto.' for no group", async () => {
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [] }));
    renderPage(<ContractsTotalsCard />);

    expect(await screen.findByText("Nenhum contrato aberto.")).toBeInTheDocument();
  });

  it("limits to six rows and says so", async () => {
    const groups = Array.from({ length: 7 }, (_, index) =>
      aTotalsGroup({ harvest_id: `00000000-0000-4000-8000-00000000010${index}`, harvest_name: `Safra ${index}` }),
    );
    serveContractsTotals(() => ({ company_kind: "grain_merchant", groups }));
    renderPage(<ContractsTotalsCard />);

    await screen.findByText("Soja · Safra 0");
    expect(screen.getAllByRole("listitem")).toHaveLength(6);
    expect(screen.getByText("Mostrando as 6 safras e produtos mais recentes.")).toBeInTheDocument();
  });

  it("on a farm shows only the sale wording, with no receive and no badge", async () => {
    const product = aTotalsProduct({
      open: { sale: aSide(aFigure(4500), aFigure(3000)), purchase: null },
      situation: null,
      situation_unavailable: "farm",
    });
    serveContractsTotals(() => ({ company_kind: "farm", groups: [aTotalsGroup({ products: [product] })] }));
    renderPage(<ContractsTotalsCard />, { company: aCompany({ kind: "farm" }) });

    expect(await screen.findByText("A entregar nas vendas")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Contratos de venda" })).toBeInTheDocument();
    expect(screen.getByText("A entregar nas vendas")).toBeInTheDocument();
    expect(screen.queryByText("A receber")).not.toBeInTheDocument();
    expect(screen.queryByText(/Mais venda|Mais compra|Equilibrado/)).not.toBeInTheDocument();
  });

  it("shows an error inside the card with a retry", async () => {
    serveContractsTotals(() => ({ status: 500 }));
    renderPage(<ContractsTotalsCard />);

    expect(await screen.findByText("Não foi possível carregar os contratos.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("disappears on a 403", async () => {
    serveContractsTotals(() => ({ status: 403 }));
    renderPage(<ContractsTotalsCard />);

    await waitFor(() => expect(screen.queryByRole("heading", { name: "Contratos: compra e venda" })).not.toBeInTheDocument());
  });

  it("writes 'Produto removido' and 'Safra removida' on the row and draws no 'Ver contratos' link for it", async () => {
    serveContractsTotals(() => ({
      company_kind: "grain_merchant",
      groups: [
        aTotalsGroup({ products: [aTotalsProduct({ product_name: "" })] }),
        aTotalsGroup({
          harvest_id: "00000000-0000-4000-8000-0000000000b9",
          harvest_name: "",
          products: [aTotalsProduct()],
        }),
      ],
    }));
    renderPage(<ContractsTotalsCard />);

    const first = (await screen.findByText("Produto removido · Soja 2025/26")).closest("li");
    const second = screen.getByText("Soja · Safra removida").closest("li");
    if (!first || !second) throw new Error("rows missing");
    expect(within(first).queryByRole("link")).not.toBeInTheDocument();
    expect(within(second).queryByRole("link")).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver todos os contratos" })).toBeInTheDocument();
  });
});
