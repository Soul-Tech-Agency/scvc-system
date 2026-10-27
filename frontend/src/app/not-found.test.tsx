import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import NotFound, { metadata } from "./not-found";

describe("unknown route page", () => {
  it("says the page was not found, in the words of the design system", () => {
    render(<NotFound />);

    expect(
      screen.getByRole("heading", { level: 1, name: "Página não encontrada" }),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Confira o endereço ou volte ao início."),
    ).toBeInTheDocument();
  });

  it("offers a way back to the start", () => {
    render(<NotFound />);

    expect(screen.getByRole("link", { name: "Ir para o início" })).toHaveAttribute(
      "href",
      "/",
    );
  });

  it("has a skip link and the main landmark it points to", () => {
    render(<NotFound />);

    expect(screen.getByRole("link", { name: "Ir para o conteúdo" })).toHaveAttribute(
      "href",
      "#conteudo",
    );
    expect(screen.getByRole("main")).toHaveAttribute("id", "conteudo");
  });

  it("sets the title that the layout turns into 'Página não encontrada · SCVC Sistemas'", () => {
    expect(metadata.title).toBe("Página não encontrada");
  });
});
