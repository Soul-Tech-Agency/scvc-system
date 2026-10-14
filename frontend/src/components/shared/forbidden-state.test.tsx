import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { ForbiddenState } from "./forbidden-state";

describe("ForbiddenState", () => {
  it("explains the missing permission and goes back home", () => {
    render(<ForbiddenState />);

    expect(
      screen.getByRole("heading", {
        level: 1,
        name: "Sem permissão para ver esta página",
      }),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Peça a um dono da companhia para liberar o acesso."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar ao início" })).toHaveAttribute(
      "href",
      "/",
    );
  });
});
