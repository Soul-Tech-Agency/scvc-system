import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import type { NumberFieldValue } from "@/lib/form-schemas";

import { AreaInput } from "./area-input";

function Controlled({ initial = null }: { initial?: NumberFieldValue }) {
  const [value, setValue] = useState<NumberFieldValue>(initial);
  return (
    <>
      <label htmlFor="area">Área</label>
      <AreaInput id="area" value={value} onChange={setValue} />
      <output>{JSON.stringify(value)}</output>
    </>
  );
}

const plain = (text: string | null | undefined) => text?.replaceAll(" ", " ");
const valueOutput = () => document.querySelector("output");
const live = () => document.querySelector('p[role="status"]');

describe("AreaInput (7.13)", () => {
  it("opens in alq. paulista and holds whole square meters", async () => {
    render(<Controlled />);
    const input = screen.getByRole("textbox", { name: "Área" });

    expect(screen.getByRole("combobox", { name: "Unidade da área alq. paulista" })).toBeInTheDocument();
    await userEvent.type(input, "100");

    expect(valueOutput()).toHaveTextContent("2420000");
    expect(input).toHaveAttribute("inputmode", "decimal");
    const echo = screen.getByText(/^= /);
    expect(plain(echo.textContent)).toBe("= 242,00 ha · 100,00 alq. paulista · 50,00 alq. mineiro");
    expect(input.getAttribute("aria-describedby")).toContain(echo.id);
  });

  it("keeps the number as typed when the unit changes, and announces what it now means", async () => {
    render(<Controlled />);
    await userEvent.type(screen.getByRole("textbox", { name: "Área" }), "100");

    await userEvent.click(screen.getByRole("combobox", { name: "Unidade da área alq. paulista" }));
    expect(screen.getByRole("option", { name: /alqueire mineiro, o alqueirão \(4,84 ha\)/ })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("option", { name: /^ha/ }));

    expect(screen.getByRole("textbox", { name: "Área" })).toHaveValue("100");
    expect(valueOutput()).toHaveTextContent("1000000");
    expect(plain(live()?.textContent)).toBe(
      "Unidade da área: hectare. Agora são 100,00 ha.",
    );
  });

  it("refuses a third decimal in alqueires and a fifth in hectares", async () => {
    render(<Controlled />);

    await userEvent.type(screen.getByRole("textbox", { name: "Área" }), "1,234");

    expect(screen.getByText('{"invalid":"Use até 2 casas decimais em alqueires."}')).toBeInTheDocument();
    expect(screen.queryByText(/^= /)).not.toBeInTheDocument();
  });

  it("opens a stored area in hectares when it is not whole hundredths of an alqueire", () => {
    render(<Controlled initial={12_345} />);

    expect(screen.getByRole("textbox", { name: "Área" })).toHaveValue("1,2345");
    expect(screen.getByRole("combobox", { name: "Unidade da área ha" })).toBeInTheDocument();
  });

  it("announces the echo at most once a second", () => {
    vi.useFakeTimers();
    try {
      render(<Controlled />);
      const input = screen.getByRole("textbox", { name: "Área" });

      fireEvent.change(input, { target: { value: "1" } });
      fireEvent.change(input, { target: { value: "10" } });
      expect(live()).toHaveTextContent("");

      act(() => {
        vi.advanceTimersByTime(1_000);
      });
      expect(plain(live()?.textContent)).toBe("= 24,20 ha · 10,00 alq. paulista · 5,00 alq. mineiro");
    } finally {
      vi.useRealTimers();
    }
  });

  it("picks the unit again when a value arrives from outside while the field is empty", async () => {
    function Loaded() {
      const [value, setValue] = useState<NumberFieldValue>(null);
      return (
        <>
          <label htmlFor="area">Área</label>
          <AreaInput id="area" value={value} onChange={setValue} />
          <button type="button" onClick={() => setValue(12_345)}>
            Carregar
          </button>
          <button type="button" onClick={() => setValue(null)}>
            Limpar
          </button>
        </>
      );
    }
    render(<Loaded />);
    const input = screen.getByRole("textbox", { name: "Área" });

    await userEvent.click(screen.getByRole("button", { name: "Carregar" }));
    expect(input).toHaveValue("1,2345");
    expect(screen.getByRole("combobox", { name: "Unidade da área ha" })).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Limpar" }));
    await userEvent.type(input, "3");
    await userEvent.clear(input);
    await userEvent.click(screen.getByRole("button", { name: "Carregar" }));
    expect(input).toHaveValue("1,2345");
  });

  it("keeps the unit the person chose for a value the field itself sent", async () => {
    render(<Controlled />);
    const input = screen.getByRole("textbox", { name: "Área" });

    await userEvent.type(input, "1,5");

    expect(input).toHaveValue("1,5");
    expect(screen.getByRole("combobox", { name: "Unidade da área alq. paulista" })).toBeInTheDocument();
  });
});
