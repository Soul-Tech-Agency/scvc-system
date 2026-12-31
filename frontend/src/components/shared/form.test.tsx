import { zodResolver } from "@hookform/resolvers/zod";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useForm } from "react-hook-form";
import { describe, expect, it, vi } from "vitest";
import { z } from "zod";

import { ApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { Form } from "./form";
import { FormActions } from "./form-actions";
import { FormField } from "./form-field";
import { Input } from "@/components/ui/input";

const schema = z.object({
  name: z.string().trim().min(1, { error: "Informe o nome." }),
  nickname: z.string(),
});

type Values = z.input<typeof schema>;

function TestForm({
  onSubmit,
  onCancel = () => undefined,
  errorSummary = false,
  submitDisabled,
  submitDescribedBy,
}: {
  onSubmit: (values: z.output<typeof schema>) => unknown;
  onCancel?: () => void;
  errorSummary?: boolean;
  submitDisabled?: boolean;
  submitDescribedBy?: string;
}) {
  const form = useForm<Values, unknown, z.output<typeof schema>>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: { name: "", nickname: "" },
  });
  return (
    <Form form={form} onSubmit={onSubmit} errorSummary={errorSummary}>
      <FormField
        control={form.control}
        name="name"
        label="Nome"
        description="Como aparece nas notas."
        render={({ field, controlProps }) => <Input {...field} {...controlProps} />}
      />
      <FormField
        control={form.control}
        name="nickname"
        label="Apelido"
        optional
        render={({ field, controlProps }) => <Input {...field} {...controlProps} />}
      />
      <FormActions
        submitLabel="Salvar"
        pendingLabel="Salvando…"
        onCancel={onCancel}
        submitDisabled={submitDisabled}
        submitDescribedBy={submitDescribedBy}
      />
      <p id="why-disabled">Você não tem permissão para ver os produtos.</p>
    </Form>
  );
}

describe("FormField", () => {
  it("ties the label, the optional mark, and the helper to the control", () => {
    render(<TestForm onSubmit={vi.fn()} />);

    const name = screen.getByRole("textbox", { name: "Nome" });
    expect(name).toHaveAttribute("aria-required", "true");
    expect(name).toHaveAccessibleDescription("Como aparece nas notas.");
    expect(screen.getByRole("textbox", { name: "Apelido (opcional)" })).not.toHaveAttribute(
      "aria-required",
    );
  });

  it("replaces the helper with the error and marks the control invalid", async () => {
    render(<TestForm onSubmit={vi.fn()} />);
    const name = screen.getByRole("textbox", { name: "Nome" });

    await userEvent.click(name);
    await userEvent.tab();

    expect(name).toHaveAttribute("aria-invalid", "true");
    expect(name).toHaveAccessibleDescription("Informe o nome.");
    expect(name.closest("[data-slot='field']")?.className).not.toContain("text-destructive");
    expect(screen.queryByText("Como aparece nas notas.")).not.toBeInTheDocument();
  });
});

