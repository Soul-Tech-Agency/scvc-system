import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";

import { maskTime } from "@/lib/masks";

import { TimeInput } from "./time-input";

function Controlled({ initial = "" }: { initial?: string }) {
  const [value, setValue] = useState(initial);
  return (
    <>
      <label htmlFor="hora">Hora</label>
      <TimeInput id="hora" value={value} onChange={setValue} />
      <output>{value}</output>
    </>
  );
}

describe("maskTime", () => {
  it.each([
    ["", ""],
    ["1", "1"],
    ["14", "14"],
    ["143", "14:3"],
    ["1430", "14:30"],
    ["14:30", "14:30"],
    ["14h30", "14:30"],
    ["143059", "14:30"],
  ])("writes %s as %s", (text, masked) => {
    expect(maskTime(text)).toBe(masked);
  });
});

describe("TimeInput", () => {
  it("is a numeric text field with the hint 00:00", () => {
    render(<Controlled />);

    const input = screen.getByRole("textbox", { name: "Hora" });
    expect(input).toHaveAttribute("inputMode", "numeric");
    expect(input).toHaveAttribute("autoComplete", "off");
    expect(input).toHaveAttribute("placeholder", "00:00");
    expect(input).toHaveClass("tabular-nums");
  });

  it("puts the colon as the person types and hands the masked text back", async () => {
    render(<Controlled />);

    await userEvent.type(screen.getByRole("textbox", { name: "Hora" }), "0915");

    expect(screen.getByRole("textbox", { name: "Hora" })).toHaveValue("09:15");
    expect(screen.getByRole("status")).toHaveTextContent("09:15");
  });

  it("accepts a pasted time with or without the colon", async () => {
    render(<Controlled />);
    const input = screen.getByRole("textbox", { name: "Hora" });

    await userEvent.click(input);
    await userEvent.paste("1430");
    expect(input).toHaveValue("14:30");

    await userEvent.clear(input);
    await userEvent.paste("14:30");
    expect(input).toHaveValue("14:30");
  });
});
