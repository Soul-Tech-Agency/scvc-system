import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";

import type { PeriodKind, PeriodValue } from "@/lib/period";
import { setViewportWidth } from "@/test/match-media";

import { PeriodFilter } from "./period-filter";

function Controlled({ kind, initial }: { kind?: PeriodKind; initial: PeriodValue }) {
  const [value, setValue] = useState<PeriodValue>(initial);
  return (
    <>
      <PeriodFilter value={value} onChange={setValue} kind={kind} />
      <output>{JSON.stringify(value)}</output>
    </>
  );
}

const trigger = () => screen.getByRole("button", { name: /^Período/ });
const past: PeriodValue = { preset: "mes", from: null, to: null };

describe("PeriodFilter, Mês passado", () => {
  it("is listed right after Este mês", async () => {
    render(<Controlled initial={past} />);

    await userEvent.click(trigger());

    const labels = within(screen.getByRole("radiogroup", { name: "Período" }))
      .getAllByRole("radio")
      .map((option) => option.textContent);
    expect(labels.indexOf("Mês passado")).toBe(labels.indexOf("Este mês") + 1);
  });

  it("is chosen with the arrow keys and Enter, closing the list and returning focus to the button", async () => {
    render(<Controlled initial={past} />);
    await userEvent.click(trigger());
    expect(screen.getByRole("radio", { name: "Este mês" })).toHaveFocus();

    await userEvent.keyboard("{ArrowDown}{Enter}");

    expect(screen.getByRole("status")).toHaveTextContent('"preset":"mes-passado"');
    expect(screen.queryByRole("radiogroup")).not.toBeInTheDocument();
    expect(trigger()).toHaveFocus();
    expect(trigger()).toHaveAccessibleName("Período: Mês passado");
  });

  it("shows Check on it when it is the chosen one", async () => {
    render(<Controlled initial={{ preset: "mes-passado", from: null, to: null }} />);

    await userEvent.click(trigger());

    expect(screen.getByRole("radio", { name: "Mês passado" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "Este mês" })).not.toBeChecked();
  });

  it("is offered in the phone's bottom sheet too", async () => {
    setViewportWidth(360);
    render(<Controlled initial={past} />);

    await userEvent.click(trigger());

    const sheet = screen.getByRole("dialog", { name: "Período" });
    await userEvent.click(within(sheet).getByRole("radio", { name: "Mês passado" }));

    expect(screen.getByRole("status")).toHaveTextContent('"preset":"mes-passado"');
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("is not offered to the lists of due dates, on a desktop or a phone", async () => {
    const due: PeriodValue = { preset: "proximos-7d", from: null, to: null };
    const desktop = render(<Controlled kind="due" initial={due} />);
    await userEvent.click(trigger());
    expect(screen.queryByRole("radio", { name: "Mês passado" })).not.toBeInTheDocument();
    desktop.unmount();

    setViewportWidth(360);
    render(<Controlled kind="due" initial={due} />);
    await userEvent.click(trigger());
    expect(screen.queryByRole("radio", { name: "Mês passado" })).not.toBeInTheDocument();
  });
});
