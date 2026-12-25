import { zodResolver } from "@hookform/resolvers/zod";
import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useForm } from "react-hook-form";
import { describe, expect, it, vi } from "vitest";
import { z } from "zod";

import { Form } from "@/components/shared/form";
import { renderWithProviders } from "@/test/render";

import type { InstallmentInput } from "../lib/installments";
import { installmentIssues } from "../schemas/installments-schema";
import { InstallmentsField, InstallmentsTable } from "./installments-field";

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Host = { installments: InstallmentInput[] };

function hostSchema(total: number) {
  return z.object({ installments: z.array(z.custom<InstallmentInput>()) }).superRefine((values, context) => {
    for (const issue of installmentIssues(values.installments, total)) {
      context.addIssue({ code: "custom", message: issue.message, path: ["installments", ...issue.path] });
    }
  });
}

function HostForm({
  total,
  initial,
  onSubmit,
  automatic = true,
}: {
  total: number;
  initial: InstallmentInput[];
  onSubmit: (values: Host) => void;
  automatic?: boolean;
}) {
  const form = useForm<Host>({
    resolver: zodResolver(hostSchema(total)),
    mode: "onTouched",
    defaultValues: { installments: initial },
  });
  return (
    <Form form={form} onSubmit={onSubmit} warnOnLeave={false}>
      <InstallmentsField expectedTotal={total} defaultDueOn="2026-11-10" initialAutomatic={automatic} />
      <button type="submit">Salvar</button>
    </Form>
  );
}

function shown(pattern: RegExp): HTMLElement {
  return screen.getByText(pattern, { ignore: "[role=status], script, style" });
}

function text(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

describe("InstallmentsField", () => {
  it("starts with one parcela that follows the total and the default date", async () => {
    const submit = vi.fn();
    renderWithProviders(<HostForm total={2_196_000} initial={[{ due_on: "", amount: null }]} onSubmit={submit} />);

    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("21.960,00"),
    );
    expect(screen.getByRole("textbox", { name: "Vencimento da parcela 1" })).toHaveValue("10/11/2026");
    expect(screen.queryByRole("button", { name: "Remover a parcela 1" })).not.toBeInTheDocument();
    expect(text(shown(/^Soma das parcelas/))).toBe("Soma das parcelas: R$ 21.960,00 de R$ 21.960,00");

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() =>
      expect(submit).toHaveBeenCalledWith({ installments: [{ due_on: "2026-11-10", amount: 2_196_000 }] }),
    );
  });

  it("divides the total into equal parcelas and moves the focus to the first", async () => {
    renderWithProviders(<HostForm total={1_000} initial={[{ due_on: "", amount: null }]} onSubmit={vi.fn()} />);
    const count = screen.getByRole("textbox", { name: "Dividir em" });
    await userEvent.clear(count);
    await userEvent.type(count, "3");
    await userEvent.click(screen.getByRole("button", { name: "Dividir" }));

    await waitFor(() => expect(screen.getByRole("textbox", { name: "Vencimento da parcela 1" })).toHaveFocus());
    expect(screen.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("3,34");
    expect(screen.getByRole("textbox", { name: "Valor da parcela 3" })).toHaveValue("3,33");
    expect(screen.getByRole("textbox", { name: "Vencimento da parcela 3" })).toHaveValue("09/01/2027");
    expect(screen.getByRole("button", { name: "Remover a parcela 3" })).toBeInTheDocument();
  });

  it("checks the generator before dividing", async () => {
    renderWithProviders(<HostForm total={1_000} initial={[{ due_on: "", amount: null }]} onSubmit={vi.fn()} />);
    const count = screen.getByRole("textbox", { name: "Dividir em" });
    await userEvent.clear(count);
    await userEvent.type(count, "61");
    await userEvent.clear(screen.getByRole("textbox", { name: "A cada" }));
    await userEvent.click(screen.getByRole("button", { name: "Dividir" }));
    expect(screen.getByText("Use de 1 a 60 parcelas.")).toBeInTheDocument();
    expect(screen.getByText("Informe o intervalo em dias.")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Valor da parcela 2" })).not.toBeInTheDocument();
  });

  it("adds a parcela with what is missing, says what is over, and removes a row", async () => {
    renderWithProviders(
      <HostForm
        total={1_000}
        initial={[{ due_on: "2026-11-10", amount: 600 }]}
        automatic={false}
        onSubmit={vi.fn()}
      />,
    );
    expect(text(shown(/^Faltam/))).toBe("Faltam R$ 4,00 para fechar o valor.");

    await userEvent.click(screen.getByRole("button", { name: "Adicionar parcela" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Vencimento da parcela 2" })).toHaveFocus());
    expect(screen.getByRole("textbox", { name: "Valor da parcela 2" })).toHaveValue("4,00");
    expect(screen.getByRole("textbox", { name: "Vencimento da parcela 2" })).toHaveValue("10/12/2026");
    expect(text(shown(/^Soma das parcelas/))).toBe("Soma das parcelas: R$ 10,00 de R$ 10,00");

    await userEvent.type(screen.getByRole("textbox", { name: "Valor da parcela 2" }), "4000");
    expect(text(shown(/^Passam/))).toBe("Passam R$ 36,00 do valor.");

    await userEvent.click(screen.getByRole("button", { name: "Remover a parcela 2" }));
    expect(screen.queryByRole("textbox", { name: "Valor da parcela 2" })).not.toBeInTheDocument();
  });

  it("focuses the sum line and asks for the right sum on submit", async () => {
    const submit = vi.fn();
    renderWithProviders(
      <HostForm
        total={1_000}
        initial={[{ due_on: "2026-11-10", amount: 600 }]}
        automatic={false}
        onSubmit={submit}
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const message = await screen.findByText(/A soma das parcelas deve ser igual a/);
    expect(text(message)).toBe("A soma das parcelas deve ser igual a R$ 10,00.");
    await waitFor(() => expect(shown(/^Faltam/).parentElement).toHaveFocus());
    expect(submit).not.toHaveBeenCalled();
  });

  it("puts the rows in due-date order when a date loses focus", async () => {
    renderWithProviders(
      <HostForm
        total={300}
        initial={[
          { due_on: "2026-11-10", amount: 100 },
          { due_on: "2026-12-10", amount: 200 },
        ]}
        automatic={false}
        onSubmit={vi.fn()}
      />,
    );
    const second = screen.getByRole("textbox", { name: "Vencimento da parcela 2" });
    await userEvent.clear(second);
    await userEvent.type(second, "01102026");
    await userEvent.tab();
    await userEvent.tab();

    await waitFor(() =>
      expect(screen.getByRole("textbox", { name: "Vencimento da parcela 1" })).toHaveValue("01/10/2026"),
    );
    expect(screen.getByRole("textbox", { name: "Valor da parcela 1" })).toHaveValue("2,00");
    expect(screen.getByRole("textbox", { name: "Valor da parcela 2" })).toHaveValue("1,00");
  });
});

describe("InstallmentsTable", () => {
  it("shows the parcelas read-only", () => {
    renderWithProviders(
      <InstallmentsTable installments={[{ number: 1, due_on: "2026-11-02", amount: 184_000 }]} caption="Parcelas da conta" />,
    );
    const table = screen.getByRole("table", { name: "Parcelas da conta" });
    expect(within(table).getByText("02/11/2026")).toBeInTheDocument();
    expect(within(table).queryByRole("textbox")).not.toBeInTheDocument();
  });
});
