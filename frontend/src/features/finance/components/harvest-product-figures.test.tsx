import { screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { restrictedTo } from "@/test/render";

import { POSITION_HARVEST_ID, POSITION_PRODUCT_ID, aProductPosition } from "../test/employee-payments";
import { renderPage } from "../test/helpers";
import { HarvestProductFigures, coverageSum } from "./harvest-product-figures";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });

const NBSP = new RegExp(String.fromCharCode(160), "g");

function text(element: Element | null | undefined): string {
  return (element?.textContent ?? "").replace(NBSP, " ");
}

const OWNED = aProductPosition({
  owners: [
    { owner_id: null, owner_name: null, quantity: 60_000_000, group: "house" },
    { owner_id: "o1", owner_name: "Produtor A", quantity: 30_000_000, group: "third_party" },
    { owner_id: "o2", owner_name: null, quantity: 6_000_000, group: "third_party" },
  ],
  house_total: 60_000_000,
  third_party_total: 36_000_000,
  silo_total: 96_000_000,
});

function renderFigures(
  product = aProductPosition(),
  mode: "preview" | "kept" = "preview",
  options: Parameters<typeof renderPage>[1] = {},
) {
  return renderPage(
    <main>
      <h1>Fechar safra</h1>
      <HarvestProductFigures product={product} harvestId={POSITION_HARVEST_ID} harvestName="Soja 2025/26" mode={mode} />
    </main>,
    options,
  );
}

