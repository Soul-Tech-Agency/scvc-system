import { render, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { setViewportWidth } from "@/test/match-media";

import { SACK } from "../test/factories";
import {
  HarvestPositionPartnerContracts,
  partnerContractsOf,
} from "./harvest-position-partner-contracts";
import type { HarvestPositionPartnerProduct } from "../api/types";

const base = {
  label: "Contrato de sócio",
  seller_id: "s",
  seller_name: "Marco",
  buyer_id: "b",
  buyer_name: "Trading Y",
  price_per_sack: 12_100,
};

const products: HarvestPositionPartnerProduct[] = [
  {
    product_id: "p",
    product_name: "Soja",
    contracts: [
      { ...base, id: "1", number: "004/2026", status: "open", quantity: 5000 * SACK, delivered: 1200 * SACK, to_deliver: 3800 * SACK },
      { ...base, id: "2", number: "006/2026", status: "closed", quantity: 1000 * SACK, delivered: 1100 * SACK, to_deliver: 0 },
      { ...base, id: "3", number: "007/2026", status: "open", quantity: 1000 * SACK, delivered: 1100 * SACK, to_deliver: 0 },
    ],
    totals: { quantity: 6000 * SACK, delivered: 2300 * SACK, to_deliver: 3800 * SACK },
  },
];

describe("HarvestPositionPartnerContracts", () => {
  it("draws one block per contract with labelled pairs and the total last on a phone", () => {
    setViewportWidth(360);
    render(<HarvestPositionPartnerContracts products={products} harvestName="Soja 2025/26" canOpen />);
    expect(screen.queryByRole("table")).toBeNull();
    const blocks = screen.getAllByRole("listitem");
    expect(blocks).toHaveLength(4);
    expect(within(blocks[0]!).getByText("Contratado")).toBeInTheDocument();
    expect(within(blocks[0]!).getByText("004/2026")).toBeInTheDocument();
    expect(within(blocks[3]!).getByText("Total de Soja")).toBeInTheDocument();
    setViewportWidth(1024);
  });

  it("names a product without a name instead of printing null", () => {
    setViewportWidth(1024);
    render(<HarvestPositionPartnerContracts products={[{ ...products[0]!, product_name: null }]} harvestName="Soja 2025/26" canOpen />);
    expect(screen.getAllByText("Produto sem nome").length).toBeGreaterThan(0);
    expect(document.body.textContent).not.toMatch(/null/);
  });

  it("draws nothing for null", () => {
    const { container } = render(<HarvestPositionPartnerContracts products={null} harvestName="Soja 2025/26" canOpen />);
    expect(container).toBeEmptyDOMElement();
  });

  it("shows the sentence, the rows and the totals without money totals", () => {
    render(<HarvestPositionPartnerContracts products={products} harvestName="Soja 2025/26" canOpen />);
    expect(screen.getByRole("heading", { name: "Contratos de sócios" })).toBeVisible();
    expect(screen.getByText("Estes contratos são dos sócios e não entram nas vendas nem no resultado da empresa.")).toBeVisible();
    const table = screen.getByRole("table", { name: "Contratos de sócios de Soja na safra Soja 2025/26" });
    expect(within(table).getByRole("link", { name: "004/2026" })).toHaveAttribute("href", "/comercial/contratos-de-socios/1");
    expect(within(table).getByText("Encerrado")).toBeVisible();
    expect(within(table).getByText("Entregue acima")).toBeVisible();
    expect(within(table).getByText("Total de Soja")).toBeVisible();
  });

  it("does not link the numbers without partner_contract:read", () => {
    render(<HarvestPositionPartnerContracts products={products} harvestName="Soja 2025/26" canOpen={false} />);
    expect(screen.queryByRole("link", { name: "004/2026" })).toBeNull();
  });

  it("says when the harvest has none", () => {
    render(<HarvestPositionPartnerContracts products={[]} harvestName="x" canOpen />);
    expect(screen.getByText("Nenhum contrato de sócio nesta safra.")).toBeVisible();
  });

  it("reads the field defensively", () => {
    expect(partnerContractsOf({})).toBeNull();
    expect(partnerContractsOf({ partner_contracts: null })).toBeNull();
    expect(partnerContractsOf({ partner_contracts: [] })).toEqual([]);
  });
});
