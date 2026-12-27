import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import type { MonthPeriodValue } from "@/lib/month-period";

import { MonthRangeFilter } from "./month-range-filter";

function Controlled({ allowAll = false }: { allowAll?: boolean }) {
  const [value, setValue] = useState<MonthPeriodValue>({ preset: "mes", from: null, to: null });
  return (
    <>
      <MonthRangeFilter value={value} onChange={setValue} allowAll={allowAll} />
      <output>{JSON.stringify(value)}</output>
    </>
  );
}

describe("MonthRangeFilter (6.2)", () => {
  it("marks a chosen period, and not the screen's default when told so", () => {
    const value: MonthPeriodValue = { preset: "3m", from: null, to: null };
    const { rerender } = render(<MonthRangeFilter value={value} onChange={() => undefined} />);
    expect(screen.getByRole("button", { name: /^Meses/ })).toHaveAttribute("data-active", "true");

    rerender(<MonthRangeFilter value={value} active={false} onChange={() => undefined} />);
    expect(screen.getByRole("button", { name: /^Meses/ })).toHaveAttribute("data-active", "false");
  });

  it("names the period with the hidden word Meses and offers the presets", async () => {
    render(<Controlled />);

    await userEvent.click(screen.getByRole("button", { name: "Meses: Este mês" }));

    const presets = screen.getAllByRole("radio").map((radio) => radio.textContent);
    expect(presets).toEqual([
      "Este mês",
      "Mês passado",
      "Últimos 3 meses",
      "Últimos 6 meses",
      "Este ano",
      "Personalizado",
    ]);

    await userEvent.click(screen.getByRole("radio", { name: "Últimos 3 meses" }));

    expect(screen.getByRole("status")).toHaveTextContent('{"preset":"3m","from":null,"to":null}');
    expect(screen.getByRole("button", { name: "Meses: Últimos 3 meses" })).toBeInTheDocument();
  });

  it("offers Todo o período only where the screen enables it", async () => {
    render(<Controlled allowAll />);

    await userEvent.click(screen.getByRole("button", { name: "Meses: Este mês" }));

    expect(screen.getByRole("radio", { name: "Todo o período" })).toBeInTheDocument();
  });

  it("takes two months and refuses an end before the start", async () => {
    render(<Controlled />);

    await userEvent.click(screen.getByRole("button", { name: "Meses: Este mês" }));
    await userEvent.click(screen.getByRole("radio", { name: "Personalizado" }));
    await userEvent.type(screen.getByRole("textbox", { name: "De" }), "092026");
    await userEvent.type(screen.getByRole("textbox", { name: "Até" }), "072026");
    await userEvent.click(screen.getByRole("button", { name: "Aplicar" }));

    expect(screen.getByText("O mês final não pode ser antes do inicial.")).toBeInTheDocument();

    await userEvent.clear(screen.getByRole("textbox", { name: "Até" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Até" }), "112026");
    await userEvent.click(screen.getByRole("button", { name: "Aplicar" }));

    expect(screen.getByRole("status")).toHaveTextContent(
      '{"preset":"personalizado","from":"2026-09","to":"2026-11"}',
    );
    expect(screen.getByRole("button", { name: "Meses: 09/2026 a 11/2026" })).toBeInTheDocument();
  });

  it("chooses the month with Enter in the grid, and applies only with Enter in the month", async () => {
    const onChange = vi.fn();
    render(
      <MonthRangeFilter value={{ preset: "personalizado", from: "2026-08", to: "2026-10" }} onChange={onChange} />,
    );
    await userEvent.click(screen.getByRole("button", { name: /^Meses/ }));
    await userEvent.click(screen.getAllByRole("button", { name: "Abrir os meses" })[0]);
    act(() => screen.getByRole("button", { name: "setembro de 2026" }).focus());

    await userEvent.keyboard("{Enter}");

    const from = screen.getByRole("textbox", { name: "De" });
    expect(from).toHaveValue("09/2026");
    expect(onChange).not.toHaveBeenCalled();

    await userEvent.click(from);
    await userEvent.keyboard("{Enter}");
    expect(onChange).toHaveBeenCalledExactlyOnceWith({ preset: "personalizado", from: "2026-09", to: "2026-10" });
  });

  it("asks for a month that is missing or invalid", async () => {
    render(<Controlled />);

    await userEvent.click(screen.getByRole("button", { name: "Meses: Este mês" }));
    await userEvent.click(screen.getByRole("radio", { name: "Personalizado" }));
    await userEvent.type(screen.getByRole("textbox", { name: "De" }), "132026");
    await userEvent.click(screen.getByRole("button", { name: "Aplicar" }));

    expect(screen.getByText("Mês inválido. Use mm/aaaa.")).toBeInTheDocument();
    expect(screen.getByText("Informe o mês.")).toBeInTheDocument();
  });
});
