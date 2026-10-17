import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";

import type { PercentFieldValue } from "@/lib/form-schemas";

import { PercentInput } from "./percent-input";

function Share({ initial = null }: { initial?: PercentFieldValue }) {
  const [value, setValue] = useState<PercentFieldValue>(initial);
  return (
    <>
      <PercentInput
        aria-label="Parte"
        decimals={0}
        invalidMessage="Informe um percentual entre 1 e 100."
        value={value}
        onChange={setValue}
      />
      <output>{JSON.stringify(value)}</output>
    </>
  );
}

describe("PercentInput with whole numbers", () => {
  it("keeps the whole number", async () => {
    render(<Share />);
    const input = screen.getByRole("textbox", { name: "Parte" });

    await userEvent.type(input, "085");

    expect(input).toHaveValue("085");
    expect(screen.getByRole("status")).toHaveTextContent('"85"');
    expect(input).toHaveAttribute("inputmode", "numeric");
  });

  it("refuses a typed or pasted separator with the screen's message, never merging the digits", async () => {
    render(<Share />);
    const input = screen.getByRole("textbox", { name: "Parte" });

    await userEvent.click(input);
    await userEvent.paste("8,0");

    expect(input).toHaveValue("8,0");
    expect(screen.getByRole("status")).toHaveTextContent('{"invalid":"Informe um percentual entre 1 e 100."}');

    await userEvent.clear(input);
    await userEvent.type(input, "80.5");
    expect(screen.getByRole("status")).toHaveTextContent('{"invalid":"Informe um percentual entre 1 e 100."}');
  });

  it("shows a saved share", () => {
    render(<Share initial="80" />);

    expect(screen.getByRole("textbox", { name: "Parte" })).toHaveValue("80");
  });
});
