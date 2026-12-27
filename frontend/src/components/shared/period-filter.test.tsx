import { act, render, screen, within } from "@testing-library/react";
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

  it("marks a chosen period, and not the screen's default when told so", () => {
    const value: PeriodValue = { preset: "7d", from: null, to: null };
    const { rerender } = render(<PeriodFilter value={value} onChange={() => undefined} />);
    expect(trigger()).toHaveAttribute("data-active", "true");

    rerender(<PeriodFilter value={value} active={false} onChange={() => undefined} />);
    expect(trigger()).toHaveAttribute("data-active", "false");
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
      "Mês passado",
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

  it("chooses the day with Enter in the calendar, and applies only with Enter in the date", async () => {
    render(<Controlled initial={{ preset: "personalizado", from: "2026-10-01", to: "2026-10-14" }} />);
    await userEvent.click(trigger());
    const [openFrom] = screen.getAllByRole("button", { name: "Abrir calendário" });
    act(() => openFrom.focus());
    await userEvent.keyboard("{Enter}");
    expect(screen.getByRole("button", { name: /, 1 de outubro/ })).toHaveFocus();

    await userEvent.keyboard("{ArrowRight}{Enter}");

    const from = screen.getByRole("textbox", { name: "De" });
    expect(from).toHaveValue("02/10/2026");
    expect(screen.getByRole("status")).toHaveTextContent('"from":"2026-10-01"');

    await userEvent.click(from);
    await userEvent.keyboard("{Enter}");
    expect(screen.getByRole("status")).toHaveTextContent('"from":"2026-10-02"');
  });

  it("chooses last month and names it on the trigger", async () => {
    render(<Controlled />);
    await userEvent.click(trigger());

    await userEvent.click(screen.getByRole("radio", { name: "Mês passado" }));

    expect(screen.getByRole("status")).toHaveTextContent('"preset":"mes-passado"');
    expect(trigger()).toHaveAccessibleName("Período: Mês passado");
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

  it("takes the list's own name and a helper line about the period", async () => {
    const description = "Mostra as contas com alguma parcela que vence no período.";
    function Due() {
      const [value, setValue] = useState<PeriodValue>({ preset: "todos", from: null, to: null });
      return (
        <PeriodFilter value={value} onChange={setValue} kind="due" label="Vencimento" description={description} />
      );
    }
    render(<Due />);
    const due = () => screen.getByRole("button", { name: /^Vencimento/ });

    expect(due()).toHaveAccessibleName("Vencimento: Todo o período");
    expect(due()).toHaveTextContent("Vencimento: Todo o período");

    await userEvent.click(due());
    const list = screen.getByRole("radiogroup", { name: "Vencimento" });
    expect(list).toHaveAccessibleDescription(description);
    expect(screen.getByText(description)).toBeVisible();

    await userEvent.click(within(list).getByRole("radio", { name: "Próximos 7 dias" }));

    expect(due()).toHaveAccessibleName("Vencimento: Próximos 7 dias");
    expect(within(due()).getByText("Vencimento:")).toHaveClass("sr-only");
    expect(within(due()).getByText("Próximos 7 dias")).not.toHaveClass("sr-only");
  });

  it("names the phone sheet with the list's own name and shows the helper under its title", async () => {
    setViewportWidth(360);
    render(
      <PeriodFilter
        value={{ preset: "hoje", from: null, to: null }}
        onChange={() => undefined}
        kind="due"
        label="Vencimento"
        description="Mostra as contas com alguma parcela que vence no período."
      />,
    );

    await userEvent.click(screen.getByRole("button", { name: "Vencimento: Hoje" }));

    const sheet = screen.getByRole("dialog", { name: "Vencimento" });
    expect(within(sheet).getByText("Mostra as contas com alguma parcela que vence no período.")).toBeInTheDocument();
    expect(within(sheet).getByRole("radiogroup", { name: "Vencimento" })).toHaveAccessibleDescription(
      "Mostra as contas com alguma parcela que vence no período.",
    );
  });

  it("has no helper line unless the list gives one", async () => {
    render(<Controlled />);
    await userEvent.click(trigger());

    expect(screen.getByRole("radiogroup", { name: "Período" })).not.toHaveAttribute("aria-describedby");
  });

  it("keeps the popover inside the screen and lets it scroll, so Aplicar stays reachable", async () => {
    render(<Controlled />);
    await userEvent.click(trigger());

    const list = screen.getByRole("radiogroup", { name: "Período" });
    const popover = list.closest("[data-slot='popover-content']");
    expect(popover).toHaveClass("max-h-(--radix-popover-content-available-height)", "overflow-y-auto");
  });
});
