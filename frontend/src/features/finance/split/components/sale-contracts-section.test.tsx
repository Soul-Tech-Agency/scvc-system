import { screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { restrictedTo } from "@/test/render";

import { SALE_ID } from "../../test/factories";
import { renderPage } from "../../test/helpers";
import { CONTRACT_A, CONTRACT_B, aNote, aSplitSale, anAllocation, sc } from "../test/factories";
import { SaleContractsSection } from "./sale-contracts-section";

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

describe("Contratos of a sale (AC-6, AC-8, AC-21b, AC-24)", () => {
  it("lists each part with its quantity, price, value and note, and the unallocated row", () => {
    renderPage(
      <SaleContractsSection
        sale={aSplitSale({
          status: "priced",
          allocations: [
            anAllocation({ contract_id: CONTRACT_A, contract_number: "007/2026", quantity: 19_819_800, value: 3_963_960, note: aNote() }),
            anAllocation({
              id: "a2",
              position: 2,
              contract_id: CONTRACT_B,
              contract_number: "008/2026",
              quantity: 58_900_200,
              over_contract: true,
              contract_pricing: "to_be_fixed",
              contract_price_per_sack: null,
              unpriced_quantity: sc(296.01),
              value: null,
            }),
          ],
          unallocated_quantity: 0,
        })}
      />,
    );
    const table = screen.getByRole("table", { name: "Contratos da venda" });
    const rows = within(table).getAllByRole("row");
    expect(plain(rows[1])).toContain("007/2026 · Agro Comercial Ltda");
    expect(plain(rows[1])).toContain("19.819,8 kg (330,33 sc)");
    expect(plain(rows[1])).toContain("NF 1201 · por sacas");
    expect(plain(rows[1])).toContain("Travada: tem nota ou recebimento");
    expect(plain(rows[2])).toContain("Acima do contrato");
    expect(plain(rows[2])).toContain("A fixar");
    expect(plain(rows[2])).toContain("pela fixação · 296,01 sc sem preço");
    expect(plain(rows[2])).toContain("Sem nota");
    expect(plain(rows[3])).toContain("Não alocado");
    expect(plain(rows[3])).toContain("Alocada");
    expect(screen.getAllByText("Alocada").length).toBeGreaterThan(0);
    expect(screen.getByRole("link", { name: "Dividir entre contratos" })).toHaveAttribute(
      "href",
      `/comercial/vendas/${SALE_ID}/dividir`,
    );
  });

  it("shows the empty state with the button and the missing price of the remainder", () => {
    renderPage(<SaleContractsSection sale={aSplitSale()} />);
    expect(screen.getByText("Esta venda ainda não está em nenhum contrato.")).toBeVisible();
    expect(screen.getByText("Não alocada")).toBeVisible();
    expect(screen.getByRole("link", { name: "Dividir entre contratos" })).toBeVisible();
  });

  it("marks a partly allocated sale and a priced remainder (venda avulsa)", () => {
    renderPage(
      <SaleContractsSection
        sale={aSplitSale({ allocations: [anAllocation()], unallocated_quantity: sc(300), price_per_sack: 11_000, remainder_note: aNote({ basis: "sacas", number: "1300" }) })}
      />,
    );
    expect(screen.getByText("Parcialmente alocada")).toBeVisible();
    expect(screen.getByText(/Preço digitado: R\$\s110,00 \/ sc/)).toBeVisible();
    expect(screen.getByText("NF 1300 · por sacas")).toBeVisible();
  });

  it("hides the split button without sale:update and the whole section for a sale to a producer", () => {
    const { unmount } = renderPage(<SaleContractsSection sale={aSplitSale()} />, { membership: restrictedTo("sale:read") });
    expect(screen.queryByRole("link", { name: "Dividir entre contratos" })).not.toBeInTheDocument();
    unmount();
    renderPage(<SaleContractsSection sale={aSplitSale({ movement_kind: "transfer" })} />);
    expect(screen.queryByRole("heading", { name: "Contratos" })).not.toBeInTheDocument();
  });
});
