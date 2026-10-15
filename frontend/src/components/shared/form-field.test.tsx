import { zodResolver } from "@hookform/resolvers/zod";
import { act, render, screen, waitFor } from "@testing-library/react";
import { useForm } from "react-hook-form";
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