describe("HarvestProductFigures", () => {
  it("shows the result and the coverage, and links what made them", async () => {
    renderFigures();

    const result = await screen.findByRole("table", { name: "Resultado de Soja na safra Soja 2025/26" });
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
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("says in reais what is left of contracts by value, apart from the sacas (#149 AC-8)", async () => {
    const { unmount } = renderFigures(
      aProductPosition({
        to_deliver_by_value: { contracts: 1, value: 6_400_000 },
        to_receive_by_value: { contracts: 2, value: 1_250_000 },
      }),
    );
    const coverage = await screen.findByRole("table", { name: "Cobertura das vendas de Soja" });
    const row = (name: string) => text(within(coverage).getByRole("rowheader", { name }).closest("tr"));
    expect(row("A entregar em contratos de venda")).toBe(
      "A entregar em contratos de venda2.000,00 scMais R$ 64.000,00 em 1 contrato por valor",
    );
    expect(row("A receber em contratos de compra")).toBe(
      "A receber em contratos de compra500,00 scMais R$ 12.500,00 em 2 contratos por valor",
    );
    expect(screen.getByText("Faltam 500,00 sc para cobrir as vendas")).toBeInTheDocument();
    expect(screen.getByText("Sem contar contratos por valor.")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
    unmount();

    renderFigures();
    await screen.findByRole("table", { name: "Cobertura das vendas de Soja" });
    expect(screen.queryByText(/por valor/)).not.toBeInTheDocument();
  });

  it("says once that what a closing kept leaves the contracts by value out, with or without them", async () => {
    renderFigures(aProductPosition({ to_deliver: 0, to_receive: 0 }), "kept");
    const coverage = await screen.findByRole("table", { name: "Cobertura das vendas de Soja" });
    const sentence = screen.getByText("Contratos por valor não entram nestas sacas. O que falta neles hoje está em Contratos.");
    expect(coverage.compareDocumentPosition(sentence)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    expect(screen.queryByText("Sem contar contratos por valor.")).not.toBeInTheDocument();
  });

  it("names the missing prices and links the unpriced sales only to who reads them", async () => {
    const product = aProductPosition({
      average_sale_price: null,
      gain_per_sack: null,
      gross_result: null,
      sold_unpriced: 18_000_000,
    });
    const { unmount } = renderFigures(product);
    expect(await screen.findAllByText("sem vendas com preço")).toHaveLength(3);
    expect(screen.getByText("300,00 sc sem preço, fora da média")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver vendas sem preço" })).toHaveAttribute(
      "href",
      `/comercial/vendas?safra=${POSITION_HARVEST_ID}&produto=${POSITION_PRODUCT_ID}&situacao=pending&periodo=todos`,
    );
    unmount();

    renderFigures(product, "preview", { membership: restrictedTo("finance_report:read") });
    expect(await screen.findByText("300,00 sc sem preço, fora da média")).toBeInTheDocument();
    expect(screen.queryByRole("link")).not.toBeInTheDocument();
  });

  it("marks a loss", async () => {
    renderFigures(aProductPosition({ average_sale_price: 11_000, gain_per_sack: -550, gross_result: -550_000 }));

    expect(await screen.findByText("Prejuízo")).toBeInTheDocument();
    expect(text(screen.getByRole("rowheader", { name: "Resultado bruto" }).closest("tr"))).toMatch(/−R\$ 5\.500,00/);
  });

  it("splits the silo between the house and third parties, with their totals", async () => {
    renderFigures(OWNED);

    const owners = await screen.findByRole("table", { name: "De quem é o grão de Soja no silo" });
    expect(text(within(owners).getByRole("rowheader", { name: "Total da casa" }).closest("tr"))).toContain("1.000,00 sc");
    expect(text(within(owners).getByRole("rowheader", { name: "Total de terceiros" }).closest("tr"))).toContain("600,00 sc");
    expect(text(within(owners).getByRole("rowheader", { name: "Total no silo" }).closest("tr"))).toContain("1.600,00 sc");
    expect(within(owners).getByText("Parceiro removido")).toBeInTheDocument();
    expect(within(owners).getByRole("link", { name: "Produtor A" })).toHaveAttribute(
      "href",
      `/estoque/saldos?produto=${POSITION_PRODUCT_ID}&dono=o1&safra=${POSITION_HARVEST_ID}`,
    );
    expect(screen.getByRole("link", { name: "Mudar os sócios" })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("has no link on what a closing kept", async () => {
    renderFigures(OWNED, "kept");

    expect(await screen.findByText("Saldos de antes da sobra. A sobra fica à parte.")).toBeInTheDocument();
    expect(screen.queryByRole("link")).not.toBeInTheDocument();
  });

  it("says who sees the silo's owners when the figures hide them", async () => {
    renderFigures();

    expect(
      await screen.findByText("Quem tem grão no silo aparece para quem pode ver os saldos do estoque."),
    ).toBeInTheDocument();
  });

  it("stacks the tables into labelled pairs on a phone", async () => {
    renderFigures();

    const table = await screen.findByRole("table", { name: "Resultado de Soja na safra Soja 2025/26" });
    expect(table).toHaveClass("max-sm:block");
    const bought = within(table).getByRole("rowheader", { name: "Comprado" }).closest("tr");
    expect(bought?.querySelector('[data-label="Quantidade"]')).not.toBeNull();
    expect(bought?.querySelector('[data-label="Preço médio"]')).not.toBeNull();
    expect(screen.getByRole("table", { name: "Cobertura das vendas de Soja" })).toHaveClass("max-sm:block");
  });

  it.each([
    ["grain without a destination", { company_stock: 120_000_000, uncovered: -30_000_000 }, "500,00 sc sem destino"],
    ["exactly enough grain", { company_stock: 90_000_000, uncovered: 0 }, "Coberto"],
  ])("writes the coverage sum only when grain is missing, not with %s", async (_case, figures, label) => {
    renderFigures(aProductPosition(figures));

    expect(await screen.findByText(label)).toBeInTheDocument();
    expect(screen.queryByText(/ = /)).not.toBeInTheDocument();
  });

  it("keeps the minus sign of the company's own negative stock in the coverage sum", () => {
    expect(
      coverageSum({ to_deliver: 60_000_000, company_stock: -24_000_000, to_receive: 30_000_000, uncovered: 54_000_000 }),
    ).toBe("1.000,00 − (−400,00 + 500,00) = 900,00 sc");
  });
});
