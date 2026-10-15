import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";

import type { NumberFieldValue } from "@/lib/form-schemas";
import type { QuantityBase, QuantityUnit } from "@/lib/units";

import { QuantityInput } from "./quantity-input";

function Controlled({
  initial = null,
  unit: initialUnit,
  units,
  base,
}: {
  initial?: NumberFieldValue;
  unit: QuantityUnit;
  units?: QuantityUnit[];
  base?: QuantityBase;
}) {
  const [value, setValue] = useState<NumberFieldValue>(initial);
  const [unit, setUnit] = useState(initialUnit);
  return (
    <>
      <QuantityInput
        aria-label="Quantidade"
        value={value}
        onChange={setValue}
        unit={unit}
        units={units}
        onUnitChange={setUnit}
        base={base}
      />
      <output>{JSON.stringify(value)}</output>
    </>
  );
}

const output = () => screen.getByRole("status");

describe("QuantityInput", () => {
  it("turns kilograms into grams with a decimal comma", async () => {
    render(<Controlled unit="kg" />);

    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "12,5");

    expect(output()).toHaveTextContent("12500");
    expect(screen.getByText("kg")).toBeInTheDocument();
  });

  it("turns sacas into grams", async () => {
    render(<Controlled unit="sc" />);

    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "200,5");

    expect(output()).toHaveTextContent("12030000");
  });

  it("reports too many decimals with the unit's message", async () => {
    render(<Controlled unit="sc" />);

    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "1,234");

    expect(output()).toHaveTextContent('{"invalid":"Use até 2 casas decimais."}');
  });

  it("takes only whole units for un", async () => {
    render(<Controlled unit="un" />);
    const input = screen.getByRole("textbox", { name: "Quantidade" });

    await userEvent.type(input, "40");
    expect(output()).toHaveTextContent("40");
    expect(input).toHaveAttribute("inputmode", "numeric");

    await userEvent.type(input, ",5");
    expect(output()).toHaveTextContent('{"invalid":"Use um número inteiro."}');
  });

  it("keeps whole kilograms for a ticket weight, with no unit choice", async () => {
    render(<Controlled unit="kg" units={["kg", "sc"]} base="kg" />);
    const input = screen.getByRole("textbox", { name: "Quantidade" });

    await userEvent.type(input, "12500");
    expect(output()).toHaveTextContent("12500");
    expect(screen.queryByRole("combobox", { name: "Unidade" })).not.toBeInTheDocument();

    await userEvent.type(input, ",5");
    expect(output()).toHaveTextContent('{"invalid":"Use um número inteiro de quilos."}');
  });

  it("strips what it does not need from a paste", async () => {
    render(<Controlled unit="kg" />);
    const input = screen.getByRole("textbox", { name: "Quantidade" });

    await userEvent.click(input);
    await userEvent.paste("12.500 kg");

    expect(input).toHaveValue("12.500");
    expect(output()).toHaveTextContent("12500000");
  });

  it("shows a value from the API in the unit and converts it when the unit changes", async () => {
    render(<Controlled unit="sc" units={["sc", "kg"]} initial={12_000_000} />);
    const input = screen.getByRole("textbox", { name: "Quantidade" });
    expect(input).toHaveValue("200,00");

    await userEvent.click(screen.getByRole("combobox", { name: "Unidade" }));
    await userEvent.click(screen.getByRole("option", { name: "kg" }));

    expect(input).toHaveValue("12000");
    expect(output()).toHaveTextContent("12000000");
  });

  it("empties to null", async () => {
    render(<Controlled unit="kg" initial={1_000} />);

    await userEvent.clear(screen.getByRole("textbox", { name: "Quantidade" }));

    expect(output()).toHaveTextContent("null");
  });
});

describe("QuantityInput in dark mode", () => {
  it("does not tint the unit select a second time inside the field", () => {
    render(<Controlled unit="sc" units={["sc", "kg"]} />);

    expect(screen.getByRole("combobox", { name: "Unidade" })).toHaveClass(
      "dark:bg-transparent",
      "dark:hover:bg-transparent",
    );
  });
});
