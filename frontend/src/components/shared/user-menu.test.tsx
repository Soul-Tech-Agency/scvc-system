import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { UserMenu, firstNameOf, initialsOf } from "./user-menu";

describe("UserMenu", () => {
  it("derives the initials and the first name", () => {
    expect(initialsOf("Lauro Nunes Tavares")).toBe("LT");
    expect(initialsOf("ana")).toBe("A");
    expect(firstNameOf("  Lauro Nunes Tavares ")).toBe("Lauro");
  });

  it("is named by the first name and shows the name and e-mail inside", async () => {
    render(<UserMenu name="Lauro Nunes Tavares" email="lauro@fazenda.com.br" onSignOut={vi.fn()} />);

    await userEvent.click(screen.getByRole("button", { name: "Lauro" }));

    expect(screen.getByText("Lauro Nunes Tavares")).toBeInTheDocument();
    expect(screen.getByText("lauro@fazenda.com.br")).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "Meu perfil" })).toHaveAttribute("href", "/perfil");
    expect(screen.getByRole("menuitem", { name: "Minhas sessões" })).toHaveAttribute(
      "href",
      "/perfil/sessoes",
    );
    expect(screen.getByRole("menuitem", { name: "Licenças de terceiros" })).toHaveAttribute("href", "/licencas");
  });

  it("signs out from Sair", async () => {
    const onSignOut = vi.fn();
    render(<UserMenu name="Lauro Nunes Tavares" email="lauro@fazenda.com.br" onSignOut={onSignOut} />);

    await userEvent.click(screen.getByRole("button", { name: "Lauro" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Sair" }));

    expect(onSignOut).toHaveBeenCalledTimes(1);
  });
});
