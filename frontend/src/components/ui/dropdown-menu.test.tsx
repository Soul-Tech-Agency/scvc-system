import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { useReturnFocus } from "@/lib/use-return-focus";

import { Dialog, DialogContent, DialogDescription, DialogTitle } from "./dialog";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from "./dropdown-menu";

function Row({ onBlur }: { onBlur: () => void }) {
  const [open, setOpen] = useState(false);
  const returnFocus = useReturnFocus();
  return (
    <>
      <DropdownMenu>
        <DropdownMenuTrigger>Ações</DropdownMenuTrigger>
        <DropdownMenuContent>
          <DropdownMenuItem onSelect={() => setOpen(true)}>Editar</DropdownMenuItem>
          <DropdownMenuItem>Copiar</DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent {...returnFocus}>
          <DialogTitle>Editar</DialogTitle>
          <DialogDescription>Mude o valor.</DialogDescription>
          <input aria-label="Valor" onBlur={onBlur} />
        </DialogContent>
      </Dialog>
    </>
  );
}

describe("DropdownMenu", () => {
  it("leaves the focus in the dialog it opened, and gets it back when the dialog closes", async () => {
    const onBlur = vi.fn();
    render(<Row onBlur={onBlur} />);
    await userEvent.click(screen.getByRole("button", { name: "Ações" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Editar" }));

    await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(screen.getByRole("textbox", { name: "Valor" })).toHaveFocus();
    expect(onBlur).not.toHaveBeenCalled();

    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.getByRole("button", { name: "Ações" })).toHaveFocus());
  });

  it("gives the focus back to its button when it closes without opening anything", async () => {
    render(<Row onBlur={() => undefined} />);
    await userEvent.click(screen.getByRole("button", { name: "Ações" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Copiar" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Ações" })).toHaveFocus());
  });
});
