import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";

import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";

import { TwoStepDialog, type DialogStep } from "./two-step-dialog";

function ContactChange() {
  const [open, setOpen] = useState(false);
  const [step, setStep] = useState<DialogStep>(1);
  return (
    <>
      <Button onClick={() => setOpen(true)}>Alterar e-mail</Button>
      <TwoStepDialog
        open={open}
        onOpenChange={(next) => {
          setOpen(next);
          if (!next) setStep(1);
        }}
        step={step}
        title={step === 1 ? "Alterar e-mail" : "Confirme o novo e-mail"}
        description={step === 1 ? "Enviaremos um código." : "Digite o código."}
        footer={
          step === 1 ? (
            <Button onClick={() => setStep(2)}>Receber código</Button>
          ) : (
            <Button>Confirmar e-mail</Button>
          )
        }
      >
        {step === 1 ? (
          <Input aria-label="Novo e-mail" />
        ) : (
          <>
            <Input aria-label="Código de 6 dígitos" />
            <Button variant="link" onClick={() => setStep(1)}>
              Corrigir o e-mail
            </Button>
          </>
        )}
      </TwoStepDialog>
    </>
  );
}

describe("TwoStepDialog", () => {
  it("names the step, moves focus to its first control, and announces it", async () => {
    render(<ContactChange />);
    await userEvent.click(screen.getByRole("button", { name: "Alterar e-mail" }));

    expect(screen.getByRole("dialog", { name: "Alterar e-mail" })).toBeInTheDocument();
    expect(screen.queryByText("Passo 2 de 2")).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    expect(screen.getByRole("dialog", { name: "Confirme o novo e-mail" })).toHaveAccessibleDescription(
      "Digite o código.",
    );
    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Código de 6 dígitos" })).toHaveFocus(),
    );
    expect(screen.getByText("Passo 2 de 2")).toHaveAttribute("aria-live", "polite");
  });

  it("goes back to the first step and can be closed in any step", async () => {
    render(<ContactChange />);
    await userEvent.click(screen.getByRole("button", { name: "Alterar e-mail" }));
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    await userEvent.click(screen.getByRole("button", { name: "Corrigir o e-mail" }));

    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Novo e-mail" })).toHaveFocus(),
    );
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Alterar e-mail" })).toHaveFocus();
  });
});
