import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import {
  Sheet,
  SheetContent,
  SheetDescription,
  SheetTitle,
} from "./sheet";

describe("Sheet", () => {
  it("names its close button in pt-BR", () => {
    render(
      <Sheet open>
        <SheetContent side="bottom">
          <SheetTitle>Filtros</SheetTitle>
          <SheetDescription>Escolha os filtros da lista.</SheetDescription>
        </SheetContent>
      </Sheet>,
    );

    expect(screen.getByRole("button", { name: "Fechar" })).toBeInTheDocument();
    expect(screen.queryByText("Close")).not.toBeInTheDocument();
  });

  it("makes the close button at least 44 px on a phone", () => {
    render(
      <Sheet open>
        <SheetContent side="bottom">
          <SheetTitle>Filtros</SheetTitle>
          <SheetDescription>Escolha os filtros da lista.</SheetDescription>
        </SheetContent>
      </Sheet>,
    );

    expect(screen.getByRole("button", { name: "Fechar" }).className).toContain(
      "size-11",
    );
  });

  it("is a dialog named by its title and described by its description", () => {
    render(
      <Sheet open>
        <SheetContent side="bottom">
          <SheetTitle>Filtros</SheetTitle>
          <SheetDescription>Escolha os filtros da lista.</SheetDescription>
        </SheetContent>
      </Sheet>,
    );

    const dialog = screen.getByRole("dialog", { name: "Filtros" });
    expect(dialog).toHaveAccessibleDescription("Escolha os filtros da lista.");
  });
});
