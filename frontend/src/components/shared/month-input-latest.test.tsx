import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { MonthInput } from "./month-input";

function Controlled({ initial, latestMonth }: { initial: string; latestMonth?: string }) {
  const [value, setValue] = useState(initial);
  return (
    <>
      <label htmlFor="mes">Novo valor vale a partir de</label>
      <MonthInput id="mes" value={value} onChange={setValue} latestMonth={latestMonth} />
      <output>{value}</output>
    </>
  );
}

describe("MonthInput latestMonth", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-17T15:00:00Z"));
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("marks the months after the latest one as unavailable and does not choose them", async () => {
    render(<Controlled initial="2026-10" latestMonth="2026-11" />);
    await userEvent.click(screen.getByRole("button", { name: "Abrir os meses" }));

    expect(screen.getByRole("button", { name: "novembro de 2026" })).not.toHaveAttribute("aria-disabled");
    const december = screen.getByRole("button", { name: "dezembro de 2026" });
    expect(december).toHaveAttribute("aria-disabled", "true");

    await userEvent.click(december);

    expect(screen.getByRole("status")).toHaveTextContent("2026-10");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("disables the next year when the whole year is out, and keeps the past open", async () => {
    render(<Controlled initial="2026-10" latestMonth="2026-11" />);
    await userEvent.click(screen.getByRole("button", { name: "Abrir os meses" }));

    expect(screen.getByRole("button", { name: "Próximo ano" })).toBeDisabled();
    await userEvent.click(screen.getByRole("button", { name: "Ano anterior" }));
    expect(screen.getByRole("button", { name: "Próximo ano" })).toBeEnabled();
    await userEvent.click(screen.getByRole("button", { name: "janeiro de 2025" }));
    expect(screen.getByRole("status")).toHaveTextContent("2025-01");
  });

  it("allows next year when the latest month is in January of it", async () => {
    render(<Controlled initial="2026-12" latestMonth="2027-01" />);
    await userEvent.click(screen.getByRole("button", { name: "Abrir os meses" }));

    await userEvent.click(screen.getByRole("button", { name: "Próximo ano" }));
    expect(screen.getByRole("button", { name: "janeiro de 2027" })).not.toHaveAttribute("aria-disabled");
    expect(screen.getByRole("button", { name: "fevereiro de 2027" })).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("button", { name: "Próximo ano" })).toBeDisabled();
  });

  it("changes nothing without a latest month", async () => {
    render(<Controlled initial="2026-10" />);
    await userEvent.click(screen.getByRole("button", { name: "Abrir os meses" }));

    expect(screen.getByRole("button", { name: "Próximo ano" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "dezembro de 2026" })).not.toHaveAttribute("aria-disabled");
  });
});
