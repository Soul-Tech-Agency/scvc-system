import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { CodeInput } from "./code-input";

function Controlled({ onComplete }: { onComplete: (code: string) => void }) {
  const [value, setValue] = useState("");
  return (
    <>
      <label htmlFor="code">Código de 6 dígitos</label>
      <CodeInput id="code" value={value} onChange={setValue} onComplete={onComplete} />
      <output>{value}</output>
    </>
  );
}

describe("CodeInput", () => {
  it("is labelled, numeric, and offers the device's code suggestion", () => {
    render(<Controlled onComplete={vi.fn()} />);

    const input = screen.getByRole("textbox", { name: "Código de 6 dígitos" });
    expect(input).toHaveAttribute("autocomplete", "one-time-code");
    expect(input).toHaveAttribute("inputmode", "numeric");
  });

  it("completes on the sixth digit", async () => {
    const onComplete = vi.fn();
    render(<Controlled onComplete={onComplete} />);

    await userEvent.type(screen.getByRole("textbox"), "123456");

    expect(onComplete).toHaveBeenCalledWith("123456");
  });

  it("accepts a paste with spaces or a dash", async () => {
    const onComplete = vi.fn();
    render(<Controlled onComplete={onComplete} />);

    await userEvent.click(screen.getByRole("textbox"));
    await userEvent.paste("123-456");

    expect(screen.getByRole("status")).toHaveTextContent("123456");
  });

  it("ignores letters", async () => {
    render(<Controlled onComplete={vi.fn()} />);

    await userEvent.type(screen.getByRole("textbox"), "1a2");

    expect(screen.getByRole("status")).toHaveTextContent("12");
  });
});
