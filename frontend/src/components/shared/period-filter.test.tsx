import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";

import type { PeriodKind, PeriodValue } from "@/lib/period";
import { setViewportWidth } from "@/test/match-media";

import { PeriodFilter } from "./period-filter";

function Controlled({
  initial = { preset: "7d", from: null, to: null },
  kind,
  allowAll,
}: {
  initial?: PeriodValue;
  kind?: PeriodKind;
  allowAll?: boolean;
}) {
  const [value, setValue] = useState<PeriodValue>(initial);
  return (
    <>
      <PeriodFilter value={value} onChange={setValue} kind={kind} allowAll={allowAll} />
      <output>{JSON.stringify(value)}</output>
    </>
  );
}

const trigger = () => screen.getByRole("button", { name: /^Período/ });

describe("PeriodFilter", () => {
  it("shows the period in words and names it for screen readers", () => {
    render(<Controlled />);

    expect(trigger()).toHaveAccessibleName("Período: Últimos 7 dias");
    expect(trigger()).toHaveTextContent("Últimos 7 dias");
  });

  it("lists the presets with the chosen one marked and focused", async () => {
    render(<Controlled />);

    await userEvent.click(trigger());

    const list = screen.getByRole("radiogroup", { name: "Período" });
    const options = within(list).getAllByRole("radio");
    expect(options.map((option) => option.textContent)).toEqual([
      "Hoje",
      "Ontem",
      "Últimos 7 dias",
      "Últimos 30 dias",
      "Este mês",
      "Personalizado",
    ]);
    expect(within(list).getByRole("radio", { name: "Últimos 7 dias" })).toBeChecked();
    expect(within(list).getByRole("radio", { name: "Últimos 7 dias" })).toHaveFocus();
  });

  it("moves with the arrow keys, chooses with Enter, closes, and returns focus", async () => {
    render(<Controlled />);
    await userEvent.click(trigger());

    await userEvent.keyboard("{ArrowDown}{Enter}");

    expect(screen.queryByRole("radiogroup")).not.toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent('"preset":"30d"');
    expect(trigger()).toHaveAccessibleName("Período: Últimos 30 dias");
    expect(trigger()).toHaveFocus();
  });

  it("closes on Esc without changing", async () => {
    render(<Controlled />);
    await userEvent.click(trigger());

    await userEvent.keyboard("{ArrowDown}{Escape}");

    expect(screen.queryByRole("radiogroup")).not.toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent('"preset":"7d"');
    expect(trigger()).toHaveFocus();
  });

  it("applies a custom period and refuses an end before the start", async () => {
    render(<Controlled />);
    await userEvent.click(trigger());
    await userEvent.click(screen.getByRole("radio", { name: "Personalizado" }));

    const from = screen.getByRole("textbox", { name: "De" });
    expect(from).toHaveFocus();
    await userEvent.click(screen.getByRole("button", { name: "Aplicar" }));
    expect(from).toHaveAccessibleDescription("Informe uma data.");

    await userEvent.type(from, "14102026");
    await userEvent.type(screen.getByRole("textbox", { name: "Até" }), "01102026");
    await userEvent.click(screen.getByRole("button", { name: "Aplicar" }));
    expect(screen.getByRole("textbox", { name: "Até" })).toHaveAccessibleDescription(
      "A data final não pode ser antes da inicial.",
    );

    await userEvent.clear(from);
    await userEvent.type(from, "01102026");
    await userEvent.clear(screen.getByRole("textbox", { name: "Até" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Até" }), "14102026{Enter}");

    expect(screen.getByRole("status")).toHaveTextContent(
      '{"preset":"personalizado","from":"2026-10-01","to":"2026-10-14"}',
    );
    expect(trigger()).toHaveAccessibleName("Período: 01/10/2026 a 14/10/2026");
  });

  it("offers Todo o período only where enabled, and names it on the trigger", async () => {
    render(<Controlled allowAll />);
    await userEvent.click(trigger());

    await userEvent.click(screen.getByRole("radio", { name: "Todo o período" }));

    expect(trigger()).toHaveAccessibleName("Período: Todo o período");
    expect(trigger()).toHaveTextContent("Período: Todo o período");
  });

  it("uses the due-date presets", async () => {
    render(<Controlled kind="due" initial={{ preset: "proximos-7d", from: null, to: null }} />);
    await userEvent.click(trigger());

    expect(
      within(screen.getByRole("radiogroup")).getAllByRole("radio").map((option) => option.textContent),
    ).toEqual([
      "Hoje",
      "Amanhã",
      "Próximos 7 dias",
      "Próximos 30 dias",
      "Este mês",
      "Todo o período",
      "Personalizado",
    ]);
  });

  it("opens as a bottom sheet on a phone", async () => {
    setViewportWidth(360);
    render(<Controlled />);

    await userEvent.click(trigger());

    const sheet = screen.getByRole("dialog", { name: "Período" });
    expect(within(sheet).getByRole("radiogroup", { name: "Período" })).toBeInTheDocument();
  });
});
