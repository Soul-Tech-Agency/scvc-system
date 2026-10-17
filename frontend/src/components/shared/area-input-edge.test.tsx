import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import type { NumberFieldValue } from "@/lib/form-schemas";
import type { AreaUnit } from "@/lib/units";

import { AreaInput } from "./area-input";

function Controlled({
  initial = null,
  defaultUnit,
  onUnitChange,
  disabled,
}: {
  initial?: NumberFieldValue;
  defaultUnit?: AreaUnit;
  onUnitChange?: (unit: AreaUnit) => void;
  disabled?: boolean;
}) {
  const [value, setValue] = useState<NumberFieldValue>(initial);
  return (
    <>
      <label htmlFor="area">Área do talhão</label>
      <AreaInput
        id="area"
        value={value}
        onChange={setValue}
        defaultUnit={defaultUnit}
        onUnitChange={onUnitChange}
        disabled={disabled}
      />
      <button type="button" onClick={() => setValue(null)}>
        limpar
      </button>
      <output>{JSON.stringify(value)}</output>
    </>
  );
}

const field = () => screen.getByRole("textbox", { name: "Área do talhão" });
const valueOutput = () => document.querySelector("output");

describe("AreaInput, the edges (7.13)", () => {
  it("reads a pasted pt-BR number with a thousands separator", () => {
    render(<Controlled />);

    fireEvent.change(field(), { target: { value: "1.234,56" } });

    expect(valueOutput()).toHaveTextContent(String(123_456 * 242));
  });

  it("reads a pasted number with a dot as a decimal", () => {
    render(<Controlled />);

    fireEvent.change(field(), { target: { value: "2.5" } });

    expect(valueOutput()).toHaveTextContent("60500");
  });

  it("drops letters, signs and a second comma as they are typed", async () => {
    render(<Controlled />);

    await userEvent.type(field(), "-1a,2,5");

    expect(field()).toHaveValue("1,25");
    expect(valueOutput()).toHaveTextContent(String(125 * 242));
  });

  it("holds null and draws no echo when the field is emptied", async () => {
    render(<Controlled />);
    await userEvent.type(field(), "10");
    expect(screen.getByText(/^= /)).toBeInTheDocument();

    await userEvent.clear(field());

    expect(valueOutput()).toHaveTextContent("null");
    expect(screen.queryByText(/^= /)).not.toBeInTheDocument();
  });

  it("clears the text when the form clears the value", async () => {
    render(<Controlled initial={2_420_000} />);
    expect(field()).toHaveValue("100");

    await userEvent.click(screen.getByRole("button", { name: "limpar" }));

    expect(field()).toHaveValue("");
  });

  it("holds zero as zero, for the schema to refuse, and draws no echo", async () => {
    render(<Controlled />);

    await userEvent.type(field(), "0");

    expect(valueOutput()).toHaveTextContent("0");
    expect(screen.queryByText(/^= /)).not.toBeInTheDocument();
  });

  it("turns a number that is fine in hectares into a decimals error in alqueires, and back, without changing the typed text", async () => {
    render(<Controlled defaultUnit="hectare" />);
    await userEvent.type(field(), "0,1234");
    expect(valueOutput()).toHaveTextContent("1234");

    await userEvent.click(screen.getByRole("combobox", { name: "Unidade da área ha" }));
    await userEvent.click(screen.getByRole("option", { name: /^alq\. paulista/ }));

    expect(field()).toHaveValue("0,1234");
    expect(valueOutput()).toHaveTextContent("Use até 2 casas decimais em alqueires.");

    await userEvent.click(screen.getByRole("combobox", { name: "Unidade da área alq. paulista" }));
    await userEvent.click(screen.getByRole("option", { name: /^ha/ }));

    expect(field()).toHaveValue("0,1234");
    expect(valueOutput()).toHaveTextContent("1234");
  });

  it("tells the screen when the unit changes", async () => {
    const onUnitChange = vi.fn();
    render(<Controlled onUnitChange={onUnitChange} />);

    await userEvent.click(screen.getByRole("combobox", { name: "Unidade da área alq. paulista" }));
    await userEvent.click(screen.getByRole("option", { name: /^alq\. mineiro/ }));

    expect(onUnitChange).toHaveBeenCalledWith("alqueire_mineiro");
  });

  it("starts on the unit the screen asks for", () => {
    render(<Controlled defaultUnit="alqueire_mineiro" />);

    expect(screen.getByRole("combobox", { name: "Unidade da área alq. mineiro" })).toBeInTheDocument();
  });

  it("disables the text and the unit together", () => {
    render(<Controlled disabled initial={242} />);

    expect(field()).toBeDisabled();
    expect(screen.getByRole("combobox", { name: /^Unidade da área/ })).toBeDisabled();
  });

  it("lists the three units in the order of the design system, each with its name and size", async () => {
    render(<Controlled />);

    await userEvent.click(screen.getByRole("combobox", { name: /^Unidade da área/ }));

    const options = screen.getAllByRole("option").map((option) => option.textContent?.replaceAll(" ", " "));
    expect(options).toEqual([
      "hahectare",
      "alq. paulistaalqueire paulista, o alqueirinho (2,42 ha)",
      "alq. mineiroalqueire mineiro, o alqueirão (4,84 ha)",
    ]);
  });
});
