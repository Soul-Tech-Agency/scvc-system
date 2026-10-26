import { configure, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aHarvest } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import {
  POSITION_HARVEST_ID,
  POSITION_PRODUCT_ID,
  aHarvestPosition,
  aProductPosition,
  serveHarvestPosition,
} from "../test/employee-payments";
import { lastQuery, renderPage, serveHarvests } from "../test/helpers";
import { HarvestPositionPage, coverageSum } from "./harvest-position-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function text(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(/ /g, " ");
}

describe("HarvestPositionPage", () => {
  it("opens on the latest harvest and reads its result and coverage", async () => {
    serveHarvests([aHarvest()]);
    const position = serveHarvestPosition(() => aHarvestPosition());
    renderPage(<HarvestPositionPage />);

    const result = await screen.findByRole("table", { name: "Resultado de Soja na safra Soja 2025/26" });
    expect(lastQuery(position).get("harvest_id")).toBe(POSITION_HARVEST_ID);
    expect(text(within(result).getByRole("rowheader", { name: "Comprado" }).closest("tr"))).toBe(
      "Comprado4.000,00 sc240.000 kgR$ 115,50 / sc",
    );
    expect(text(within(result).getByRole("rowheader", { name: "Resultado bruto" }).closest("tr"))).toBe(
      "Resultado brutoR$ 13.500,00",
    );
    expect(screen.getByText("Calculado sobre 3.000,00 sc: o grão que a companhia comprou e vendeu.")).toBeInTheDocument();
    expect(screen.getByText("Faltam 500,00 sc para cobrir as vendas")).toBeInTheDocument();
    expect(screen.getByText("2.000,00 − (1.000,00 + 500,00) = 500,00 sc")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "A entregar em contratos de venda" })).toHaveAttribute(
      "href",
      `/comercial/contratos?tipo=sale&situacao=open&safra=${POSITION_HARVEST_ID}&produto=${POSITION_PRODUCT_ID}`,
    );
    expect(screen.queryByRole("button", { name: "Fechar safra" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("names the missing prices, the unpriced grain, and a loss", async () => {
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() =>
      aHarvestPosition({
        products: [
          aProductPosition({ average_sale_price: null, gain_per_sack: null, gross_result: null, sold_unpriced: 18_000_000 }),
          aProductPosition({
            product_id: "p2",
            product_name: "Soja transgênica",
            average_sale_price: 11_000,
            gain_per_sack: -550,
            gross_result: -550_000,
          }),
        ],
      }),
    );
    renderPage(<HarvestPositionPage />);
    const first = await screen.findByRole("table", { name: "Resultado de Soja na safra Soja 2025/26" });
    expect(within(first).getAllByText("sem vendas com preço")).toHaveLength(3);
    expect(within(first).getByText("300,00 sc sem preço, fora da média")).toBeInTheDocument();
    expect(within(first).getByRole("link", { name: "Ver vendas sem preço" })).toHaveAttribute(
      "href",
      `/comercial/vendas?safra=${POSITION_HARVEST_ID}&produto=${POSITION_PRODUCT_ID}&situacao=pending&periodo=todos`,
    );
    const second = screen.getByRole("table", { name: "Resultado de Soja transgênica na safra Soja 2025/26" });
    expect(within(second).getByText("Prejuízo")).toBeInTheDocument();
    expect(text(within(second).getByRole("rowheader", { name: "Resultado bruto" }).closest("tr"))).toMatch(/−R\$ 5\.500,00/);
    expect(screen.getByRole("heading", { name: "Total da safra" })).toBeInTheDocument();
  });

  it("stacks the tables into labelled pairs on a phone", async () => {
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() => aHarvestPosition({ products: [aProductPosition()] }));
    renderPage(<HarvestPositionPage />);
    const table = await screen.findByRole("table", { name: "Resultado de Soja na safra Soja 2025/26" });
    expect(table).toHaveClass("max-sm:block");
    const bought = within(table).getByRole("rowheader", { name: "Comprado" }).closest("tr");
    expect(bought).toHaveClass("max-sm:flex");
    expect(bought?.querySelector('[data-label="Quantidade"]')).not.toBeNull();
    expect(bought?.querySelector('[data-label="Preço médio"]')).not.toBeNull();
    const coverage = screen.getByRole("table", { name: "Cobertura das vendas de Soja" });
    expect(coverage).toHaveClass("max-sm:block");
  });

  it("says who sees the silo's owners without stock_balance:read", async () => {
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() => aHarvestPosition());
    renderPage(<HarvestPositionPage />, { membership: restrictedTo("finance_report:read", "harvest:read") });
    expect(
      await screen.findByText("Quem tem grão no silo aparece para quem pode ver os saldos do estoque."),
    ).toBeInTheDocument();
  });

  it("shows an empty harvest and a company without harvests", async () => {
    serveHarvests([aHarvest()]);
    serveHarvestPosition(() => aHarvestPosition({ products: [] }));
    const { unmount } = renderPage(<HarvestPositionPage />);
    expect(await screen.findByRole("heading", { name: "Nada nesta safra ainda" })).toBeInTheDocument();
    unmount();

    serveHarvests([]);
    renderPage(<HarvestPositionPage />);
    expect(await screen.findByRole("heading", { name: "Nenhuma safra cadastrada" })).toBeInTheDocument();
  });

  it("shows a removed harvest as not found", async () => {
    serveHarvests([aHarvest()]);
    server.use(
      http.get("/finance/reports/harvest-position", ({ response }) =>
        response(404).json({ error: { code: "not_found", message: "Registro não encontrado.", field: null } }),
      ),
    );
    renderPage(<HarvestPositionPage />, { searchParams: `?safra=${POSITION_HARVEST_ID}` });
    expect(await screen.findByRole("heading", { name: "Safra não encontrada" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Escolher outra safra" })).toBeInTheDocument());
  });

  it("writes the coverage sum with the minus sign when grain has no destination", () => {
    expect(
      coverageSum({ to_deliver: 60_000_000, company_stock: 60_000_000, to_receive: 30_000_000, uncovered: -30_000_000 }),
    ).toBe("1.000,00 − (1.000,00 + 500,00) = −500,00 sc");
  });
});
