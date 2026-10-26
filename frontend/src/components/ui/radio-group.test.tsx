import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";

import { RadioGroup, RadioGroupItem } from "./radio-group";

function Group({ onKeyDown }: { onKeyDown?: React.KeyboardEventHandler<HTMLButtonElement> }) {
  return (
    <>
      <button type="button">Antes</button>
      <RadioGroup aria-label="Turno" defaultValue="b">
        <RadioGroupItem value="a" aria-label="Manhã" onKeyDown={onKeyDown} />
        <RadioGroupItem value="b" aria-label="Tarde" />
        <RadioGroupItem value="c" aria-label="Noite" disabled />
      </RadioGroup>
    </>
  );
}

describe("RadioGroupItem", () => {
  it("enters the group on the checked radio with Tab", async () => {
    render(<Group />);
    screen.getByRole("button", { name: "Antes" }).focus();
    await userEvent.tab();
    expect(screen.getByRole("radio", { name: "Tarde" })).toHaveFocus();
  });

  it("moves with the arrows, checks the focused radio, skips the disabled one and loops", async () => {
    render(<Group />);
    screen.getByRole("radio", { name: "Tarde" }).focus();

    await userEvent.keyboard("{ArrowDown}");
    const morning = screen.getByRole("radio", { name: "Manhã" });
    expect(morning).toHaveFocus();
    expect(morning).toBeChecked();

    await userEvent.keyboard("{ArrowLeft}");
    const afternoon = screen.getByRole("radio", { name: "Tarde" });
    expect(afternoon).toHaveFocus();
    expect(afternoon).toBeChecked();
    expect(screen.getByRole("radio", { name: "Noite" })).not.toBeChecked();
  });

  it("leaves the arrow to the caller when it prevents the default", async () => {
    render(<Group onKeyDown={(event) => event.preventDefault()} />);
    const morning = screen.getByRole("radio", { name: "Manhã" });
    morning.focus();

    await userEvent.keyboard("{ArrowDown}");
    expect(morning).toHaveFocus();
    expect(screen.getByRole("radio", { name: "Tarde" })).toBeChecked();
  });
});
