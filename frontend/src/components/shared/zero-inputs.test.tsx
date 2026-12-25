import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import type { DecimalFieldValue, DecimalQuantityValue, NumberFieldValue, PercentFieldValue } from "@/lib/form-schemas";

import { AreaInput } from "./area-input";
import { MoneyInput } from "./money-input";
import { PercentInput } from "./percent-input";
import { QuantityInput } from "./quantity-input";

function Money({ initial = 0 }: { initial?: number }) {
  const [value, setValue] = useState<NumberFieldValue>(initial);
  return <MoneyInput aria-label="Campo" value={value} onChange={setValue} />;
}

function Sacks() {
  const [value, setValue] = useState<NumberFieldValue>(0);
  return <QuantityInput aria-label="Campo" value={value} onChange={setValue} unit="sc" />;
}

function KgDecimal() {
  const [value, setValue] = useState<DecimalFieldValue>("0");
  return <QuantityInput aria-label="Campo" base="kg" decimals={3} value={value} onChange={setValue} />;
}

function DecimalMode() {
  const [value, setValue] = useState<DecimalQuantityValue>({ quantity: "0", unit: "kg" });
  return (
    <QuantityInput aria-label="Campo" base="decimal" units={[{ value: "kg", label: "kg" }]} value={value} onChange={setValue} />
  );
}

function Percent() {
  const [value, setValue] = useState<PercentFieldValue>("0.00");
  return <PercentInput aria-label="Campo" value={value} onChange={setValue} />;
}

function Area() {
  const [value, setValue] = useState<NumberFieldValue>(0);
  return <AreaInput aria-label="Campo" value={value} onChange={setValue} defaultUnit="hectare" />;
}

const field = () => screen.getByRole<HTMLInputElement>("textbox", { name: "Campo" });
const isSelected = (input: HTMLInputElement) =>
  input.value !== "" && input.selectionStart === 0 && input.selectionEnd === input.value.length;

describe("MoneyInput with zero", () => {
  it.each([0, 1, 2, 3, 4])("replaces the zero after a click at position %i", async (offset) => {
    render(<Money />);
    await userEvent.pointer([{ target: field(), offset, keys: "[MouseLeft]" }]);
    expect(isSelected(field())).toBe(true);
    await userEvent.keyboard("2000");
    expect(field()).toHaveValue("20,00");
  });

  it("replaces the zero after a second click, wherever the caret is", async () => {
    render(<Money />);
    await userEvent.click(field());
    await userEvent.pointer([{ target: field(), offset: 0, keys: "[MouseLeft]" }]);
    expect(isSelected(field())).toBe(false);
    await userEvent.keyboard("2000");
    expect(field()).toHaveValue("20,00");
  });

  it.each(["{Home}", "{ArrowLeft}", "{End}", "{End}{ArrowLeft}{ArrowLeft}"])("replaces the zero after Tab and %s", async (keys) => {
    render(<Money />);
    await userEvent.tab();
    await userEvent.keyboard(`${keys}2000`);
    expect(field()).toHaveValue("20,00");
  });

  it("replaces the zero after Tab", async () => {
    render(<Money />);
    await userEvent.tab();
    expect(isSelected(field())).toBe(true);
    await userEvent.keyboard("20,00");
    expect(field()).toHaveValue("20,00");
  });

  it("keeps zero when 0 is typed over it, and goes on from there", async () => {
    render(<Money />);
    await userEvent.click(field());
    await userEvent.keyboard("0");
    expect(field()).toHaveValue("0,00");
    await userEvent.keyboard("5");
    expect(field()).toHaveValue("0,05");
  });

  it("accepts 0 typed over another selected value", async () => {
    render(<Money initial={300} />);
    await userEvent.tab();
    await userEvent.keyboard("0");
    expect(field()).toHaveValue("0,00");
  });

  it("replaces the zero with a pasted value and empties with Backspace", async () => {
    render(<Money />);
    await userEvent.click(field());
    await userEvent.paste("1.234,56");
    expect(field()).toHaveValue("1.234,56");
    await userEvent.clear(field());
    expect(field()).toHaveValue("");
  });

  it("leaves the caret where the person clicks, from the second click on", async () => {
    render(<Money initial={85_000} />);
    await userEvent.click(field());
    await userEvent.pointer([{ target: field(), offset: 1, keys: "[MouseLeft]" }]);
    expect([field().selectionStart, field().selectionEnd]).toEqual([1, 1]);
  });

  it("still calls the handlers it receives", async () => {
    const onFocus = vi.fn();
    const onMouseUp = vi.fn();
    const onClick = vi.fn();
    render(
      <MoneyInput aria-label="Campo" value={0} onChange={vi.fn()} onFocus={onFocus} onMouseUp={onMouseUp} onClick={onClick} />,
    );
    await userEvent.click(field());
    expect([onFocus, onMouseUp, onClick].map((handler) => handler.mock.calls.length)).toEqual([1, 1, 1]);
  });
});

describe.each([
  ["QuantityInput", Sacks],
  ["QuantityInput in kg with decimals", KgDecimal],
  ["QuantityInput in decimal mode", DecimalMode],
  ["PercentInput", Percent],
  ["AreaInput", Area],
])("%s with zero", (_name, Input) => {
  it("replaces the zero after a click before it", async () => {
    render(<Input />);
    await userEvent.pointer([{ target: field(), offset: 0, keys: "[MouseLeft]" }]);
    expect(isSelected(field())).toBe(true);
    await userEvent.keyboard("2");
    expect(field()).toHaveValue("2");
  });

  it("lets a decimal that starts with zero be typed", async () => {
    render(<Input />);
    await userEvent.tab();
    await userEvent.keyboard("0,5");
    expect(field()).toHaveValue("0,5");
  });

  it.each(["{Home}", "{ArrowLeft}"])("replaces the zero after Tab and %s", async (keys) => {
    render(<Input />);
    await userEvent.tab();
    await userEvent.keyboard(`${keys}20`);
    expect(field()).toHaveValue("20");
  });

  it("replaces the zero with what is pasted before it", async () => {
    render(<Input />);
    await userEvent.tab();
    await userEvent.keyboard("{Home}");
    await userEvent.paste("20");
    expect(field()).toHaveValue("20");
  });

  it("goes on from 0, after another click", async () => {
    render(<Input />);
    await userEvent.tab();
    await userEvent.keyboard("0,");
    await userEvent.click(field());
    await userEvent.keyboard("5");
    expect(field()).toHaveValue("0,5");
  });

  it("goes on from 0,0 at the end and after the comma", async () => {
    render(<Input />);
    await userEvent.tab();
    await userEvent.keyboard("0,05");
    expect(field()).toHaveValue("0,05");
    await userEvent.keyboard("{Backspace}{ArrowLeft}5");
    expect(field()).toHaveValue("0,50");
  });
});
