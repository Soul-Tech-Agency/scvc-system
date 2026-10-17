import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import {
  HARNESS_FILLED,
  harnessKey,
  relaxTimeouts,
  renderStepForm,
  storedHarnessDraft,
} from "@/test/step-form-harness";

import { PaymentAccountSummary } from "./payment-account-summary";
import { StepProgress } from "./step-progress";

relaxTimeouts();

const heading = (name: string) => screen.findByRole("heading", { level: 2, name });
const button = (name: string | RegExp) => screen.getByRole("button", { name });

describe("axe on the step form, with no serious or critical violation", () => {
  it("on the first step", async () => {
    renderStepForm();
    await heading("O parceiro");

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("on a step that shows its errors", async () => {
    renderStepForm();
    await heading("O parceiro");
    await userEvent.click(button("Continuar"));
    await screen.findByText("Informe o nome.");

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("on the review, with its groups and the consequence", async () => {
    renderStepForm({ defaults: HARNESS_FILLED });
    await heading("Conferir");

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("on a restored draft, with its notice and the button to start again", async () => {
    window.sessionStorage.setItem(harnessKey(), JSON.stringify(storedHarnessDraft()));
    renderStepForm();
    await heading("O valor");
    await screen.findByText("Recuperamos o que você digitou.");

    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("with the question about discarding open", async () => {
    renderStepForm();
    await heading("O parceiro");
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Pedro");
    await userEvent.click(button("Cancelar"));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });

    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    expect(within(dialog).getByRole("button", { name: "Continuar editando" })).toHaveFocus();
  });

  it("with the question about starting again open", async () => {
    window.sessionStorage.setItem(harnessKey(), JSON.stringify(storedHarnessDraft()));
    renderStepForm();
    await heading("O valor");
    await userEvent.click(button("Começar de novo"));
    await screen.findByRole("alertdialog", { name: "Começar de novo?" });

    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });

  it("sends focus into the question about discarding and back to Cancelar when the person keeps editing", async () => {
    renderStepForm();
    await heading("O parceiro");
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Pedro");
    await userEvent.click(button("Cancelar"));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(dialog).toContainElement(document.activeElement as HTMLElement);

    await userEvent.keyboard("{Escape}");

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(button("Cancelar")).toHaveFocus();
  });

  it("sends focus into the question about starting again and back to its button when the person keeps editing", async () => {
    window.sessionStorage.setItem(harnessKey(), JSON.stringify(storedHarnessDraft()));
    renderStepForm();
    await heading("O valor");
    await userEvent.click(button("Começar de novo"));
    const dialog = await screen.findByRole("alertdialog", { name: "Começar de novo?" });
    expect(dialog).toContainElement(document.activeElement as HTMLElement);

    await userEvent.click(within(dialog).getByRole("button", { name: "Continuar editando" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(button("Começar de novo")).toHaveFocus();
  });

  it("does the main flow with the keyboard alone, Enter moving forward and the buttons reached by Tab", async () => {
    const onSave = vi.fn();
    renderStepForm({ onSave });
    await heading("O parceiro");

    await userEvent.keyboard("Pedro{Tab}52998224725{Enter}");
    await heading("A conta");
    await userEvent.keyboard("{Enter}");
    await heading("O valor");
    await userEvent.keyboard("100{Enter}");
    await heading("Observações (opcional)");
    await userEvent.keyboard("{Enter}");
    await heading("Conferir");
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Conferir" })).toHaveFocus());
    for (const group of ["O parceiro", "A conta", "O valor", "Observações (opcional)"]) {
      await userEvent.tab();
      expect(button(`Editar etapa ${group}`)).toHaveFocus();
    }
    await userEvent.tab();
    expect(button("Voltar")).toHaveFocus();
    await userEvent.tab();
    expect(button("Cadastrar parceiro")).toHaveFocus();
    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
    expect(onSave.mock.calls[0][0]).toMatchObject({ name: "Pedro", document: "52998224725", amount: "100" });
  }, 30_000);

  it("on the edit page, with its sections", async () => {
    renderStepForm({ mode: "page" });
    await screen.findByRole("button", { name: "Salvar" });

    expect(await seriousAxeViolations()).toEqual([]);
  });
});

describe("axe on the pieces of the step form", () => {
  it("on the list of steps and the bar", async () => {
    const { container } = render(
      <StepProgress
        items={[
          { id: "a", name: "A compra", state: "done" },
          { id: "b", name: "Itens", state: "error" },
          { id: "c", name: "O pagamento", state: "current" },
          { id: "d", name: "Conferir", state: "todo" },
        ]}
        current={2}
        onSelect={vi.fn()}
        action={<button type="button">Cancelar</button>}
      />,
    );

    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("on a payment account, PIX and bank account", async () => {
    const { container } = render(
      <>
        <PaymentAccountSummary
          account={{
            method: "pix",
            pix: { key_type: "email", key: "Pedro@Fazenda.com.br" },
            bank_account: null,
            holder: null,
            notes: null,
            primary: true,
          }}
          partnerName="Pedro"
        />
        <PaymentAccountSummary
          account={{
            method: "bank_account",
            pix: null,
            bank_account: { bank_code: "001", branch: "0101", number: "12345-6", kind: "checking" },
            holder: { name: "Maria Souza", document: "12345678909" },
            notes: "Conta da esposa",
          }}
          partnerName="Pedro"
        />
      </>,
    );

    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});
