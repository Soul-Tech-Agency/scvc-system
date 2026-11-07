import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { UserMenu, firstNameOf, initialsOf } from "./user-menu";

describe("UserMenu", () => {
  it("derives the initials and the first name", () => {
    expect(initialsOf("Luan Vinicius Dias")).toBe("LD");
    expect(initialsOf("ana")).toBe("A");
    expect(firstNameOf("  Luan Vinicius Dias ")).toBe("Luan");
  });

  it("is named by the first name and shows the name and e-mail inside", async () => {
    render(<UserMenu name="Luan Vinicius Dias" email="luan@fazenda.com.br" onSignOut={vi.fn()} />);

    await userEvent.click(screen.getByRole("button", { name: "Luan" }));

    expect(screen.getByText("Luan Vinicius Dias")).toBeInTheDocument();
    expect(screen.getByText("luan@fazenda.com.br")).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "Meu perfil" })).toHaveAttribute("href", "/perfil");
    expect(screen.getByRole("menuitem", { name: "Minhas sessões" })).toHaveAttribute(
      "href",
      "/perfil/sessoes",
    );
    expect(screen.getByRole("menuitem", { name: "Licenças de terceiros" })).toHaveAttribute("href", "/licencas");
  });

  it("signs out from Sair", async () => {
    const onSignOut = vi.fn();
    render(<UserMenu name="Luan Vinicius Dias" email="luan@fazenda.com.br" onSignOut={onSignOut} />);

    await userEvent.click(screen.getByRole("button", { name: "Luan" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Sair" }));

    expect(onSignOut).toHaveBeenCalledTimes(1);
  });
});
