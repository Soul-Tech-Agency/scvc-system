import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { setViewportWidth } from "@/test/match-media";

import { MonthInput } from "./month-input";

function Controlled({ initial = "" }: { initial?: string }) {
  const [value, setValue] = useState(initial);
  return (
    <>
      <label htmlFor="mes">Mês de referência</label>
      <MonthInput id="mes" value={value} onChange={setValue} />
      <output>{value}</output>
    </>
  );
}

describe("MonthInput (7.5)", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-17T15:00:00Z"));
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("masks the typed month and holds yyyy-MM once it is whole", async () => {
    render(<Controlled />);
    const input = screen.getByRole("textbox", { name: "Mês de referência" });

    await userEvent.type(input, "092026");

    expect(input).toHaveValue("09/2026");
    expect(screen.getByRole("status")).toHaveTextContent("2026-09");
    expect(input).toHaveAttribute("inputmode", "numeric");
    expect(input).toHaveAttribute("placeholder", "mm/aaaa");
  });

  it("keeps a partial month as typed", async () => {
    render(<Controlled />);

    await userEvent.type(screen.getByRole("textbox", { name: "Mês de referência" }), "1320");

    expect(screen.getByRole("status")).toHaveTextContent("13/20");
  });

  it("chooses a month from the grid, with the current one marked and the year arrows", async () => {
    render(<Controlled initial="2026-09" />);

    await userEvent.click(screen.getByRole("button", { name: "Abrir os meses" }));

    expect(screen.getByRole("button", { name: "setembro de 2026" })).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByRole("button", { name: "outubro de 2026" })).toHaveAttribute("aria-current", "date");
    expect(screen.getByRole("button", { name: "setembro de 2026" })).toHaveFocus();

    await userEvent.click(screen.getByRole("button", { name: "Ano anterior" }));
    await userEvent.click(screen.getByRole("button", { name: "março de 2025" }));

    expect(screen.getByRole("status")).toHaveTextContent("2025-03");
    expect(screen.getByRole("textbox", { name: "Mês de referência" })).toHaveValue("03/2025");
    expect(screen.queryByRole("button", { name: "Próximo ano" })).not.toBeInTheDocument();
  });

  it("opens the months in a bottom sheet named by the field on phones", async () => {
    setViewportWidth(360);
    render(<Controlled />);

    await userEvent.click(screen.getByRole("button", { name: "Abrir os meses" }));

    expect(screen.getByRole("dialog", { name: "Mês de referência" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "outubro de 2026" })).toHaveFocus();
  });
});
