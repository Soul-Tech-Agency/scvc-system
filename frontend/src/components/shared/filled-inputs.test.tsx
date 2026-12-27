import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState, type ReactNode } from "react";
import { describe, expect, it } from "vitest";

import type { DecimalFieldValue, DecimalQuantityValue, NumberFieldValue, PercentFieldValue } from "@/lib/form-schemas";

import { AreaInput } from "./area-input";
import { MoneyInput } from "./money-input";
import { NumberTextInput } from "./number-text-input";
import { PercentInput } from "./percent-input";
import { QuantityInput } from "./quantity-input";

function Stateful<T>({ initial, refill, children }: { initial: T; refill: T; children: (value: T, set: (next: T) => void) => ReactNode }) {
  const [value, setValue] = useState(initial);
  return (
    <>
      {children(value, setValue)}
      <button type="button" onClick={() => setValue(refill)}>
        Preencher
      </button>
      <button type="button" onMouseDown={(event) => event.preventDefault()} onClick={() => setValue(refill)}>
        Resposta tardia
      </button>
    </>
  );
}

const CASES: { name: string; field: ReactNode; filled: string; refilled: string; typed: string; shown: string; more: string }[] = [
  {
    name: "MoneyInput",
    field: (
      <Stateful<NumberFieldValue> initial={6_000} refill={9_000}>
        {(value, set) => <MoneyInput aria-label="Campo" value={value} onChange={set} />}
      </Stateful>
    ),
    filled: "60,00",
    refilled: "90,00",
    typed: "75",
    shown: "0,75",
    more: "7,55",
  },
  {
    name: "QuantityInput",
    field: (
      <Stateful<NumberFieldValue> initial={30_000_000} refill={6_000_000}>
        {(value, set) => <QuantityInput aria-label="Campo" unit="sc" value={value} onChange={set} />}
      </Stateful>
    ),
    filled: "500,00",
    refilled: "100,00",
    typed: "75",
    shown: "75",
    more: "755",
  },
  {
    name: "QuantityInput in kg with three decimals",
    field: (
      <Stateful<DecimalFieldValue> initial="14.500" refill="9.000">
        {(value, set) => <QuantityInput aria-label="Campo" base="kg" decimals={3} value={value} onChange={set} />}
      </Stateful>
    ),
    filled: "14,500",
    refilled: "9,000",
    typed: "75",
    shown: "75",
    more: "755",
  },
  {
    name: "QuantityInput with a decimal quantity",
    field: (
      <Stateful<DecimalQuantityValue> initial={{ quantity: "12", unit: "kg" }} refill={{ quantity: "9", unit: "kg" }}>
        {(value, set) => (
          <QuantityInput
            aria-label="Campo"
            base="decimal"
            units={[{ value: "kg", label: "kg" }]}
            value={value}
            onChange={set}
          />
        )}
      </Stateful>
    ),
    filled: "12",
    refilled: "9",
    typed: "75",
    shown: "75",
    more: "755",
  },
  {
    name: "PercentInput",
    field: (
      <Stateful<PercentFieldValue> initial="8.00" refill="9.00">
        {(value, set) => <PercentInput aria-label="Campo" value={value} onChange={set} />}
      </Stateful>
    ),
    filled: "8,00",
    refilled: "9,00",
    typed: "1",
    shown: "1",
    more: "15",
  },
  {
    name: "AreaInput",
    field: (
      <Stateful<NumberFieldValue> initial={100_000} refill={200_000}>
        {(value, set) => <AreaInput aria-label="Campo" defaultUnit="hectare" value={value} onChange={set} />}
      </Stateful>
    ),
    filled: "10",
    refilled: "20",
    typed: "75",
    shown: "75",
    more: "755",
  },
  {
    name: "NumberTextInput",
    field: (
      <Stateful initial="14,5" refill="9">
        {(value, set) => (
          <NumberTextInput aria-label="Campo" sanitize={(text) => text.replace(/[^\d,]/g, "")} value={value} onChange={set} />
        )}
      </Stateful>
    ),
    filled: "14,5",
    refilled: "9",
    typed: "75",
    shown: "75",
    more: "755",
  },
];

