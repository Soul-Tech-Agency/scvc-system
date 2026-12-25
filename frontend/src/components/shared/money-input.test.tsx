import { zodResolver } from "@hookform/resolvers/zod";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { useForm } from "react-hook-form";
import { describe, expect, it, vi } from "vitest";
import { z } from "zod";

import { isInvalidNumber, moneySchema, type NumberFieldValue } from "@/lib/form-schemas";

import { Form } from "./form";
import { FormField } from "./form-field";
import { MoneyInput } from "./money-input";
import { SubmitButton } from "./submit-button";

function Controlled({ initial = null, suffix }: { initial?: number | null; suffix?: string }) {
  const [value, setValue] = useState<NumberFieldValue>(initial);
  return (
    <>
      <MoneyInput aria-label="Valor" value={value} onChange={setValue} suffix={suffix} />
      <output>{value === null ? "vazio" : isInvalidNumber(value) ? value.invalid : value}</output>
    </>
  );
}

describe("MoneyInput", () => {
  it("fills from the right and keeps integer cents", async () => {
    render(<Controlled />);
    const input = screen.getByRole("textbox", { name: "Valor" });

    await userEvent.type(input, "12345");

    expect(input).toHaveValue("123,45");
    expect(screen.getByRole("status")).toHaveTextContent("12345");
    expect(input).toHaveAttribute("inputmode", "numeric");
  });

  it("removes the last digit with Backspace and empties when no digit is left", async () => {
    render(<Controlled initial={123} />);
    const input = screen.getByRole("textbox", { name: "Valor" });

    await userEvent.click(input);
    await userEvent.type(input, "{Backspace}");
    expect(input).toHaveValue("0,12");
    await userEvent.type(input, "{Backspace}{Backspace}");

    expect(input).toHaveValue("");
    expect(screen.getByRole("status")).toHaveTextContent("vazio");
  });

  it.each([
    ["1.234,56", "1.234,56", "123456"],
    ["1234.56", "1.234,56", "123456"],
    ["R$ 1.234", "1.234,00", "123400"],
  ])("reads a pasted %s", async (pasted, shown, cents) => {
    render(<Controlled />);
    const input = screen.getByRole("textbox", { name: "Valor" });

    await userEvent.click(input);
    await userEvent.paste(pasted);

    expect(input).toHaveValue(shown);
    expect(screen.getByRole("status")).toHaveTextContent(cents);
  });

  it("keeps the cap exactly", async () => {
    render(<Controlled />);
    const input = screen.getByRole("textbox", { name: "Valor" });

    await userEvent.click(input);
    await userEvent.paste("100.000.000.000,00");

    expect(input).toHaveValue("100.000.000.000,00");
    expect(screen.getByRole("status")).toHaveTextContent("10000000000000");
  });

  it("refuses a pasted value the browser can not keep", async () => {
    render(<Controlled />);
    const input = screen.getByRole("textbox", { name: "Valor" });

    await userEvent.click(input);
    await userEvent.paste("100.000.000.000.000,00");

    expect(input).toHaveValue("100.000.000.000.000,00");
    expect(screen.getByRole("status")).toHaveTextContent("Informe um valor de até R$ 100.000.000.000,00.");
  });

  it("keeps the cap and shows the message when typing past it, and recovers on Backspace", async () => {
    render(<Controlled initial={10_000_000_000_000} />);
    const input = screen.getByRole("textbox", { name: "Valor" });

    await userEvent.click(input);
    await userEvent.type(input, "1");

    expect(input).toHaveValue("100.000.000.000,00");
    expect(screen.getByRole("status")).toHaveTextContent("Informe um valor de até R$ 100.000.000.000,00.");

    await userEvent.type(input, "{Backspace}");

    expect(input).toHaveValue("10.000.000.000,00");
    expect(screen.getByRole("status")).toHaveTextContent("1000000000000");
  });

  it("shows the cap message for a pasted value above it", async () => {
    render(<Controlled />);
    const input = screen.getByRole("textbox", { name: "Valor" });

    await userEvent.click(input);
    await userEvent.paste("100.000.000.000,01");

    expect(screen.getByRole("status")).toHaveTextContent("Informe um valor de até R$ 100.000.000.000,00.");
  });

  it("shows the R$ prefix and a rate suffix", () => {
    render(<Controlled initial={12_100} suffix="por saca" />);

    expect(screen.getByText("R$")).toBeInTheDocument();
    expect(screen.getByText("por saca")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Valor" })).toHaveValue("121,00");
  });
});

const schema = z.object({ amount: moneySchema() });

function MoneyForm({ onSubmit }: { onSubmit: (values: z.output<typeof schema>) => void }) {
  const form = useForm<z.input<typeof schema>, unknown, z.output<typeof schema>>({
    resolver: zodResolver(schema),
    defaultValues: { amount: null },
  });
  return (
    <Form form={form} onSubmit={onSubmit}>
      <FormField
        control={form.control}
        name="amount"
        label="Valor"
        render={({ field, controlProps }) => (
          <MoneyInput {...field} {...controlProps} />
        )}
      />
      <SubmitButton pendingLabel="Salvando…">Salvar</SubmitButton>
    </Form>
  );
}

describe("MoneyInput in a form", () => {
  it("asks for a value, focuses the field, and submits cents", async () => {
    const onSubmit = vi.fn();
    render(<MoneyForm onSubmit={onSubmit} />);

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const input = screen.getByRole("textbox", { name: "Valor" });
    expect(input).toHaveFocus();
    expect(input).toHaveAccessibleDescription("Informe um valor.");

    await userEvent.type(input, "5000");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(onSubmit).toHaveBeenCalledWith({ amount: 5000 });
  });

  it("says a value is too large under the field and does not submit it", async () => {
    const onSubmit = vi.fn();
    render(<MoneyForm onSubmit={onSubmit} />);
    const input = screen.getByRole("textbox", { name: "Valor" });

    await userEvent.click(input);
    await userEvent.paste("99999999999999999");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(onSubmit).not.toHaveBeenCalled();
    expect(input).toHaveFocus();
    expect(input).toHaveAccessibleDescription("Informe um valor de até R$ 100.000.000.000,00.");
  });
});
