import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useRef } from "react";
import { describe, expect, it } from "vitest";

import { useInitialFocus } from "./use-initial-focus";

function Fields({ ready }: { ready: boolean }) {
  const amount = useRef<HTMLInputElement>(null);
  useInitialFocus(ready, () => amount.current?.focus());
  return (
    <>
      <input ref={amount} aria-label="Valor" />
      <input aria-label="Descrição" />
    </>
  );
}

const amount = () => screen.getByRole("textbox", { name: "Valor" });
const description = () => screen.getByRole("textbox", { name: "Descrição" });

describe("useInitialFocus", () => {
  it("takes the focus once, when the form is ready", () => {
    const { rerender } = render(<Fields ready={false} />);
    expect(document.body).toHaveFocus();
    rerender(<Fields ready />);
    expect(amount()).toHaveFocus();

    description().focus();
    rerender(<Fields ready />);
    expect(description()).toHaveFocus();
  });

  it("leaves the focus where the person is typing", async () => {
    const { rerender } = render(<Fields ready={false} />);
    await userEvent.type(description(), "Tar");
    rerender(<Fields ready />);
    await userEvent.keyboard("ifa");
    expect(description()).toHaveValue("Tarifa");
    expect(amount()).toHaveValue("");
  });

  it("leaves the focus in the field the person reached with Tab", async () => {
    const { rerender } = render(<Fields ready={false} />);
    await userEvent.tab();
    await userEvent.tab();
    rerender(<Fields ready />);
    expect(description()).toHaveFocus();
  });
});
