import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState, type ReactNode } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { giveUpAndPress, neverFinishLeaving } from "@/test/leaving-layers";

import { AlertDialog, AlertDialogContent, AlertDialogDescription, AlertDialogTitle } from "./alert-dialog";
import { Dialog, DialogClose, DialogContent, DialogDescription, DialogTitle } from "./dialog";
import { Sheet, SheetContent, SheetDescription, SheetTitle } from "./sheet";

type LayerProps = { open: boolean; onOpenChange: (open: boolean) => void; children: ReactNode };

const LAYERS = {
  dialog: ({ children, ...root }: LayerProps) => (
    <Dialog {...root}>
      <DialogContent>
        <DialogTitle>Dar baixa</DialogTitle>
        <DialogDescription>Informe o valor.</DialogDescription>
        {children}
      </DialogContent>
    </Dialog>
  ),
  "alert dialog": ({ children, ...root }: LayerProps) => (
    <AlertDialog {...root}>
      <AlertDialogContent>
        <AlertDialogTitle>Dar baixa</AlertDialogTitle>
        <AlertDialogDescription>Informe o valor.</AlertDialogDescription>
        {children}
      </AlertDialogContent>
    </AlertDialog>
  ),
  sheet: ({ children, ...root }: LayerProps) => (
    <Sheet {...root}>
      <SheetContent>
        <SheetTitle>Dar baixa</SheetTitle>
        <SheetDescription>Informe o valor.</SheetDescription>
        {children}
      </SheetContent>
    </Sheet>
  ),
};

function Payment({
  layer = "dialog",
  save,
  keepsOpen = false,
  closesWithSave = false,
  children,
}: {
  layer?: keyof typeof LAYERS;
  save: () => void;
  keepsOpen?: boolean;
  closesWithSave?: boolean;
  children?: ReactNode;
}) {
  const [open, setOpen] = useState(true);
  const Layer = LAYERS[layer];
  const submit = <button type="submit">Confirmar</button>;
  return (
    <Layer open={open} onOpenChange={(next) => setOpen(next || keepsOpen)}>
      <form
        onSubmit={(event) => {
          event.preventDefault();
          save();
          setOpen(false);
        }}
      >
        <input aria-label="Valor" />
        {closesWithSave ? <DialogClose asChild>{submit}</DialogClose> : submit}
      </form>
      {children}
    </Layer>
  );
}

function focusOn(element: HTMLElement) {
  act(() => element.focus());
  return element;
}

const amount = () => screen.getByLabelText("Valor");
const confirm = () => screen.getByText("Confirmar");

beforeEach(() => neverFinishLeaving());

describe.each(["dialog", "alert dialog", "sheet"] as const)("a %s that is still leaving after Esc", (layer) => {
  it.each(["{Enter}", " "])("does not press its button (%j)", async (key) => {
    const save = vi.fn();
    render(<Payment layer={layer} save={save} />);

    await giveUpAndPress(focusOn(confirm()), key);

    expect(save).not.toHaveBeenCalled();
  });

  it("does not send its form with Enter in a field", async () => {
    const save = vi.fn();
    render(<Payment layer={layer} save={save} />);

    await giveUpAndPress(focusOn(amount()), "{Enter}");

    expect(save).not.toHaveBeenCalled();
  });

  it("does not take a click", async () => {
    const save = vi.fn();
    render(<Payment layer={layer} save={save} />);

    await userEvent.keyboard("{Escape}");
    fireEvent.click(confirm());

    expect(save).not.toHaveBeenCalled();
  });

  it("takes the first press when it opens again before it is gone", async () => {
    const press = vi.fn();
    const Layer = LAYERS[layer];
    const at = (open: boolean) => (
      <Layer open={open} onOpenChange={vi.fn()}>
        <button type="button" onClick={press}>
          Confirmar
        </button>
      </Layer>
    );
    const { rerender } = render(at(true));
    const button = confirm();
    rerender(at(false));
    expect(button).toBeInTheDocument();
    rerender(at(true));
    expect(confirm()).toBe(button);
    focusOn(button);

    await userEvent.keyboard("{Enter}");

    expect(press).toHaveBeenCalledTimes(1);
  });
});

describe("the confirmation dialog that is still leaving after Esc", () => {
  function Removal({ remove, confirmText }: { remove: () => void; confirmText?: string }) {
    const [open, setOpen] = useState(true);
    return (
      <ConfirmDialog
        open={open}
        onOpenChange={setOpen}
        title="Remover?"
        description="Não pode ser desfeito."
        confirmLabel="Remover"
        confirmText={confirmText}
        onConfirm={remove}
      />
    );
  }

  it("does not confirm with its button", async () => {
    const remove = vi.fn();
    render(<Removal remove={remove} />);

    await giveUpAndPress(focusOn(screen.getByRole("button", { name: "Remover" })), "{Enter}");

    expect(remove).not.toHaveBeenCalled();
  });

  it("does not confirm with Enter in the typed name", async () => {
    const remove = vi.fn();
    render(<Removal remove={remove} confirmText="Soja" />);
    const typed = screen.getByRole("textbox");
    await userEvent.type(typed, "Soja");

    await giveUpAndPress(typed, "{Enter}");

    expect(remove).not.toHaveBeenCalled();
  });
});

describe("a dialog that is open", () => {
  it("sends once with Enter, and a second Enter while it leaves sends nothing more", async () => {
    const save = vi.fn();
    render(<Payment save={save} />);
    focusOn(amount());

    await userEvent.keyboard("{Enter}{Enter}");

    expect(save).toHaveBeenCalledTimes(1);
  });

  it("still sends when the same press closes it", async () => {
    const save = vi.fn();
    render(<Payment save={save} closesWithSave />);

    await userEvent.click(confirm());

    expect(save).toHaveBeenCalledTimes(1);
  });

  it("still sends after an Esc that did not close it", async () => {
    const save = vi.fn();
    render(<Payment save={save} keepsOpen />);

    await giveUpAndPress(focusOn(amount()), "{Enter}");

    expect(save).toHaveBeenCalledTimes(1);
  });

  it("still sends while the dialog opened from it is leaving, and that one runs nothing", async () => {
    const save = vi.fn();
    const discard = vi.fn();
    function Discard() {
      const [open, setOpen] = useState(false);
      return (
        <AlertDialog open={open} onOpenChange={setOpen}>
          <button type="button" onClick={() => setOpen(true)}>
            Voltar
          </button>
          <AlertDialogContent>
            <AlertDialogTitle>Descartar?</AlertDialogTitle>
            <AlertDialogDescription>O que foi digitado se perde.</AlertDialogDescription>
            <button type="button" onClick={discard}>
              Descartar
            </button>
          </AlertDialogContent>
        </AlertDialog>
      );
    }
    render(
      <Payment save={save}>
        <Discard />
      </Payment>,
    );
    await userEvent.click(screen.getByText("Voltar"));

    await giveUpAndPress(focusOn(screen.getByText("Descartar")), "{Enter}");
    expect(discard).not.toHaveBeenCalled();

    focusOn(amount());
    await userEvent.keyboard("{Enter}");
    expect(save).toHaveBeenCalledTimes(1);
  });
});
