import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { useReturnFocus } from "@/lib/use-return-focus";
import { giveUpAndPress, neverFinishLeaving } from "@/test/leaving-layers";

import { Dialog, DialogContent, DialogDescription, DialogTitle } from "./dialog";
import {
  DropdownMenu,
  DropdownMenuCheckboxItem,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuPortal,
  DropdownMenuRadioGroup,
  DropdownMenuRadioItem,
  DropdownMenuSub,
  DropdownMenuSubContent,
  DropdownMenuSubTrigger,
  DropdownMenuTrigger,
} from "./dropdown-menu";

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

function EveryItem({ run, controlled }: { run: () => void; controlled: boolean }) {
  const [open, setOpen] = useState(false);
  return (
    <DropdownMenu {...(controlled ? { open, onOpenChange: setOpen } : {})}>
      <DropdownMenuTrigger>Ações</DropdownMenuTrigger>
      <DropdownMenuContent>
        <DropdownMenuItem onSelect={run}>Reativar</DropdownMenuItem>
        <DropdownMenuItem asChild>
          <a href="#historico" onClick={run}>
            Ver histórico
          </a>
        </DropdownMenuItem>
        <DropdownMenuCheckboxItem checked={false} onCheckedChange={run}>
          Mostrar removidos
        </DropdownMenuCheckboxItem>
        <DropdownMenuRadioGroup value="" onValueChange={run}>
          <DropdownMenuRadioItem value="soja">Soja</DropdownMenuRadioItem>
        </DropdownMenuRadioGroup>
        <DropdownMenuSub>
          <DropdownMenuSubTrigger>Mais</DropdownMenuSubTrigger>
          <DropdownMenuPortal>
            <DropdownMenuSubContent>
              <DropdownMenuItem onSelect={run}>Duplicar</DropdownMenuItem>
            </DropdownMenuSubContent>
          </DropdownMenuPortal>
        </DropdownMenuSub>
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

async function focusItem(name: string) {
  await userEvent.click(screen.getByRole("button", { name: "Ações" }));
  if (name === "Duplicar") {
    act(() => screen.getByText("Mais").focus());
    await userEvent.keyboard("{ArrowRight}");
  }
  const item = await screen.findByText(name);
  act(() => item.focus());
  return item;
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

  describe.each([false, true])("while it is still leaving after Esc (controlled: %s)", (controlled) => {
    const items = ["Reativar", "Ver histórico", "Mostrar removidos", "Soja", "Duplicar"];

    it.each(items)("runs nothing with Enter on %s", async (name) => {
      neverFinishLeaving();
      window.location.hash = "";
      const run = vi.fn();
      render(<EveryItem run={run} controlled={controlled} />);

      await giveUpAndPress(await focusItem(name), "{Enter}");

      expect(run).not.toHaveBeenCalled();
      expect(window.location.hash).toBe("");
    });

    it.each(items)("still runs %s once while it is open", async (name) => {
      const run = vi.fn();
      render(<EveryItem run={run} controlled={controlled} />);
      await focusItem(name);

      await userEvent.keyboard("{Enter}");

      expect(run).toHaveBeenCalledTimes(1);
    });
  });
});
