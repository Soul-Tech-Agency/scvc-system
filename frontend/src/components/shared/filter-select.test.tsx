import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";

import { FilterBarContext } from "./filter-bar";
import { FilterSelect } from "./filter-select";

const TYPES = [
  { value: "customer", label: "Cliente" },
  { value: "producer", label: "Produtor" },
];

function Controlled({ initial = null }: { initial?: string | null }) {
  const [value, setValue] = useState<string | null>(initial);
  return (
    <>
      <FilterSelect
        label="Tipo"
        value={value}
        onChange={setValue}
        options={TYPES}
        allOptionLabel="Todos os tipos"
      />
      <output>{value ?? "todos"}</output>
    </>
  );
}

describe("FilterSelect", () => {
  it("says what it filters while closed", () => {
    render(<Controlled />);

    const trigger = screen.getByRole("combobox", { name: /^Tipo:/ });
    expect(trigger).toHaveTextContent("Tipo: Todos");
  });

  it("marks a chosen value, and not the screen's default when told so", () => {
    const props = { label: "Tipo", value: "customer", onChange: () => undefined, options: TYPES };
    const { rerender } = render(<FilterSelect {...props} />);
    expect(screen.getByRole("combobox")).toHaveAttribute("data-active", "true");

    rerender(<FilterSelect {...props} active={false} />);
    expect(screen.getByRole("combobox")).toHaveAttribute("data-active", "false");
  });

  it("chooses an option and goes back to all", async () => {
    render(<Controlled />);

    await userEvent.click(screen.getByRole("combobox", { name: /^Tipo:/ }));
    await userEvent.click(screen.getByRole("option", { name: "Produtor" }));
    expect(screen.getByRole("combobox", { name: /^Tipo:/ })).toHaveTextContent("Tipo: Produtor");
    expect(screen.getByRole("status")).toHaveTextContent("producer");

    await userEvent.click(screen.getByRole("combobox", { name: /^Tipo:/ }));
    await userEvent.click(screen.getByRole("option", { name: "Todos os tipos" }));
    expect(screen.getByRole("status")).toHaveTextContent("todos");
  });

  it("shows all for a value it does not know", () => {
    render(<Controlled initial="unknown" />);

    expect(screen.getByRole("combobox", { name: /^Tipo:/ })).toHaveTextContent("Tipo: Todos");
  });

  it("can be disabled with a line that says why", () => {
    render(
      <FilterSelect
        label="Tipo"
        value={null}
        onChange={() => undefined}
        options={TYPES}
        disabled
        description="Escolha uma categoria."
      />,
    );

    const trigger = screen.getByRole("combobox", { name: "Tipo: Todos" });
    expect(trigger).toBeDisabled();
    expect(trigger).toHaveAccessibleDescription("Escolha uma categoria.");
    expect(screen.getByText("Escolha uma categoria.")).toBeVisible();
  });

  it("writes the line beside the control in the bar, and under it in Mais filtros", () => {
    const described = (
      <FilterSelect label="Tipo" value={null} onChange={() => undefined} options={TYPES} description="Escolha uma categoria." />
    );
    const { rerender } = render(described);
    expect(screen.getByText("Escolha uma categoria.").parentElement).toHaveClass("md:flex-row");

    rerender(
      <FilterBarContext.Provider
        value={{ surface: "popover", registerInline: () => () => undefined, reportOnPaper: () => undefined }}
      >
        {described}
      </FilterBarContext.Provider>,
    );
    expect(screen.getByText("Escolha uma categoria.").parentElement).not.toHaveClass("md:flex-row");
  });

  it("stays enabled and with no description by default", () => {
    render(<Controlled />);

    const trigger = screen.getByRole("combobox", { name: /^Tipo:/ });
    expect(trigger).toBeEnabled();
    expect(trigger).not.toHaveAttribute("aria-describedby");
  });
});
