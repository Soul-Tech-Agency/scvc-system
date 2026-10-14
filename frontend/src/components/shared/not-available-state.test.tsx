import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { NotAvailableState } from "./not-available-state";

describe("NotAvailableState", () => {
  it("explains that the area does not serve the company kind", () => {
    render(<NotAvailableState />);

    expect(
      screen.getByRole("heading", {
        level: 1,
        name: "Esta área não existe para a sua companhia",
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Ela não faz parte do tipo de companhia que você usa."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar ao início" })).toHaveAttribute(
      "href",
      "/",
    );
  });
});
