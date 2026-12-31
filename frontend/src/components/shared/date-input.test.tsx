import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";

import { DateInput } from "./date-input";

function Controlled({ initial = "" }: { initial?: string }) {
  const [value, setValue] = useState(initial);
  return (
    <>
      <DateInput aria-label="Vencimento" value={value} onChange={setValue} />
      <output>{value}</output>
    </>
  );
}

const field = () => screen.getByRole("textbox", { name: "Vencimento" });
const output = () => screen.getByRole("status");

afterEach(() => {
  vi.useRealTimers();
});

describe("DateInput", () => {
  it("masks dd/mm/aaaa and keeps yyyy-MM-dd", async () => {
    render(<Controlled />);

    await userEvent.type(field(), "14102026");

    expect(field()).toHaveValue("14/10/2026");
    expect(output()).toHaveTextContent("2026-10-14");
    expect(field()).toHaveAttribute("placeholder", "dd/mm/aaaa");
  });

  it("keeps what was typed while the date is incomplete or does not exist", async () => {
    render(<Controlled />);

    await userEvent.type(field(), "31022026");

    expect(field()).toHaveValue("31/02/2026");
    expect(output()).toHaveTextContent("31/02/2026");
  });

  it("shows a date from the API without shifting the day", () => {
    render(<Controlled initial="2026-10-01" />);

    expect(field()).toHaveValue("01/10/2026");
  });

  it("keeps the same calendar while the form changes around it", async () => {
    const { rerender } = render(<DateInput aria-label="Vencimento" value="2026-10-08" onChange={() => {}} />);
    await userEvent.click(screen.getByRole("button", { name: "Abrir calendário" }));
    const day = within(screen.getByRole("grid")).getByRole("button", { name: /, 8 de outubro/ });

    rerender(<DateInput aria-label="Vencimento" value="2026-10-08" onChange={() => {}} className="w-full" />);

    expect(day).toBeInTheDocument();
  });

  it("chooses a day in the calendar, in pt-BR, with today marked", async () => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-14T15:00:00Z"));
    render(<Controlled />);

    await userEvent.click(screen.getByRole("button", { name: "Abrir calendário" }));

    const calendar = screen.getByRole("grid");
    expect(calendar).toHaveAccessibleName("outubro 2026");
    const today = within(calendar).getByRole("button", { name: /^Hoje, quarta-feira, 14 de outubro de 2026/ });
    expect(today).toHaveFocus();

    await userEvent.click(within(calendar).getByRole("button", { name: /20 de outubro de 2026/ }));

    expect(output()).toHaveTextContent("2026-10-20");
    expect(field()).toHaveValue("20/10/2026");
    expect(screen.queryByRole("grid")).not.toBeInTheDocument();
  });

  it("names the calendar's popover with the field's label", async () => {
    render(<Controlled />);

    await userEvent.click(screen.getByRole("button", { name: "Abrir calendário" }));

    expect(screen.getByRole("dialog", { name: "Vencimento" })).toContainElement(screen.getByRole("grid"));
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });

  it("takes the name from a visible label, without the optional mark", async () => {
    function Labelled() {
      const [value, setValue] = useState("");
      return (
        <>
          <label htmlFor="pago">
            Data do pagamento <span>(opcional)</span>
          </label>
          <DateInput id="pago" value={value} onChange={setValue} />
        </>
      );
    }
    render(<Labelled />);

    await userEvent.click(screen.getByRole("button", { name: "Abrir calendário" }));

    expect(screen.getByRole("dialog", { name: "Data do pagamento" })).toBeInTheDocument();
  });

  it("names the calendar button as the screen asks, in the tooltip too", async () => {
    render(
      <DateInput
        aria-label="Início"
        calendarLabel="Escolher a data de início"
        value=""
        onChange={() => {}}
      />,
    );

    const button = screen.getByRole("button", { name: "Escolher a data de início" });
    expect(screen.queryByRole("button", { name: "Abrir calendário" })).not.toBeInTheDocument();
    await userEvent.hover(button);

    expect(await screen.findByRole("tooltip")).toHaveTextContent("Escolher a data de início");
  });
});
