import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";

import type { PercentFieldValue } from "@/lib/form-schemas";

import { PercentInput } from "./percent-input";

const RANGE = "Informe um percentual maior que 0 e até 100, com até 2 casas decimais.";

function Controlled({ initial = null }: { initial?: PercentFieldValue }) {
  const [value, setValue] = useState<PercentFieldValue>(initial);
  return (
    <>
      <PercentInput aria-label="Percentual" value={value} onChange={setValue} />
      <output>{JSON.stringify(value)}</output>
      <button type="button" onClick={() => setValue("0.20")}>
        Trocar
      </button>
    </>
  );
}

const input = () => screen.getByRole("textbox", { name: "Percentual" });
const output = () => screen.getByRole("status");

describe("PercentInput", () => {
  it("keeps the decimal string the API takes, typed with a comma", async () => {
    render(<Controlled />);

    await userEvent.type(input(), "1,63");

    expect(output()).toHaveTextContent('"1.63"');
    expect(input()).toHaveValue("1,63");
    expect(input()).toHaveAttribute("inputmode", "decimal");
    expect(input()).toHaveAttribute("autocomplete", "off");
    expect(screen.getByText("%")).toBeInTheDocument();
  });

  it.each(["1,63", "1.63", "1,63%"])("reads a pasted %s as 1,63", async (pasted) => {
    render(<Controlled />);

    await userEvent.click(input());
    await userEvent.paste(pasted);

    expect(output()).toHaveTextContent('"1.63"');
    expect(input()).toHaveValue("1,63");
  });

  it("refuses a third decimal place with its message, never cutting it", async () => {
    render(<Controlled />);

    await userEvent.type(input(), "1,633");

    expect(input()).toHaveValue("1,633");
    expect(output()).toHaveTextContent(RANGE);
  });

  it("takes no minus sign and no letters", async () => {
    render(<Controlled />);

    await userEvent.type(input(), "-2a,5");

    expect(input()).toHaveValue("2,5");
    expect(output()).toHaveTextContent('"2.50"');
  });

  it("is empty when cleared, and shows a rate that comes from the form", async () => {
    render(<Controlled initial="1.63" />);
    expect(input()).toHaveValue("1,63");

    await userEvent.clear(input());
    expect(output()).toHaveTextContent("null");

    await userEvent.click(screen.getByRole("button", { name: "Trocar" }));
    expect(input()).toHaveValue("0,20");
  });
});
