import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { NotFoundState } from "./not-found-state";

describe("NotFoundState", () => {
  it("says the record was not found and leads back to its list", () => {
    render(<NotFoundState listName="movimentos" listHref="/estoque/movimentos" />);

    expect(
      screen.getByRole("heading", { level: 1, name: "Registro não encontrado" }),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Ele pode ter sido removido. Volte para a lista e tente de novo."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para movimentos" })).toHaveAttribute(
      "href",
      "/estoque/movimentos",
    );
  });

  it("takes the heading level of where it sits", () => {
    render(<NotFoundState listName="parceiros" listHref="/parceiros" headingLevel={2} />);

    expect(
      screen.getByRole("heading", { level: 2, name: "Registro não encontrado" }),
    ).toBeInTheDocument();
  });
});
