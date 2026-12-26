import { act, render, screen } from "@testing-library/react";
import { Activity } from "react";
import { describe, expect, it, vi } from "vitest";

import { Dialog, DialogContent, DialogDescription, DialogTitle } from "@/components/ui/dialog";
import { Sheet, SheetContent, SheetDescription, SheetTitle } from "@/components/ui/sheet";
import { fakeNavigation } from "@/test/browser-navigation";

import { BackClosesDialog } from "./back-closes-dialog";

function Layers({ onDialog, onSheet, sheet = false }: { onDialog?: () => void; onSheet?: () => void; sheet?: boolean }) {
  return (
    <>
      <BackClosesDialog />
      <Dialog open onOpenChange={onDialog}>
        <DialogContent>
          <DialogTitle>Baixa</DialogTitle>
          <DialogDescription>Registre a baixa.</DialogDescription>
        </DialogContent>
      </Dialog>
      <Sheet open={sheet} onOpenChange={onSheet}>
        <SheetContent>
          <SheetTitle>Conta</SheetTitle>
          <SheetDescription>Escolha a conta.</SheetDescription>
        </SheetContent>
      </Sheet>
    </>
  );
}

function pressBack(navigation: ReturnType<typeof fakeNavigation>, how?: Parameters<typeof navigation.back>[1]) {
  let event: Event | undefined;
  act(() => {
    event = navigation.back("previous", how);
  });
  return event?.defaultPrevented;
}

describe("BackClosesDialog", () => {
  it("asks the dialog to close, as Esc does, and keeps the page", () => {
    const navigation = fakeNavigation();
    const onDialog = vi.fn();
    render(<Layers onDialog={onDialog} />);
    expect(pressBack(navigation)).toBe(true);
    expect(onDialog).toHaveBeenCalledExactlyOnceWith(false);
    expect(screen.getByRole("dialog", { name: "Baixa" })).toBeInTheDocument();
  });

  it("closes only the layer on top", () => {
    const navigation = fakeNavigation();
    const [onDialog, onSheet] = [vi.fn(), vi.fn()];
    const { rerender } = render(<Layers onDialog={onDialog} onSheet={onSheet} />);
    rerender(<Layers onDialog={onDialog} onSheet={onSheet} sheet />);
    expect(pressBack(navigation)).toBe(true);
    expect(onSheet).toHaveBeenCalledExactlyOnceWith(false);
    expect(onDialog).not.toHaveBeenCalled();
  });

  it("ignores the dialog of a page kept hidden", () => {
    const navigation = fakeNavigation();
    const onDialog = vi.fn();
    const page = (mode: "visible" | "hidden") => (
      <>
        <BackClosesDialog />
        <Activity mode={mode}>
          <Dialog open onOpenChange={onDialog}>
            <DialogContent>
              <DialogTitle>Estorno</DialogTitle>
              <DialogDescription>Confirme o estorno.</DialogDescription>
            </DialogContent>
          </Dialog>
        </Activity>
      </>
    );
    const { rerender } = render(page("visible"));
    rerender(page("hidden"));
    expect(document.querySelector('[role="dialog"][data-state="open"]')).not.toBeNull();
    expect(pressBack(navigation)).toBe(false);
    expect(onDialog).not.toHaveBeenCalled();
  });

  it("keeps the page when the dialog refuses to close", () => {
    const navigation = fakeNavigation();
    render(<Layers />);
    expect(pressBack(navigation)).toBe(true);
    expect(screen.getByRole("dialog", { name: "Baixa" })).toBeInTheDocument();
  });

  it("lets the page go when the app asked for it, or when the browser doesn't let it be held", () => {
    const navigation = fakeNavigation();
    const onDialog = vi.fn();
    render(<Layers onDialog={onDialog} />);
    expect(pressBack(navigation, { userInitiated: false })).toBe(false);
    expect(pressBack(navigation, { cancelable: false })).toBe(false);
    expect(onDialog).not.toHaveBeenCalled();
  });

  it("lets the page go without a dialog, and works without the Navigation API", () => {
    render(<BackClosesDialog />).unmount();
    const navigation = fakeNavigation();
    render(<BackClosesDialog />);
    expect(pressBack(navigation)).toBe(false);
  });
});
