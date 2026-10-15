import { zodResolver } from "@hookform/resolvers/zod";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Controller, useForm } from "react-hook-form";
import { describe, expect, it, vi } from "vitest";
import { z } from "zod";

import { Input } from "@/components/ui/input";
import { ApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { Form } from "./form";
import { FormField } from "./form-field";
import { SubmitButton } from "./submit-button";

const schema = z.object({ name: z.string().trim().min(1, { error: "Informe o nome." }) });
type Values = z.input<typeof schema>;

function Screen({ onSave, clear }: { onSave: (values: Values) => unknown; clear: boolean }) {
  const form = useForm<Values>({ resolver: zodResolver(schema), mode: "onTouched", defaultValues: { name: "" } });
  return (
    <Form
      form={form}
      onSubmit={async (values) => {
        await onSave(values);
        if (clear) form.reset({ name: "" });
      }}
    >
      <FormField control={form.control} name="name" label="Nome" render={({ field, controlProps }) => <Input {...field} {...controlProps} />} />
      <SubmitButton pendingLabel="Salvando…">Salvar</SubmitButton>
    </Form>
  );
}

describe("a form after a successful save", () => {
  it("ignores a resubmit of values that were just saved", async () => {
    const onSave = vi.fn();
    render(<Screen onSave={onSave} clear={false} />);
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Maria");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(onSave).toHaveBeenCalledTimes(1);
  });

  it("saves again after the person edits what was saved, on a screen that stays", async () => {
    const onSave = vi.fn();
    render(<Screen onSave={onSave} clear={false} />);
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Maria");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));

    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), " da Silva");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(2));
    expect(onSave).toHaveBeenLastCalledWith({ name: "Maria da Silva" });
  });

  it("validates an empty form after the screen cleared it for the next record (Salvar e cadastrar outro)", async () => {
    const onSave = vi.fn();
    render(<Screen onSave={onSave} clear />);
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Maria");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue(""));

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome" })).toHaveAccessibleDescription("Informe o nome."));
    expect(onSave).toHaveBeenCalledTimes(1);
  });

  it("saves the next record after the screen cleared the form (Salvar e cadastrar outro)", async () => {
    const onSave = vi.fn();
    render(<Screen onSave={onSave} clear />);
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Maria");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Maria");
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Maria");
    expect(screen.getByRole("button", { name: "Salvar" })).toBeEnabled();

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(2));
  });
});

describe("a form after a successful save, more cases", () => {
  it("saves again after a failed attempt that followed a save", async () => {
    vi.spyOn(notify, "error").mockImplementation(() => 1);
    const onSave = vi
      .fn()
      .mockResolvedValueOnce(undefined)
      .mockRejectedValueOnce(new ApiError({ status: 500, code: "internal", message: "Erro interno. Tente novamente." }))
      .mockResolvedValue(undefined);
    render(<Screen onSave={onSave} clear={false} />);
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Maria");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "!");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(2));
    await waitFor(() => expect(screen.getByRole("button", { name: "Salvar" })).toBeEnabled());

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(3));
  });

  it("ignores a resubmit after the person edits and then types the saved value back", async () => {
    const onSave = vi.fn();
    render(<Screen onSave={onSave} clear={false} />);
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Maria");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "x");
    await userEvent.keyboard("{Backspace}");

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(onSave).toHaveBeenCalledTimes(1);
  });

  it("does not take a validation failure as a save, so the next click after fixing the field goes through", async () => {
    const onSave = vi.fn();
    render(<Screen onSave={onSave} clear={false} />);
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(onSave).not.toHaveBeenCalled();
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Maria");

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
  });

  it("saves the next record that has the same name as the last one, after the screen cleared the form", async () => {
    const onSave = vi.fn();
    render(<Screen onSave={onSave} clear />);
    for (let record = 1; record <= 3; record += 1) {
      await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Maria");
      await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
      await waitFor(() => expect(onSave).toHaveBeenCalledTimes(record));
      await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue(""));
    }
  });

  it.fails("DEFECT (latent): saves again when only a file value changes, because a File has no JSON form", async () => {
    const onSave = vi.fn();
    function WithFile() {
      const form = useForm<{ name: string; file: File | null }>({ defaultValues: { name: "Maria", file: null } });
      return (
        <Form form={form} onSubmit={onSave}>
          <Controller
            control={form.control}
            name="file"
            render={({ field }) => (
              <input
                type="file"
                aria-label="Arquivo"
                onChange={(event) => field.onChange(event.target.files?.[0] ?? null)}
              />
            )}
          />
          <SubmitButton pendingLabel="Salvando…">Salvar</SubmitButton>
        </Form>
      );
    }
    render(<WithFile />);
    const input = screen.getByLabelText("Arquivo");
    await userEvent.upload(input, new File(["a"], "a.pfx"));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));

    await userEvent.upload(input, new File(["b"], "b.pfx"));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(2));
  });
});
