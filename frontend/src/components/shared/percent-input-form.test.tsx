import { zodResolver } from "@hookform/resolvers/zod";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useForm } from "react-hook-form";
import { describe, expect, it, vi } from "vitest";
import { z } from "zod";

import { percentSchema, type PercentFieldValue } from "@/lib/form-schemas";

import { FormField } from "./form-field";
import { Form } from "./form";
import { PercentInput } from "./percent-input";
import { SubmitButton } from "./submit-button";

const RANGE = "Informe um percentual maior que 0 e até 100, com até 2 casas decimais.";

const schema = z.object({ rate: percentSchema() });
type Values = { rate: PercentFieldValue };

function RateForm({
  onSave,
  defaultRate = null,
}: {
  onSave: (values: z.output<typeof schema>) => void;
  defaultRate?: PercentFieldValue;
}) {
  const form = useForm<Values, unknown, z.output<typeof schema>>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: { rate: defaultRate },
  });
  return (
    <Form form={form} onSubmit={onSave}>
      <FormField
        control={form.control}
        name="rate"
        label="Percentual"
        render={({ field, controlProps }) => (
          <PercentInput {...controlProps} value={field.value} onChange={field.onChange} onBlur={field.onBlur} />
        )}
      />
      <button type="button" onClick={() => form.reset({ rate: "2.50" })}>
        Carregar 2,50
      </button>
      <SubmitButton pendingLabel="Salvando…">Salvar</SubmitButton>
    </Form>
  );
}

const field = () => screen.getByRole("textbox", { name: "Percentual" });

describe("PercentInput in a form", () => {
  it("has a label, and is described by the message of its error", async () => {
    render(<RateForm onSave={vi.fn()} />);

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(field()).toHaveAccessibleDescription("Informe o percentual."));
    expect(field()).toBeInvalid();
    expect(screen.getByLabelText("Percentual")).toBe(field());
  });

  it.each([
    ["0", RANGE],
    ["0,00", RANGE],
    ["100,01", RANGE],
    ["1,633", RANGE],
    ["1.000", RANGE],
  ])("refuses %s with the API's own sentence and never sends it", async (typed, message) => {
    const onSave = vi.fn();
    render(<RateForm onSave={onSave} />);

    await userEvent.type(field(), typed);
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(field()).toHaveAccessibleDescription(message));
    expect(onSave).not.toHaveBeenCalled();
    expect(field()).toHaveValue(typed.replace(".", ","));
  });

  it.each([
    ["1,63", "1.63"],
    ["0,5", "0.50"],
    ["0,01", "0.01"],
    ["100", "100.00"],
    ["20,", "20.00"],
  ])("sends %s as the decimal string %s", async (typed, sent) => {
    const onSave = vi.fn();
    render(<RateForm onSave={onSave} />);

    await userEvent.type(field(), typed);
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(onSave).toHaveBeenCalledTimes(1));
    expect(onSave.mock.calls[0][0]).toEqual({ rate: sent });
  });

  it("clears its message once the third decimal place is taken out", async () => {
    render(<RateForm onSave={vi.fn()} />);
    await userEvent.type(field(), "1,633");
    await userEvent.tab();
    await waitFor(() => expect(field()).toHaveAccessibleDescription(RANGE));

    await userEvent.click(field());
    await userEvent.keyboard("{End}{Backspace}");

    await waitFor(() => expect(field()).not.toHaveAccessibleDescription(RANGE));
    expect(field()).toHaveValue("1,63");
  });

  it("shows the rate the form is loaded with, and the one a reset brings", async () => {
    render(<RateForm onSave={vi.fn()} defaultRate="1.63" />);
    expect(field()).toHaveValue("1,63");

    await userEvent.click(screen.getByRole("button", { name: "Carregar 2,50" }));

    expect(field()).toHaveValue("2,50");
  });

  it("is disabled with the form while it saves, and is a text field with the decimal keyboard", async () => {
    render(<RateForm onSave={() => new Promise(() => undefined)} />);

    expect(field()).toHaveAttribute("type", "text");
    expect(field()).toHaveAttribute("inputmode", "decimal");
    await userEvent.type(field(), "1,5");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(field()).toBeDisabled());
  });
});