describe("Form", () => {
  it("focuses the first invalid control on submit and does not call the API", async () => {
    const onSubmit = vi.fn();
    render(<TestForm onSubmit={onSubmit} errorSummary />);

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveFocus();
    expect(screen.getByText("Corrija os campos marcados para continuar.")).toBeInTheDocument();
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("disables the form and shows the pending label while saving, and never submits twice", async () => {
    let finish: () => void = () => undefined;
    const onSubmit = vi.fn(
      () => new Promise<void>((resolve) => {
        finish = resolve;
      }),
    );
    render(<TestForm onSubmit={onSubmit} />);
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "João");

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const pending = await screen.findByRole("button", { name: "Salvando…" });
    expect(pending).toBeDisabled();
    expect(screen.getByRole("textbox", { name: "Nome" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Cancelar" })).toBeDisabled();
    await userEvent.click(pending);
    expect(onSubmit).toHaveBeenCalledTimes(1);
    expect(onSubmit).toHaveBeenCalledWith({ name: "João", nickname: "" });

    finish();
    expect(await screen.findByRole("button", { name: "Salvar" })).toBeEnabled();
  });

  it("puts a 422 invalid on its field and focuses it", async () => {
    const onSubmit = vi.fn().mockRejectedValue(
      new ApiError({
        status: 422,
        code: "invalid",
        message: "Este nome já está em uso.",
        field: "name",
      }),
    );
    render(<TestForm onSubmit={onSubmit} />);
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "João");

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const name = screen.getByRole("textbox", { name: "Nome" });
    await waitFor(() => expect(name).toHaveFocus());
    expect(name).toHaveAccessibleDescription("Este nome já está em uso.");
  });

  it("shows a 422 invalid for a field the form does not have in the form's alert", async () => {
    const onSubmit = vi.fn().mockRejectedValue(
      new ApiError({ status: 422, code: "invalid", message: "Confira a companhia.", field: "company" }),
    );
    render(<TestForm onSubmit={onSubmit} />);
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "João");

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("Confira a companhia.");
  });

  it("shows any other API error in a toast", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const onSubmit = vi.fn().mockRejectedValue(
      new ApiError({ status: 409, code: "conflict", message: "Já existe um parceiro com este documento." }),
    );
    render(<TestForm onSubmit={onSubmit} />);
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "João");

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() =>
      expect(toast).toHaveBeenCalledWith("Já existe um parceiro com este documento."),
    );
  });
});

describe("FormActions", () => {
  it("ties the submit button to the text the screen names", () => {
    render(<TestForm onSubmit={vi.fn()} submitDisabled submitDescribedBy="why-disabled" />);

    const submit = screen.getByRole("button", { name: "Salvar" });
    expect(submit).toBeDisabled();
    expect(submit).toHaveAccessibleDescription("Você não tem permissão para ver os produtos.");
  });

  it("describes the submit button with nothing by default", () => {
    render(<TestForm onSubmit={vi.fn()} />);

    expect(screen.getByRole("button", { name: "Salvar" })).not.toHaveAttribute("aria-describedby");
  });

  it("cancels at once when nothing was typed", async () => {
    const onCancel = vi.fn();
    render(<TestForm onSubmit={vi.fn()} onCancel={onCancel} />);

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it("asks before discarding what was typed", async () => {
    const onCancel = vi.fn();
    render(<TestForm onSubmit={vi.fn()} onCancel={onCancel} />);
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "João");

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    const dialog = screen.getByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(dialog).toHaveAccessibleDescription("O que você digitou será perdido.");
    await userEvent.click(screen.getByRole("button", { name: "Continuar editando" }));
    expect(onCancel).not.toHaveBeenCalled();

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await userEvent.click(screen.getByRole("button", { name: "Descartar" }));
    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it("keeps the submit disabled when the screen asks, and enables it otherwise", async () => {
    const onSubmit = vi.fn();
    const { rerender } = render(<TestForm onSubmit={onSubmit} submitDisabled />);
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "João");

    const submit = screen.getByRole("button", { name: "Salvar" });
    expect(submit).toBeDisabled();
    await userEvent.click(submit);
    expect(onSubmit).not.toHaveBeenCalled();
    expect(screen.getByRole("button", { name: "Cancelar" })).toBeEnabled();

    rerender(<TestForm onSubmit={onSubmit} submitDisabled={false} />);
    expect(screen.getByRole("button", { name: "Salvar" })).toBeEnabled();
  });
});

describe("Form, after a save that stays on the page", () => {
  it("does not send the same values again until something changes", async () => {
    const onSubmit = vi.fn();
    render(<TestForm onSubmit={onSubmit} />);
    const name = screen.getByRole("textbox", { name: "Nome" });
    await userEvent.type(name, "João");

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalledTimes(1));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(onSubmit).toHaveBeenCalledTimes(1);

    await userEvent.type(name, " da Silva");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalledTimes(2));
  });
});
