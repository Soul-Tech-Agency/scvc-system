import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it } from "vitest";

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
});
