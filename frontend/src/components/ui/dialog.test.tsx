import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { Dialog, DialogContent, DialogDescription, DialogTitle } from "./dialog";

describe("Dialog", () => {
  it("names its close button in pt-BR, at least 44 px on a phone", () => {
    render(
      <Dialog open>
        <DialogContent>
          <DialogTitle>Nova chave</DialogTitle>
          <DialogDescription>Copie a chave agora.</DialogDescription>
        </DialogContent>
      </Dialog>,
    );

    const close = screen.getByRole("button", { name: "Fechar" });
    expect(close.className).toContain("size-11");
    expect(screen.queryByText("Close")).not.toBeInTheDocument();
  });

  it("breaks a long name without spaces inside the title instead of overflowing", () => {
    const name = "A".repeat(200);
    render(
      <Dialog open>
        <DialogContent>
          <DialogTitle>{name}</DialogTitle>
          <DialogDescription>Copie a chave agora.</DialogDescription>
        </DialogContent>
      </Dialog>,
    );

    expect(screen.getByRole("heading", { name })).toHaveClass("wrap-anywhere");
  });

  it("breaks a long name without spaces inside the description instead of overflowing", () => {
    const description = `Copie a chave ${"E".repeat(200)} agora.`;
    render(
      <Dialog open>
        <DialogContent>
          <DialogTitle>Nova chave</DialogTitle>
          <DialogDescription>{description}</DialogDescription>
        </DialogContent>
      </Dialog>,
    );

    expect(screen.getByRole("dialog", { name: "Nova chave" })).toHaveAccessibleDescription(description);
    expect(screen.getByText(description)).toHaveClass("wrap-anywhere");
  });

  it("stays inside a short screen and scrolls its own content", () => {
    render(
      <Dialog open>
        <DialogContent>
          <DialogTitle>Nova chave</DialogTitle>
          <DialogDescription>Copie a chave agora.</DialogDescription>
        </DialogContent>
      </Dialog>,
    );

    expect(screen.getByRole("dialog", { name: "Nova chave" })).toHaveClass(
      "max-h-[calc(100dvh-2rem)]",
      "overflow-y-auto",
    );
  });
});
