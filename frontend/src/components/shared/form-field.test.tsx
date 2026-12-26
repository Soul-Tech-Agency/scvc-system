import { zodResolver } from "@hookform/resolvers/zod";
import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useFieldArray, useForm, type UseFormReturn } from "react-hook-form";
import { describe, expect, it } from "vitest";
import { z } from "zod";

import { Input } from "@/components/ui/input";

import { FormField } from "./form-field";

function Harness({ error, note }: { error?: { type: string; message: string }; note?: string }) {
  const form = useForm<{ email: string }>({ defaultValues: { email: "" } });
  if (error && !form.formState.errors.email) form.setError("email", error);
  return (
    <FormField
      control={form.control}
      name="email"
      label="E-mail"
      description="Usamos para enviar o código."
      errorHint={(type) => (type === "email_in_use" ? "Se a conta é sua, use Entrar." : null)}
      note={note}
      render={({ field, controlProps }) => <Input {...controlProps} {...field} />}
    />
  );
}

describe("FormField, hints", () => {
  it("adds the hint of an error the screen names, read with the field", () => {
    render(
      <Harness error={{ type: "email_in_use", message: "Este e-mail já está em uso por outra conta." }} />,
    );

    expect(screen.getByRole("textbox", { name: "E-mail" })).toHaveAccessibleDescription(
      "Este e-mail já está em uso por outra conta. Se a conta é sua, use Entrar.",
    );
  });

  it("adds no hint to other errors", () => {
    render(<Harness error={{ type: "invalid", message: "Confira o e-mail." }} />);

    expect(screen.getByRole("textbox", { name: "E-mail" })).toHaveAccessibleDescription(
      "Confira o e-mail.",
    );
  });

  it("keeps a note after the helper", () => {
    render(<Harness note="Enviamos no máximo 5 códigos por hora." />);

    expect(screen.getByRole("textbox", { name: "E-mail" })).toHaveAccessibleDescription(
      "Usamos para enviar o código. Enviamos no máximo 5 códigos por hora.",
    );
  });
});

describe("FormField, a click elsewhere", () => {
  it("validates only when the focus has reached the next control, so a dialog never takes it", async () => {
    const focusedWhileValidating: (Element | null)[] = [];
    function Probe() {
      const form = useForm<{ email: string }>({ defaultValues: { email: "" }, mode: "onBlur" });
      return (
        <>
          <FormField
            control={form.control}
            name="email"
            label="E-mail"
            render={({ field, controlProps }) => (
              <Input
                {...controlProps}
                {...form.register("email", {
                  validate: () => {
                    focusedWhileValidating.push(document.activeElement);
                    return "Informe o e-mail.";
                  },
                })}
                onBlur={field.onBlur}
              />
            )}
          />
          <button type="button">Cancelar</button>
        </>
      );
    }
    render(<Probe />);
    await userEvent.click(screen.getByRole("textbox", { name: "E-mail" }));
    await userEvent.tab();

    expect(await screen.findByText("Informe o e-mail.")).toBeInTheDocument();
    expect(focusedWhileValidating).toEqual([screen.getByRole("button", { name: "Cancelar" })]);
  });

  it("shows the blur message only after the pointer is released, so the click lands where it was aimed", async () => {
    const schema = z.object({ name: z.string().min(1, { error: "Informe o nome." }) });
    function Required() {
      const form = useForm<{ name: string }>({
        resolver: zodResolver(schema),
        mode: "onTouched",
        defaultValues: { name: "" },
      });
      return (
        <FormField
          control={form.control}
          name="name"
          label="Nome"
          render={({ field, controlProps }) => <Input {...controlProps} {...field} />}
        />
      );
    }
    render(<Required />);
    const input = screen.getByRole("textbox", { name: "Nome" });
    act(() => input.focus());

    window.dispatchEvent(new Event("pointerdown"));
    act(() => input.blur());
    await act(() => new Promise((resolve) => setTimeout(resolve, 10)));
    expect(input).not.toHaveAttribute("aria-invalid");

    window.dispatchEvent(new Event("pointerup"));
    await waitFor(() => expect(input).toHaveAttribute("aria-invalid", "true"));
    expect(input).toHaveAccessibleDescription("Informe o nome.");
  });
});

describe("FormField, a row of a field array", () => {
  type Rows = { items: { name: string; note: string }[] };

  function RowsForm({ onForm }: { onForm: (form: UseFormReturn<Rows>) => void }) {
    const form = useForm<Rows>({
      mode: "onTouched",
      defaultValues: {
        items: [
          { name: "Soja", note: "" },
          { name: "Milho", note: "" },
        ],
      },
    });
    const rows = useFieldArray({ control: form.control, name: "items" });
    onForm(form);
    return (
      <>
        {rows.fields.map((row, index) => (
          <div key={row.id}>
            <FormField
              control={form.control}
              name={`items.${index}.name`}
              label={`Nome ${index + 1}`}
              render={({ field, controlProps }) => <Input {...controlProps} {...field} />}
            />
            <button type="button" onClick={() => rows.remove(index)}>
              {`Remover ${index + 1}`}
            </button>
          </div>
        ))}
      </>
    );
  }

  it("does not bring back the row removed by the click that took the focus from its field", async () => {
    const captured: { form: UseFormReturn<Rows> | null } = { form: null };
    render(<RowsForm onForm={(value) => (captured.form = value)} />);
    const user = userEvent.setup();

    await user.click(screen.getByRole("textbox", { name: "Nome 2" }));
    await user.keyboard("{End} safrinha");
    await user.click(screen.getByRole("button", { name: "Remover 2" }));
    await act(() => new Promise((resolve) => setTimeout(resolve, 20)));

    expect(screen.queryByRole("textbox", { name: "Nome 2" })).not.toBeInTheDocument();
    expect(captured.form?.getValues("items")).toEqual([{ name: "Soja", note: "" }]);
  });

  it("still marks a field touched when the click goes to another control of the form", async () => {
    const captured: { form: UseFormReturn<Rows> | null } = { form: null };
    render(<RowsForm onForm={(value) => (captured.form = value)} />);
    const user = userEvent.setup();

    await user.click(screen.getByRole("textbox", { name: "Nome 1" }));
    await user.click(screen.getByRole("textbox", { name: "Nome 2" }));

    await waitFor(() => expect(captured.form?.getFieldState("items.0.name").isTouched).toBe(true));
    expect(captured.form?.getValues("items")).toEqual([
      { name: "Soja", note: "" },
      { name: "Milho", note: "" },
    ]);
  });
});
