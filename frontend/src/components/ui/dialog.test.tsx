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
});