describe.each(CASES)("a filled $name", ({ field, filled, refilled, typed, shown, more }) => {
  const input = () => screen.getByRole("textbox", { name: "Campo" });

  it("is replaced by what is typed after a click, and what is typed stays", async () => {
    render(field);
    expect(input()).toHaveValue(filled);
    await userEvent.click(input());
    await userEvent.keyboard(typed);
    expect(input()).toHaveValue(shown);
    await userEvent.click(input());
    await userEvent.keyboard("{End}5");
    expect(input()).toHaveValue(more);
  });

  it("is replaced after a press that ends outside it because the page moved", async () => {
    render(field);
    fireEvent.mouseDown(input());
    act(() => input().focus());
    if (fireEvent.mouseUp(document.body)) (input() as HTMLInputElement).setSelectionRange(0, 0);
    fireEvent.click(document.body);
    await userEvent.keyboard(typed);
    expect(input()).toHaveValue(shown);
    await userEvent.click(input());
    const { selectionStart, selectionEnd } = input() as HTMLInputElement;
    expect(selectionStart).toBe(selectionEnd);
  });

  it("takes the caret on the second click", async () => {
    render(field);
    await userEvent.click(input());
    await userEvent.click(input());
    const { selectionStart, selectionEnd } = input() as HTMLInputElement;
    expect(selectionStart).toBe(selectionEnd);
  });

  it("is replaced again after leaving for another element", async () => {
    render(field);
    await userEvent.click(input());
    await userEvent.keyboard(typed);
    await userEvent.tab();
    await userEvent.click(input());
    await userEvent.keyboard(typed);
    expect(input()).toHaveValue(shown);
  });

  it("goes on with what was typed when only the window loses the focus", async () => {
    render(field);
    await userEvent.click(input());
    await userEvent.keyboard(typed);
    fireEvent.blur(input());
    fireEvent.focus(input());
    await userEvent.keyboard("5");
    expect(input()).toHaveValue(more);
  });

  it("is replaced when the screen fills it, before or after typing", async () => {
    render(field);
    await userEvent.click(input());
    await userEvent.keyboard(typed);
    await userEvent.click(screen.getByRole("button", { name: "Preencher" }));
    expect(input()).toHaveValue(refilled);
    await userEvent.click(input());
    await userEvent.keyboard(typed);
    expect(input()).toHaveValue(shown);
  });

  it("is replaced when the screen fills it with the focus in it", async () => {
    render(field);
    await userEvent.click(input());
    await userEvent.click(screen.getByRole("button", { name: "Resposta tardia" }));
    expect(input()).toHaveFocus();
    expect(input()).toHaveValue(refilled);
    await userEvent.keyboard(typed);
    expect(input()).toHaveValue(shown);
  });
});

describe("a value given back different while the person types", () => {
  it("does not select what is being typed", async () => {
    render(
      <Stateful<NumberFieldValue> initial={6_000} refill={6_000}>
        {(value, set) => (
          <MoneyInput
            aria-label="Campo"
            value={value}
            onChange={(next) => set(typeof next === "number" ? Math.min(next, 500) : next)}
          />
        )}
      </Stateful>,
    );
    const input = screen.getByRole("textbox", { name: "Campo" });
    await userEvent.click(input);
    await userEvent.keyboard("755");
    expect(input).toHaveValue("5,00");
    await userEvent.keyboard("{Backspace}1");
    expect(input).toHaveValue("5,00");
    await userEvent.keyboard("{Backspace}{Backspace}2");
    expect(input).toHaveValue("0,52");
  });
});

describe("a pasted amount", () => {
  it("is of the person, so the next click places the caret", async () => {
    render(
      <Stateful<NumberFieldValue> initial={6_000} refill={6_000}>
        {(value, set) => <MoneyInput aria-label="Campo" value={value} onChange={set} />}
      </Stateful>,
    );
    const input = screen.getByRole("textbox", { name: "Campo" });
    await userEvent.click(input);
    await userEvent.paste("7,55");
    await userEvent.click(input);
    await userEvent.keyboard("{End}0");
    expect(input).toHaveValue("75,50");
  });
});
