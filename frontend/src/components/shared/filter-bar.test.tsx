import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { setViewportWidth } from "@/test/match-media";

import { FilterBar } from "./filter-bar";
import { FilterSelect } from "./filter-select";

type Filters = { tipo: string | null; dono: string | null; safra: string | null };

const NONE: Filters = { tipo: null, dono: null, safra: null };

function Bar({
  count,
  onChange = vi.fn(),
  sheetFrom,
}: {
  count: 1 | 3;
  onChange?: (values: Filters) => void;
  sheetFrom?: number;
}) {
  const [values, setValues] = useState<Filters>(NONE);
  const active = Object.values(values).filter(Boolean).length;
  return (
    <>
      <FilterBar
        values={values}
        onChange={(next) => {
          setValues(next);
          onChange(next);
        }}
        filterCount={count}
        sheetFrom={sheetFrom}
        activeCount={active}
        isFiltered={active > 0}
        onClear={() => setValues(NONE)}
        renderFilters={(current, change) => (
          <>
            <FilterSelect
              label="Tipo"
              value={current.tipo}
              onChange={(tipo) => change({ tipo })}
              options={[{ value: "entry", label: "Entrada" }]}
            />
            {count === 3 ? (
              <>
                <FilterSelect
                  label="Dono"
                  value={current.dono}
                  onChange={(dono) => change({ dono })}
                  options={[{ value: "company", label: "Estoque da companhia" }]}
                />
                <FilterSelect
                  label="Safra"
                  value={current.safra}
                  onChange={(safra) => change({ safra })}
                  options={[{ value: "2026", label: "Soja 2025/26" }]}
                />
              </>
            ) : null}
          </>
        )}
      />
      <output>{JSON.stringify(values)}</output>
    </>
  );
}

describe("FilterBar", () => {
  it("applies a filter at once and offers Limpar filtros only when one is active", async () => {
    render(<Bar count={1} />);
    expect(screen.queryByRole("button", { name: "Limpar filtros" })).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("combobox", { name: /^Tipo:/ }));
    await userEvent.click(screen.getByRole("option", { name: "Entrada" }));

    expect(screen.getByRole("status")).toHaveTextContent('"tipo":"entry"');
    await userEvent.click(screen.getByRole("button", { name: "Limpar filtros" }));
    expect(screen.getByRole("status")).toHaveTextContent('"tipo":null');
  });

  it("keeps up to 2 filters inline on a phone", () => {
    setViewportWidth(360);
    render(<Bar count={1} />);

    expect(screen.getByRole("combobox", { name: /^Tipo:/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Filtros/ })).not.toBeInTheDocument();
  });

  it("moves even one filter into the sheet on a phone when the screen asks", async () => {
    setViewportWidth(360);
    const onChange = vi.fn();
    render(<Bar count={1} sheetFrom={1} onChange={onChange} />);

    expect(screen.queryByRole("combobox", { name: /^Tipo:/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Filtros" }));
    const sheet = screen.getByRole("dialog", { name: "Filtros" });
    await userEvent.click(within(sheet).getByRole("combobox", { name: /^Tipo:/ }));
    await userEvent.click(screen.getByRole("option", { name: "Entrada" }));
    await userEvent.click(within(sheet).getByRole("button", { name: "Aplicar" }));

    expect(onChange).toHaveBeenCalledWith({ tipo: "entry", dono: null, safra: null });
  });

  it("keeps the filters inline from 768 px whatever the screen asks for phones", () => {
    render(<Bar count={1} sheetFrom={1} />);

    expect(screen.getByRole("combobox", { name: /^Tipo:/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Filtros/ })).not.toBeInTheDocument();
  });

  it("moves 3 or more filters into a sheet on a phone, applied on Aplicar", async () => {
    setViewportWidth(360);
    const onChange = vi.fn();
    render(<Bar count={3} onChange={onChange} />);

    expect(screen.queryByRole("combobox", { name: /^Tipo:/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Filtros" }));

    const sheet = screen.getByRole("dialog", { name: "Filtros" });
    await userEvent.click(within(sheet).getByRole("combobox", { name: /^Dono:/ }));
    await userEvent.click(screen.getByRole("option", { name: "Estoque da companhia" }));
    expect(onChange).not.toHaveBeenCalled();

    await userEvent.click(within(sheet).getByRole("button", { name: "Aplicar" }));

    expect(onChange).toHaveBeenCalledWith({ tipo: null, dono: "company", safra: null });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Filtros (1)" })).toBeInTheDocument();
  });

  it("clears every filter from the sheet", async () => {
    setViewportWidth(360);
    render(<Bar count={3} />);
    await userEvent.click(screen.getByRole("button", { name: "Filtros" }));
    const sheet = screen.getByRole("dialog", { name: "Filtros" });
    await userEvent.click(within(sheet).getByRole("combobox", { name: /^Safra:/ }));
    await userEvent.click(screen.getByRole("option", { name: "Soja 2025/26" }));
    await userEvent.click(within(sheet).getByRole("button", { name: "Aplicar" }));

    await userEvent.click(screen.getByRole("button", { name: "Filtros (1)" }));
    await userEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Limpar" }));

    expect(screen.getByRole("status")).toHaveTextContent('"safra":null');
  });

  it.each([
    ["Escape", async () => userEvent.keyboard("{Escape}")],
    ["Fechar", async () => userEvent.click(screen.getByRole("button", { name: "Fechar" }))],
    ["Aplicar", async () => userEvent.click(screen.getByRole("button", { name: "Aplicar" }))],
    ["Limpar", async () => userEvent.click(screen.getByRole("button", { name: "Limpar" }))],
  ])("brings the focus back to the Filtros button when the sheet closes with %s", async (_, close) => {
    setViewportWidth(360);
    render(<Bar count={3} />);
    const filters = screen.getByRole("button", { name: "Filtros" });
    expect(filters).toHaveAttribute("aria-expanded", "false");
    expect(filters).toHaveAttribute("aria-haspopup", "dialog");
    filters.focus();
    await userEvent.keyboard("{Enter}");
    expect(screen.getByRole("dialog", { name: "Filtros" })).toBeInTheDocument();
    expect(filters).toHaveAttribute("aria-expanded", "true");

    await close();

    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Filtros" })).toHaveFocus();
  });
});
