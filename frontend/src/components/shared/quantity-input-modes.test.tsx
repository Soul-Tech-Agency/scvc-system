import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";

import type { DecimalFieldValue, DecimalQuantityValue, NumberFieldValue } from "@/lib/form-schemas";
import type { DoseUnit } from "@/lib/units";
import { setViewportWidth } from "@/test/match-media";

import { QuantityInput } from "./quantity-input";

function Dose({ initial = "ml" as DoseUnit }) {
  const [value, setValue] = useState<NumberFieldValue>(null);
  const [unit, setUnit] = useState<DoseUnit>(initial);
  return (
    <>
      <QuantityInput
        aria-label="Dose"
        value={value}
        onChange={setValue}
        unit={unit}
        units={["ml", "L"]}
        onUnitChange={setUnit}
      />
      <output>{JSON.stringify(value)}</output>
    </>
  );
}

function Discount({ initial = null }: { initial?: DecimalFieldValue }) {
  const [value, setValue] = useState<DecimalFieldValue>(initial);
  return (
    <>
      <QuantityInput aria-label="Peso do desconto" base="kg" decimals={3} value={value} onChange={setValue} />
      <output>{JSON.stringify(value)}</output>
    </>
  );
}

const UNITS = [
  { value: "unit", label: "Unidade" },
  { value: "bag", label: "Saco" },
  { value: "meter", label: "Metro" },
];

function Request({
  initial = { quantity: null, unit: null },
  stackOnPhone,
}: {
  initial?: DecimalQuantityValue;
  stackOnPhone?: boolean;
}) {
  const [value, setValue] = useState<DecimalQuantityValue>(initial);
  return (
    <>
      <QuantityInput
        aria-label="Quantidade"
        base="decimal"
        units={UNITS}
        stackOnPhone={stackOnPhone}
        value={value}
        onChange={setValue}
      />
      <output>{JSON.stringify(value)}</output>
    </>
  );
}

const output = () => screen.getByRole("status");

describe("QuantityInput for doses", () => {
  it("types whole milliliters and keeps the value when the unit becomes liters", async () => {
    render(<Dose />);
    const input = screen.getByRole("textbox", { name: "Dose" });

    await userEvent.type(input, "2500");
    expect(output()).toHaveTextContent("2500");
    expect(input).toHaveAttribute("inputmode", "numeric");

    await userEvent.click(screen.getByRole("combobox", { name: "Unidade" }));
    await userEvent.click(screen.getByRole("option", { name: "L" }));

    expect(input).toHaveValue("2,5");
    expect(output()).toHaveTextContent("2500");
  });

  it("refuses a fraction of a milliliter", async () => {
    render(<Dose />);

    await userEvent.type(screen.getByRole("textbox", { name: "Dose" }), "2,5");

    expect(output()).toHaveTextContent('{"invalid":"Use um número inteiro."}');
  });
});

describe("QuantityInput for a weight in kilograms with decimals", () => {
  it("keeps the decimal string with a point, never rounded", async () => {
    render(<Discount />);
    const input = screen.getByRole("textbox", { name: "Peso do desconto" });

    await userEvent.type(input, "857,5");

    expect(output()).toHaveTextContent('"857.5"');
    expect(input).toHaveAttribute("inputmode", "decimal");
    expect(screen.getByText("kg")).toBeInTheDocument();
  });

  it("refuses a fourth decimal place with its message", async () => {
    render(<Discount />);

    await userEvent.type(screen.getByRole("textbox", { name: "Peso do desconto" }), "1,2345");

    expect(output()).toHaveTextContent('{"invalid":"Use até 3 casas decimais."}');
  });

  it("shows a saved weight with a comma", () => {
    render(<Discount initial="728.875" />);

    expect(screen.getByRole("textbox", { name: "Peso do desconto" })).toHaveValue("728,875");
  });
});

describe("QuantityInput in decimal mode", () => {
  it("holds the decimal string the API takes and the unit's code", async () => {
    render(<Request />);

    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "2.5");
    await userEvent.click(screen.getByRole("combobox", { name: "Unidade" }));
    await userEvent.click(screen.getByRole("option", { name: "Metro" }));

    expect(output()).toHaveTextContent('{"quantity":"2.5","unit":"meter"}');
  });

  it("refuses a fourth decimal place and starts with no unit", async () => {
    render(<Request />);

    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "1,0005");

    expect(output()).toHaveTextContent('{"quantity":{"invalid":"Use no máximo 3 casas decimais."},"unit":null}');
  });

  it("puts the unit as the suffix of the one input group", () => {
    render(<Request />);

    const group = screen.getByRole("textbox", { name: "Quantidade" }).closest('[data-slot="input-group"]');
    expect(group).toContainElement(screen.getByRole("combobox", { name: "Unidade" }));
  });

  it("stacks the unit under the number on phones only when the screen asks", () => {
    setViewportWidth(360);
    const { unmount } = render(<Request />);
    const suffix = screen.getByRole("textbox", { name: "Quantidade" }).closest('[data-slot="input-group"]');
    expect(suffix).toContainElement(screen.getByRole("combobox", { name: "Unidade" }));
    unmount();

    render(<Request stackOnPhone />);
    const group = screen.getByRole("textbox", { name: "Quantidade" }).closest('[data-slot="input-group"]');
    expect(group).not.toContainElement(screen.getByRole("combobox", { name: "Unidade" }));
    expect(screen.getByRole("combobox", { name: "Unidade" })).toHaveClass("w-full");
  });

  it("shows a saved quantity", () => {
    render(<Request initial={{ quantity: "10", unit: "bag" }} />);

    expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveValue("10");
    expect(screen.getByRole("combobox", { name: "Unidade" })).toHaveTextContent("Saco");
  });
});
