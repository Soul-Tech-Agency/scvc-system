import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { AdvanceReturnsNotice, SettledTitleNotice } from "./settled-title-notice";

describe("SettledTitleNotice", () => {
  it("names the payable of a purchase with the settled amount and links to it", () => {
    render(<SettledTitleNotice record="purchase" amount={1_098_000} titleId="t1" />);

    expect(screen.getByRole("status")).toHaveTextContent(
      "A conta a pagar desta compra tem baixa de R$ 10.980,00. Estorne a baixa antes, para a conta sair junto.",
    );
    expect(screen.getByRole("link", { name: "Ver a conta a pagar" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-pagar/t1",
    );
  });

  it("names the receivable of a sale", () => {
    render(<SettledTitleNotice record="sale" amount={500} titleId="t2" />);

    expect(screen.getByRole("status")).toHaveTextContent(
      "A conta a receber desta venda tem baixa de R$ 5,00.",
    );
    expect(screen.getByRole("link", { name: "Ver a conta a receber" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-receber/t2",
    );
  });

  it("leaves the amount and the link out for a member who may not read the conta", () => {
    render(<SettledTitleNotice record="input_purchase" amount={null} titleId={null} />);

    expect(screen.getByRole("status")).toHaveTextContent(
      "A conta a pagar desta compra tem baixa. Estorne a baixa antes, para a conta sair junto.",
    );
    expect(screen.queryByRole("link")).not.toBeInTheDocument();
  });

  it("leaves the live region to the host that already has one", () => {
    render(
      <div role="status">
        <SettledTitleNotice record="purchase" amount={1_098_000} titleId="t1" live={false} />
      </div>,
    );

    expect(screen.getAllByRole("status")).toHaveLength(1);
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByRole("note")).toHaveTextContent(
      "A conta a pagar desta compra tem baixa de R$ 10.980,00. Estorne a baixa antes, para a conta sair junto.",
    );
  });
});

describe("AdvanceReturnsNotice", () => {
  it("says what goes back to the contract's advance", () => {
    render(<AdvanceReturnsNotice amount={2_000_000} />);
    expect(screen.getByRole("status")).toHaveTextContent("R$ 20.000,00 voltam para o adiantamento do contrato.");
  });
});
