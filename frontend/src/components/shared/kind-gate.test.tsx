import { screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { aCompany } from "@/test/factories";
import { renderInCompany } from "@/test/render";

import { KindGate } from "./kind-gate";

describe("KindGate", () => {
  it("shows the page to a company kind the module serves", () => {
    renderInCompany(
      <KindGate kinds={["grain_merchant"]}>
        <h1>Tickets</h1>
      </KindGate>,
      { company: aCompany({ kind: "grain_merchant" }) },
    );

    expect(screen.getByRole("heading", { level: 1, name: "Tickets" })).toBeInTheDocument();
  });

  it("shows the not available state, with its heading and the way home, to another kind", () => {
    renderInCompany(
      <KindGate kinds={["grain_merchant"]}>
        <h1>Tickets</h1>
      </KindGate>,
      { company: aCompany({ kind: "farm" }) },
    );

    expect(
      screen.getByRole("heading", { level: 1, name: "Esta área não existe para a sua companhia" }),
    ).toBeInTheDocument();
    expect(screen.getByText("Ela não faz parte do tipo de companhia que você usa.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar ao início" })).toHaveAttribute("href", "/");
    expect(screen.queryByText("Tickets")).not.toBeInTheDocument();
  });
});
