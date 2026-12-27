import { QueryClientProvider, useQuery } from "@tanstack/react-query";
import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { giveUpAndPress, neverFinishLeaving } from "@/test/leaving-layers";
import { setViewportWidth } from "@/test/match-media";
import { createTestQueryClient } from "@/test/render";

import { FilterBar, needsMoreFilters } from "./filter-bar";
import { FilterField } from "./filter-field";
import { FilterSelect } from "./filter-select";

type Filters = { tipo: string | null; dono: string | null; safra: string | null };

const NONE: Filters = { tipo: null, dono: null, safra: null };

function Bar({
  count,
  onChange = vi.fn(),
  sheetFrom,
  canApply,
  onApplyBlocked,
}: {
  count: 1 | 3;
  canApply?: boolean;
  onApplyBlocked?: () => void;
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
        canApply={canApply}
        onApplyBlocked={onApplyBlocked}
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

  it("sizes Limpar filtros like the chips on desktop and keeps the touch size on a phone", async () => {
    const { unmount } = render(<Bar count={1} />);
    await userEvent.click(screen.getByRole("combobox", { name: /^Tipo:/ }));
    await userEvent.click(screen.getByRole("option", { name: "Entrada" }));
    expect(screen.getByRole("button", { name: "Limpar filtros" })).toHaveAttribute("data-size", "sm");
    unmount();

    setViewportWidth(360);
    render(<Bar count={1} />);
    await userEvent.click(screen.getByRole("combobox", { name: /^Tipo:/ }));
    await userEvent.click(screen.getByRole("option", { name: "Entrada" }));
    expect(screen.getByRole("button", { name: "Limpar filtros" })).toHaveAttribute("data-size", "default");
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

type MoreValues = { situacao: string | null; produto: string | null; safra: string | null };
const NO_MORE: MoreValues = { situacao: null, produto: null, safra: null };

function MoreBar({
  inline = false,
  moreMode,
  onChange = vi.fn(),
  canApply,
  onApplyBlocked,
}: {
  inline?: boolean;
  moreMode?: "immediate" | "confirm";
  canApply?: boolean;
  onApplyBlocked?: () => void;
  onChange?: (values: MoreValues) => void;
}) {
  const [values, setValues] = useState<MoreValues>(NO_MORE);
  const moreActive = [values.produto, values.safra].filter(Boolean).length;
  const chips = [
    values.produto
      ? { key: "produto", label: "Produto", value: "Soja", onRemove: () => setValues((c) => ({ ...c, produto: null })) }
      : null,
    values.safra
      ? { key: "safra", label: "Safra", value: "2025/26", onRemove: () => setValues((c) => ({ ...c, safra: null })) }
      : null,
  ].filter((chip) => chip !== null);
  return (
    <>
      <FilterBar
        search={
          <div role="search">
            <input aria-label="Buscar" />
          </div>
        }
        values={values}
        moreMode={moreMode}
        canApply={canApply}
        onApplyBlocked={onApplyBlocked}
        onChange={(next) => {
          setValues(next);
          onChange(next);
        }}
        filterCount={3}
        activeCount={moreActive + (values.situacao ? 1 : 0)}
        sheetActiveCount={moreActive + (inline || !values.situacao ? 0 : 1)}
        moreActiveCount={moreActive}
        chips={chips}
        isFiltered={moreActive > 0 || values.situacao !== null}
        onClear={() => setValues(NO_MORE)}
        renderFilters={(current, change) => (
          <FilterField kind="select" phone={inline ? "inline" : "sheet"}>
            <FilterSelect
              label="Situação"
              value={current.situacao}
              onChange={(situacao) => change({ situacao })}
              options={[{ value: "open", label: "Abertos" }]}
            />
          </FilterField>
        )}
        renderMore={(current, change) => (
          <>
            <FilterField kind="select">
              <FilterSelect
                label="Produto"
                value={current.produto}
                onChange={(produto) => change({ produto })}
                options={[{ value: "soy", label: "Soja" }]}
              />
            </FilterField>
            <FilterField kind="select">
              <FilterSelect
                label="Safra"
                value={current.safra}
                onChange={(safra) => change({ safra })}
                options={[{ value: "2026", label: "2025/26" }]}
              />
            </FilterField>
          </>
        )}
      />
      <output>{JSON.stringify(values)}</output>
    </>
  );
}

async function pick(name: RegExp, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name }));
  await userEvent.click(screen.getByRole("option", { name: option }));
}

describe("FilterBar with Mais filtros", () => {
  it("groups the bar and keeps the Mais filtros panel closed until opened", async () => {
    render(<MoreBar />);

    expect(screen.getByRole("group", { name: "Filtros da lista" })).toBeInTheDocument();
    const trigger = screen.getByRole("button", { name: "Mais filtros" });
    expect(trigger).toHaveAttribute("aria-haspopup", "dialog");
    expect(trigger).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByRole("combobox", { name: /^Produto:/ })).not.toBeInTheDocument();

    await userEvent.click(trigger);

    const panel = screen.getByRole("dialog", { name: "Mais filtros" });
    expect(trigger).toHaveAttribute("aria-expanded", "true");
    expect(within(panel).getByRole("combobox", { name: /^Produto:/ })).toBeInTheDocument();
    expect(within(panel).getByRole("combobox", { name: /^Safra:/ })).toBeInTheDocument();
  });

  it("applies a hidden filter at once, counts it in the trigger and shows its chip", async () => {
    const onChange = vi.fn();
    render(<MoreBar onChange={onChange} />);
    await userEvent.click(screen.getByRole("button", { name: "Mais filtros" }));

    await pick(/^Produto:/, "Soja");

    expect(onChange).toHaveBeenCalledWith({ situacao: null, produto: "soy", safra: null });
    expect(screen.getByRole("button", { name: "Mais filtros 1 filtro ativo" })).toBeInTheDocument();
    const list = screen.getByRole("list", { name: "Filtros aplicados" });
    expect(within(list).getByRole("button", { name: "Produto: Soja (remover filtro)" })).toBeInTheDocument();
  });

  it("does not repeat a visible filter as a chip", async () => {
    render(<MoreBar />);
    await pick(/^Situação:/, "Abertos");

    expect(screen.queryByRole("list", { name: "Filtros aplicados" })).not.toBeInTheDocument();
  });

  it("closes with Esc and Fechar and returns the focus to the trigger", async () => {
    render(<MoreBar />);
    const trigger = screen.getByRole("button", { name: "Mais filtros" });
    await userEvent.click(trigger);
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(trigger).toHaveFocus();

    await userEvent.click(trigger);
    await userEvent.click(screen.getByRole("button", { name: "Fechar" }));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(trigger).toHaveFocus();
  });

  it("refuses Aplicar in the phone sheet while canApply is false, keeping it open and reporting each click", async () => {
    setViewportWidth(360);
    const onChange = vi.fn();
    const onApplyBlocked = vi.fn();
    render(<Bar count={3} onChange={onChange} canApply={false} onApplyBlocked={onApplyBlocked} />);
    await userEvent.click(screen.getByRole("button", { name: "Filtros" }));
    const sheet = screen.getByRole("dialog", { name: "Filtros" });
    await userEvent.click(within(sheet).getByRole("combobox", { name: /^Dono:/ }));
    await userEvent.click(screen.getByRole("option", { name: "Estoque da companhia" }));

    const apply = within(sheet).getByRole("button", { name: "Aplicar" });
    await userEvent.click(apply);
    await userEvent.click(apply);

    expect(onChange).not.toHaveBeenCalled();
    expect(onApplyBlocked).toHaveBeenCalledTimes(2);
    expect(screen.getByRole("dialog", { name: "Filtros" })).toBeInTheDocument();
  });

  it("applies normally by default", async () => {
    setViewportWidth(360);
    const onApplyBlocked = vi.fn();
    render(<Bar count={3} onApplyBlocked={onApplyBlocked} />);
    await userEvent.click(screen.getByRole("button", { name: "Filtros" }));
    const apply = within(screen.getByRole("dialog", { name: "Filtros" })).getByRole("button", { name: "Aplicar" });
    await userEvent.click(apply);
    expect(onApplyBlocked).not.toHaveBeenCalled();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("waits for Aplicar when the screen asks for a confirmed panel", async () => {
    const onChange = vi.fn();
    render(<MoreBar moreMode="confirm" onChange={onChange} />);
    await userEvent.click(screen.getByRole("button", { name: "Mais filtros" }));

    await pick(/^Produto:/, "Soja");
    expect(onChange).not.toHaveBeenCalled();

    await userEvent.click(screen.getByRole("button", { name: "Aplicar" }));
    expect(onChange).toHaveBeenCalledWith({ situacao: null, produto: "soy", safra: null });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("refuses Aplicar in the confirmed panel while canApply is false, keeping it open and reporting each click", async () => {
    const onChange = vi.fn();
    const onApplyBlocked = vi.fn();
    render(<MoreBar moreMode="confirm" onChange={onChange} canApply={false} onApplyBlocked={onApplyBlocked} />);
    await userEvent.click(screen.getByRole("button", { name: "Mais filtros" }));
    await pick(/^Produto:/, "Soja");

    await userEvent.click(screen.getByRole("button", { name: "Aplicar" }));
    await userEvent.click(screen.getByRole("button", { name: "Aplicar" }));

    expect(onChange).not.toHaveBeenCalled();
    expect(onApplyBlocked).toHaveBeenCalledTimes(2);
    expect(screen.getByRole("dialog", { name: "Mais filtros" })).toBeInTheDocument();
  });

  it("moves focus to the next chip, then the previous one, then Mais filtros when a chip is removed", async () => {
    render(<MoreBar />);
    await userEvent.click(screen.getByRole("button", { name: "Mais filtros" }));
    await pick(/^Produto:/, "Soja");
    await pick(/^Safra:/, "2025/26");
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByRole("button", { name: "Produto: Soja (remover filtro)" }));
    expect(screen.getByRole("button", { name: "Safra: 2025/26 (remover filtro)" })).toHaveFocus();
    expect(screen.getByRole("status")).toHaveTextContent('"produto":null');

    await userEvent.click(screen.getByRole("button", { name: "Safra: 2025/26 (remover filtro)" }));
    expect(screen.getByRole("button", { name: "Mais filtros" })).toHaveFocus();
    expect(screen.queryByRole("list", { name: "Filtros aplicados" })).not.toBeInTheDocument();
  });

  it("uses a single Limpar filtros that clears visible and hidden filters", async () => {
    render(<MoreBar />);
    await pick(/^Situação:/, "Abertos");
    await userEvent.click(screen.getByRole("button", { name: "Mais filtros" }));
    await pick(/^Safra:/, "2025/26");
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByRole("button", { name: "Limpar filtros" }));

    expect(screen.getByRole("status")).toHaveTextContent('{"situacao":null,"produto":null,"safra":null}');
  });

  it("brings the focus back to the search box after Limpar filtros", async () => {
    render(<MoreBar />);
    await pick(/^Situação:/, "Abertos");

    await userEvent.click(screen.getByRole("button", { name: "Limpar filtros" }));

    expect(screen.getByRole("textbox", { name: "Buscar" })).toHaveFocus();
  });

  it("puts everything in the sheet as Filtros (n) on a phone and applies on Aplicar", async () => {
    setViewportWidth(360);
    const onChange = vi.fn();
    render(<MoreBar onChange={onChange} />);

    expect(screen.queryByRole("combobox", { name: /^Situação:/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Filtros" }));
    const sheet = screen.getByRole("dialog", { name: "Filtros" });
    expect(within(sheet).getByRole("heading", { level: 3, name: "Principais" })).toBeInTheDocument();
    expect(within(sheet).getByRole("heading", { level: 3, name: "Outros" })).toBeInTheDocument();

    await userEvent.click(within(sheet).getByRole("combobox", { name: /^Produto:/ }));
    await userEvent.click(screen.getByRole("option", { name: "Soja" }));
    expect(onChange).not.toHaveBeenCalled();
    await userEvent.click(within(sheet).getByRole("button", { name: "Aplicar" }));

    expect(onChange).toHaveBeenCalledWith({ situacao: null, produto: "soy", safra: null });
    const trigger = screen.getByRole("button", { name: "Filtros (1)" });
    expect(trigger).toHaveFocus();
  });

  it("keeps the phone-inline filter in the bar, out of the sheet, and calls the button Mais filtros", async () => {
    setViewportWidth(360);
    render(<MoreBar inline />);

    expect(screen.getByRole("combobox", { name: /^Situação:/ })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Mais filtros" }));
    const sheet = screen.getByRole("dialog", { name: "Filtros" });
    expect(within(sheet).queryByRole("combobox", { name: /^Situação:/ })).not.toBeInTheDocument();
    expect(within(sheet).getByRole("combobox", { name: /^Produto:/ })).toBeInTheDocument();
  });

  it("shows a chip on desktop and on a phone unless it is marked show phone", () => {
    const chip = { key: "k", label: "Produto", value: "Soja", onRemove: vi.fn() };
    const props = { values: {}, onChange: vi.fn(), filterCount: 1, activeCount: 1, isFiltered: true, onClear: vi.fn(), chips: [chip] };
    const { unmount } = render(<FilterBar {...props} />);
    expect(screen.getByRole("list", { name: "Filtros aplicados" })).toBeInTheDocument();
    unmount();

    setViewportWidth(360);
    render(<FilterBar {...props} />);
    expect(screen.getByRole("list", { name: "Filtros aplicados" })).toBeInTheDocument();
  });

  it("shows chips of phone-only filters on a phone and hides them on desktop", () => {
    const chip = { key: "k", label: "Situação", value: "Abertos", onRemove: vi.fn(), show: "phone" as const };
    const props = { values: {}, onChange: vi.fn(), filterCount: 1, activeCount: 1, isFiltered: true, onClear: vi.fn(), chips: [chip] };
    const { unmount } = render(<FilterBar {...props} />);
    expect(screen.queryByRole("list", { name: "Filtros aplicados" })).not.toBeInTheDocument();
    unmount();

    setViewportWidth(360);
    render(<FilterBar {...props} />);
    expect(screen.getByRole("list", { name: "Filtros aplicados" })).toBeInTheDocument();
  });
});

describe("FilterBar confirm mode and breakpoints", () => {
  it("keeps the draft when the confirmed panel closes without Aplicar", async () => {
    const onChange = vi.fn();
    render(<MoreBar moreMode="confirm" onChange={onChange} />);
    await userEvent.click(screen.getByRole("button", { name: "Mais filtros" }));
    await pick(/^Produto:/, "Soja");
    await userEvent.keyboard("{Escape}");

    await userEvent.click(screen.getByRole("button", { name: "Mais filtros" }));

    expect(screen.getByRole("combobox", { name: /^Produto: Soja/ })).toBeInTheDocument();
    expect(onChange).not.toHaveBeenCalled();
  });

  it("does not apply with a key pressed while the panel is still leaving after Esc", async () => {
    neverFinishLeaving();
    const onChange = vi.fn();
    render(<MoreBar moreMode="confirm" onChange={onChange} />);
    await userEvent.click(screen.getByRole("button", { name: "Mais filtros" }));
    const apply = screen.getByRole("button", { name: "Aplicar" });
    act(() => apply.focus());

    await giveUpAndPress(apply, "{Enter}");

    expect(onChange).not.toHaveBeenCalled();
  });

  it("renders no empty block on a phone when nothing is inline", () => {
    setViewportWidth(360);
    render(<MoreBar />);

    expect(screen.getByRole("group", { name: "Filtros da lista" }).querySelector(".empty\\:hidden:empty")).not.toBeNull();
  });
});

describe("FilterBar on paper, on a phone", () => {
  const line = () => document.querySelector("[data-slot=filters-on-paper]")?.getAttribute("data-text") ?? null;

  function PaperBar({ fetchName }: { fetchName: () => Promise<string> }) {
    const [values, setValues] = useState<Filters>(NONE);
    return (
      <FilterBar
        values={values}
        onChange={setValues}
        filterCount={3}
        activeCount={0}
        isFiltered={false}
        onClear={() => setValues(NONE)}
        renderFilters={(current, change) => (
          <>
            <FilterField kind="select">
              <FilterSelect
                label="Situação"
                allLabel="Em aberto"
                value={current.tipo}
                onChange={(tipo) => change({ tipo })}
                options={[{ value: "paid", label: "Pagas" }]}
              />
            </FilterField>
            <NamedFilter fetchName={fetchName} />
          </>
        )}
      />
    );
  }

  function NamedFilter({ fetchName }: { fetchName: () => Promise<string> }) {
    useQuery({ queryKey: ["name"], queryFn: fetchName });
    return null;
  }

  it("says the applied filters, the default one included, and not the draft of the open sheet", async () => {
    setViewportWidth(360);
    const fetchName = vi.fn(async () => "Ana");
    render(
      <QueryClientProvider client={createTestQueryClient()}>
        <PaperBar fetchName={fetchName} />
      </QueryClientProvider>,
    );
    expect(line()).toBe("Filtros: Situação Em aberto");
    expect(screen.queryByRole("combobox", { hidden: true })).not.toBeInTheDocument();
    expect(fetchName).not.toHaveBeenCalled();

    await userEvent.click(screen.getByRole("button", { name: "Filtros" }));
    await userEvent.click(screen.getByRole("combobox", { name: /^Situação/ }));
    await userEvent.click(screen.getByRole("option", { name: "Pagas" }));
    expect(line()).toBe("Filtros: Situação Em aberto");

    await userEvent.click(screen.getByRole("button", { name: "Aplicar" }));
    expect(line()).toBe("Filtros: Situação Pagas");
  });

  it.each([360, 1280])("prints the label of a chip once, and nothing for one that takes everything, at %i px", (width) => {
    setViewportWidth(width);
    const bar = (value: string) => (
      <FilterBar
        values={NONE}
        onChange={vi.fn()}
        filterCount={3}
        activeCount={1}
        isFiltered
        onClear={vi.fn()}
        renderFilters={() => null}
        chips={[{ key: "periodo", label: "Período", value, onRemove: vi.fn(), show: "phone" }]}
      />
    );
    const { rerender } = render(bar("Período: Todo o período"));
    expect(line()).toBeNull();
    if (width < 768) expect(screen.getByRole("button", { name: "Período: Todo o período (remover filtro)" })).toBeInTheDocument();
    rerender(bar("Período: Últimos 7 dias"));
    expect(line()).toBe("Filtros: Período Últimos 7 dias");
  });
});

describe("needsMoreFilters", () => {
  it("keeps up to 4 filters visible and parametrizes the limit", () => {
    expect(needsMoreFilters(4)).toBe(false);
    expect(needsMoreFilters(5)).toBe(true);
    expect(needsMoreFilters(4, 3)).toBe(true);
  });
});

describe("FilterBar accessibility", () => {
  it("has no serious violations with the panel closed and open", async () => {
    const { container } = render(<MoreBar />);
    expect(await seriousAxeViolations(container)).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Mais filtros" }));
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("has no serious violations in the phone sheet", async () => {
    setViewportWidth(360);
    render(<MoreBar />);
    await userEvent.click(screen.getByRole("button", { name: "Filtros" }));

    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });
});
