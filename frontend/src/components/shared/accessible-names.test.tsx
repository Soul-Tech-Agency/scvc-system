import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { Spinner } from "@/components/ui/spinner";
import { setViewportWidth } from "@/test/match-media";
import { renderWithProviders } from "@/test/render";

import { AsyncCombobox } from "./async-combobox";
import { DataTable, createDataTableColumnHelper } from "./data-table";
import { DateInput } from "./date-input";
import { FilterBar } from "./filter-bar";
import { FilterSelect } from "./filter-select";
import { PendingButton } from "./pending-button";
import { PeriodFilter } from "./period-filter";
import { PermissionsField } from "./permissions-field";
import { QuantityInput } from "./quantity-input";

describe("accessible names of design-system 11: what the shared controls already do", () => {
  it("names the calendar button, the unit, and the pager", async () => {
    renderWithProviders(
      <>
        <DateInput aria-label="Vencimento" value="" onChange={vi.fn()} />
        <QuantityInput aria-label="Quantidade" value={null} onChange={vi.fn()} unit="sc" units={["sc", "kg"]} />
      </>,
    );

    expect(screen.getByRole("button", { name: "Abrir calendário" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Unidade" })).toHaveTextContent("sc");
  });

  it("names the spinner alone and leaves the one in a button without a name", () => {
    render(
      <>
        <Spinner />
        <PendingButton pending pendingLabel="Salvando…">
          Salvar
        </PendingButton>
      </>,
    );

    expect(screen.getAllByRole("status")).toHaveLength(1);
    expect(screen.getByRole("status")).toHaveAccessibleName("Carregando");
    expect(screen.getByRole("button", { name: "Salvando…" })).toBeDisabled();
  });
});

const helper = createDataTableColumnHelper<{ id: string; name: string }>();
const columns = helper.columns([helper.accessor("name", { header: "Nome" })]);
const rows = Array.from({ length: 20 }, (_, index) => ({ id: String(index + 1), name: `Parceiro ${index + 1}` }));

function Pager({ page }: { page: number }) {
  return (
    <DataTable
      caption="Lista de parceiros"
      columns={columns}
      data={rows}
      total={200}
      getRowId={(row) => row.id}
      isPending={false}
      empty={null}
      pagination={{ page, perPage: 20, onPageChange: vi.fn(), onPerPageChange: vi.fn() }}
    />
  );
}

describe("the pager's names (design-system 11)", () => {
  it("names the nav, each page number, and marks the current one", () => {
    render(<Pager page={3} />);

    const nav = screen.getByRole("navigation", { name: "Paginação" });
    expect(within(nav).getByRole("button", { name: "Página 3" })).toHaveAttribute("aria-current", "page");
    expect(within(nav).getByRole("button", { name: "Página 4" })).not.toHaveAttribute("aria-current");
  });

  it("names the previous and the next with 'Ir para a página anterior' and 'Ir para a próxima página'", () => {
    render(<Pager page={3} />);

    expect(screen.getByRole("button", { name: "Ir para a página anterior" })).toHaveTextContent("Anterior");
    expect(screen.getByRole("button", { name: "Ir para a próxima página" })).toHaveTextContent("Próxima");
  });

  it("names the previous and the next the same way on a phone", () => {
    setViewportWidth(360);
    render(<Pager page={3} />);

    expect(screen.getByRole("button", { name: "Ir para a página anterior" })).toHaveTextContent("Anterior");
    expect(screen.getByRole("button", { name: "Ir para a próxima página" })).toHaveTextContent("Próxima");
  });

  it("gives the ellipsis a hidden text that a screen reader reads, 'Mais páginas'", () => {
    render(<Pager page={3} />);

    const text = screen.getByText("Mais páginas", { selector: ".sr-only" });
    expect(text.closest("[aria-hidden='true']")).toBeNull();
  });
});

const CATALOG = ["partner:read", "partner:create", "member:read"];

describe("the permissions matrix's names (design-system 11)", () => {
  it("names the row checkbox 'Marcar linha {recurso}'", () => {
    renderWithProviders(<PermissionsField catalog={CATALOG} value={[]} onChange={vi.fn()} />);

    expect(screen.getByRole("checkbox", { name: "Marcar linha Parceiros" })).toBeInTheDocument();
  });

  it("names the column button 'Marcar coluna {ação}'", () => {
    renderWithProviders(<PermissionsField catalog={CATALOG} value={[]} onChange={vi.fn()} />);

    for (const action of ["Ver", "Criar", "Editar", "Remover"]) {
      expect(screen.getByRole("button", { name: `Marcar coluna ${action}` })).toHaveTextContent(action);
    }
  });
});

function Filters() {
  const [tipo, setTipo] = useState<string | null>(null);
  return (
    <FilterBar
      values={{ tipo }}
      onChange={(next) => setTipo(next.tipo)}
      filterCount={3}
      activeCount={0}
      isFiltered={false}
      onClear={() => setTipo(null)}
      renderFilters={(values, change) => (
        <FilterSelect
          label="Tipo"
          value={values.tipo}
          onChange={(next) => change({ tipo: next })}
          options={[{ value: "customer", label: "Cliente" }]}
        />
      )}
    />
  );
}

describe("the sheets on a phone (design-system 11)", () => {
  it("titles the filter sheet 'Filtros' with the buttons Aplicar and Limpar", async () => {
    setViewportWidth(360);
    render(<Filters />);

    await userEvent.click(screen.getByRole("button", { name: "Filtros" }));

    const sheet = screen.getByRole("dialog", { name: "Filtros" });
    expect(within(sheet).getByRole("button", { name: "Aplicar" })).toBeInTheDocument();
    expect(within(sheet).getByRole("button", { name: "Limpar" })).toBeInTheDocument();
  });

  it("describes the filter sheet with 'Escolha os filtros da lista.'", async () => {
    setViewportWidth(360);
    render(<Filters />);

    await userEvent.click(screen.getByRole("button", { name: "Filtros" }));

    expect(screen.getByRole("dialog", { name: "Filtros" })).toHaveAccessibleDescription(
      "Escolha os filtros da lista.",
    );
  });

  it("titles the period sheet 'Período'", async () => {
    setViewportWidth(360);
    render(<PeriodFilter value={{ preset: "7d", from: null, to: null }} onChange={vi.fn()} />);

    await userEvent.click(screen.getByRole("button", { name: /^Período/ }));

    expect(screen.getByRole("dialog", { name: "Período" })).toBeInTheDocument();
  });

  it("describes the period sheet with 'Escolha o período da lista.'", async () => {
    setViewportWidth(360);
    render(<PeriodFilter value={{ preset: "7d", from: null, to: null }} onChange={vi.fn()} />);

    await userEvent.click(screen.getByRole("button", { name: /^Período/ }));

    expect(screen.getByRole("dialog", { name: "Período" })).toHaveAccessibleDescription(
      "Escolha o período da lista.",
    );
  });

  it("offers the presets as radio options (6.2), not as a listbox", async () => {
    render(<PeriodFilter value={{ preset: "7d", from: null, to: null }} onChange={vi.fn()} />);

    await userEvent.click(screen.getByRole("button", { name: /^Período/ }));

    expect(screen.getByRole("radio", { name: "Últimos 7 dias" })).toBeChecked();
    expect(screen.getAllByRole("radio")).toHaveLength(6);
  });
});

function Picker({ sheetTitle }: { sheetTitle?: string }) {
  return (
    <>
      <label htmlFor="produto">Produto</label>
      <AsyncCombobox
        id="produto"
        value={null}
        selectedLabel={null}
        onChange={vi.fn()}
        options={[{ value: "1", label: "Soja" }]}
        onSearchChange={vi.fn()}
        placeholder="Escolha o produto"
        searchLabel="Buscar produto"
        sheetTitle={sheetTitle}
        emptyText="Nenhum produto encontrado."
        countText={(count) => `${count} produtos`}
      />
    </>
  );
}

describe("the picker's sheet on a phone (design-system 11)", () => {
  it("titles the sheet with the field's label when the screen gives it, and keeps the search labelled apart", async () => {
    setViewportWidth(360);
    render(<Picker sheetTitle="Produto" />);

    await userEvent.click(screen.getByRole("combobox", { name: "Produto" }));

    const sheet = screen.getByRole("dialog", { name: "Produto" });
    expect(within(sheet).getByRole("combobox", { name: "Buscar produto" })).toBeInTheDocument();
  });

  it("never titles the sheet with the search label, even when the screen forgets the title", async () => {
    setViewportWidth(360);
    render(<Picker />);

    await userEvent.click(screen.getByRole("combobox", { name: "Produto" }));

    expect(screen.queryByRole("dialog", { name: "Buscar produto" })).not.toBeInTheDocument();
  });

  it("describes the sheet with 'Digite para buscar e escolha uma opção.'", async () => {
    setViewportWidth(360);
    render(<Picker sheetTitle="Produto" />);

    await userEvent.click(screen.getByRole("combobox", { name: "Produto" }));

    expect(screen.getByRole("dialog", { name: "Produto" })).toHaveAccessibleDescription(
      "Digite para buscar e escolha uma opção.",
    );
  });
});

describe("a visible word is part of the accessible name (WCAG 2.5.3)", () => {
  it("keeps the whole visible text of the period button in its name", () => {
    render(<PeriodFilter value={{ preset: "7d", from: null, to: null }} onChange={vi.fn()} />);

    expect(screen.getByRole("button", { name: /^Período/ })).toHaveAccessibleName(
      expect.stringContaining("Últimos 7 dias"),
    );
  });

  it("keeps the page number in the name of its button", () => {
    render(<Pager page={3} />);

    for (const button of within(screen.getByRole("navigation", { name: "Paginação" })).getAllByRole("button")) {
      const visible = button.textContent?.trim().toLowerCase() ?? "";
      expect((button.getAttribute("aria-label") ?? visible).toLowerCase()).toContain(
        visible.match(/\d+/)?.[0] ?? visible,
      );
    }
  });

  it("keeps the visible 'Tipo: Todos' of a filter in its accessible name", () => {
    render(<FilterSelect label="Tipo" value={null} onChange={vi.fn()} options={[{ value: "customer", label: "Cliente" }]} />);

    const trigger = screen.getByRole("combobox");
    expect(trigger).toHaveTextContent("Tipo: Todos");
    expect(trigger.getAttribute("aria-label")?.toLowerCase() ?? trigger.textContent?.toLowerCase()).toContain(
      "tipo: todos",
    );
  });
});

describe("the calendar button's tooltip on desktop (design-system 11)", () => {
  it("shows the tooltip 'Abrir calendário' on hover", async () => {
    renderWithProviders(<DateInput aria-label="Vencimento" value="" onChange={vi.fn()} />);

    await userEvent.hover(screen.getByRole("button", { name: "Abrir calendário" }));

    expect(await screen.findByRole("tooltip")).toHaveTextContent("Abrir calendário");
  });
});
