import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import Link from "next/link";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { setViewportWidth } from "@/test/match-media";

import { AsyncCombobox, type AsyncComboboxProps, type ComboboxOption } from "./async-combobox";
import { SEARCH_DEBOUNCE_MS } from "./search-input";

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
});

afterEach(() => {
  vi.useRealTimers();
});

const user = () => userEvent.setup({ advanceTimers: vi.advanceTimersByTime });

const PRODUCTS: ComboboxOption[] = [
  { value: "1", label: "Soja", description: "Grãos · Soja · kg" },
  { value: "2", label: "Diesel S10", description: "Combustíveis · Diesel S10 · L" },
];

function Picker(props: Partial<AsyncComboboxProps> & { onSearch?: (search: string) => void }) {
  const [value, setValue] = useState<string | null>(null);
  const [label, setLabel] = useState<string | null>(null);
  const { onSearch = vi.fn(), ...rest } = props;
  return (
    <>
      <label htmlFor="product">Produto</label>
      <AsyncCombobox
        id="product"
        value={value}
        selectedLabel={label}
        onChange={(option) => {
          setValue(option?.value ?? null);
          setLabel(option?.label ?? null);
        }}
        options={PRODUCTS}
        onSearchChange={onSearch}
        placeholder="Escolha o produto"
        searchLabel="Buscar produto"
        emptyText="Nenhum produto encontrado."
        countText={(count) => `${count} produtos`}
        {...rest}
      />
      <output>{value ?? "nenhum"}</output>
    </>
  );
}

describe("AsyncCombobox", () => {
  it("shows the placeholder, opens the options, and chooses one with the keyboard", async () => {
    render(<Picker />);
    const trigger = screen.getByRole("combobox", { name: "Produto" });
    expect(trigger).toHaveAttribute("aria-expanded", "false");
    expect(trigger).toHaveTextContent("Escolha o produto");

    await user().click(trigger);

    expect(screen.getByRole("option", { name: /Soja/ })).toBeInTheDocument();
    expect(screen.getByText("2 produtos")).toHaveClass("sr-only");
    await user().keyboard("{ArrowDown}{Enter}");

    expect(screen.getByRole("status")).toHaveTextContent("2");
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveAttribute("title", "Diesel S10");
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Diesel S10");
  });

  it("searches through the API after 300 ms", async () => {
    const onSearch = vi.fn();
    render(<Picker onSearch={onSearch} />);
    await user().click(screen.getByRole("combobox", { name: "Produto" }));

    await user().type(screen.getByRole("combobox", { name: "Buscar produto" }), "soj");
    expect(onSearch).not.toHaveBeenCalled();
    act(() => {
      vi.advanceTimersByTime(300);
    });

    expect(onSearch).toHaveBeenCalledTimes(1);
    expect(onSearch).toHaveBeenCalledWith("soj");
  });

  it("shows skeletons while loading", async () => {
    render(<Picker isLoading options={[]} />);

    await user().click(screen.getByRole("combobox", { name: "Produto" }));

    expect(screen.getAllByTestId("combobox-skeleton")).toHaveLength(3);
    expect(screen.getByText("Carregando…")).toBeInTheDocument();
  });

  it("offers to try again on error", async () => {
    const onRetry = vi.fn();
    render(<Picker isError options={[]} onRetry={onRetry} />);
    await user().click(screen.getByRole("combobox", { name: "Produto" }));

    await user().click(screen.getByRole("option", { name: "Não foi possível carregar. Tentar de novo." }));

    expect(onRetry).toHaveBeenCalledTimes(1);
  });

  it("says nothing was found, with the create link the screen gives", async () => {
    render(
      <Picker options={[]} emptyAction={<Link href="/estoque/produtos/novo">Cadastrar produto</Link>} />,
    );

    await user().click(screen.getByRole("combobox", { name: "Produto" }));

    expect(screen.getByText("Nenhum produto encontrado.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar produto" })).toBeInTheDocument();
  });

  it("says when there are more results than listed", async () => {
    render(<Picker hasMore />);

    await user().click(screen.getByRole("combobox", { name: "Produto" }));

    expect(screen.getByText("Digite para encontrar outros.")).toBeInTheDocument();
  });

  it("clears an optional choice", async () => {
    render(<Picker clearLabel="Limpar produto" />);
    await user().click(screen.getByRole("combobox", { name: "Produto" }));
    await user().click(screen.getByRole("option", { name: /Soja/ }));
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveAttribute("data-clearable", "true");

    await user().click(screen.getByRole("button", { name: "Limpar produto" }));
    expect(screen.getByRole("combobox", { name: "Produto" })).not.toHaveAttribute("data-clearable");
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveFocus();

    expect(screen.getByRole("status")).toHaveTextContent("nenhum");
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Escolha o produto");
  });

  it("opens as a bottom sheet on a phone", async () => {
    setViewportWidth(360);
    render(<Picker />);

    await user().click(screen.getByRole("combobox", { name: "Produto" }));

    const sheet = screen.getByRole("dialog", { name: "Produto" });
    expect(sheet).toHaveAccessibleDescription("Digite para buscar e escolha uma opção.");
  });

  it.each([360, 1280])("leaves the focus in the field the person went to while the list closed, at %i px", async (width) => {
    setViewportWidth(width);
    render(
      <>
        <Picker />
        <input aria-label="Quantidade" />
      </>,
    );
    await user().click(screen.getByRole("combobox", { name: "Produto" }));
    fireEvent.click(screen.getByRole("option", { name: /Soja/ }));
    act(() => screen.getByLabelText("Quantidade").focus());
    await act(() => vi.advanceTimersByTimeAsync(50));

    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.getByLabelText("Quantidade")).toHaveFocus();
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Soja");
  });

  it("returns the focus to the trigger on a phone after Esc and after choosing", async () => {
    setViewportWidth(360);
    render(<Picker />);
    const trigger = screen.getByRole("combobox", { name: "Produto" });
    await user().click(trigger);
    await user().keyboard("{Escape}");
    await waitFor(() => expect(trigger).toHaveFocus());

    await user().click(trigger);
    await user().click(screen.getByRole("option", { name: /Soja/ }));
    await waitFor(() => expect(trigger).toHaveFocus());
  });
});

describe("AsyncCombobox, edge cases", () => {
  it("keeps the chosen name on the trigger after the options are replaced by a search", async () => {
    const { rerender } = render(<Picker />);
    await user().click(screen.getByRole("combobox", { name: "Produto" }));
    await user().click(screen.getByRole("option", { name: /Soja/ }));

    rerender(<Picker options={[]} />);

    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Soja");
  });

  it("asks the API for the whole list again after a closed search", async () => {
    const onSearch = vi.fn();
    render(<Picker onSearch={onSearch} />);
    await user().click(screen.getByRole("combobox", { name: "Produto" }));
    await user().type(screen.getByRole("combobox", { name: "Buscar produto" }), "soj");
    act(() => {
      vi.advanceTimersByTime(300);
    });

    await user().keyboard("{Escape}");

    expect(onSearch).toHaveBeenLastCalledWith("");
    await user().click(screen.getByRole("combobox", { name: "Produto" }));
    expect(screen.getByRole("combobox", { name: "Buscar produto" })).toHaveValue("");
  });

  it("returns the focus to the trigger after Esc and after choosing", async () => {
    render(<Picker />);
    const trigger = screen.getByRole("combobox", { name: "Produto" });
    await user().click(trigger);
    await user().keyboard("{Escape}");
    expect(trigger).toHaveFocus();

    await user().click(trigger);
    await user().click(screen.getByRole("option", { name: /Soja/ }));

    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveFocus();
  });

  it("stays open when it is opened right after another one closes", async () => {
    render(
      <>
        <Picker id="producer" aria-label="Produtor" />
        <Picker id="harvest" aria-label="Safra" />
      </>,
    );
    await user().click(screen.getByRole("combobox", { name: "Produtor" }));
    fireEvent.click(screen.getByRole("option", { name: /Soja/ }));
    fireEvent.click(screen.getByRole("combobox", { name: "Safra" }));
    await act(() => vi.advanceTimersByTimeAsync(50));

    expect(screen.getByRole("combobox", { name: "Safra" })).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByRole("dialog", { name: "Escolha o produto" })).toContainElement(document.activeElement as HTMLElement);
  });

  it("never shows the id when the name is not known yet", () => {
    render(<Picker />);
    function Unknown() {
      return (
        <AsyncCombobox
          id="other"
          value="42"
          selectedLabel={null}
          onChange={vi.fn()}
          options={[]}
          onSearchChange={vi.fn()}
          placeholder="Escolha o parceiro"
          searchLabel="Buscar parceiro"
          emptyText="Nenhum parceiro encontrado."
          countText={(count) => `${count} parceiros`}
        />
      );
    }
    render(<Unknown />);

    expect(screen.getByRole("combobox", { name: "Produto" })).not.toHaveTextContent("42");
    expect(screen.queryByText("42")).not.toBeInTheDocument();
  });

  it("describes the count politely and says a single result in the singular the screen gives", async () => {
    render(<Picker options={[PRODUCTS[0]]} countText={(count) => (count === 1 ? "1 produto" : `${count} produtos`)} />);

    await user().click(screen.getByRole("combobox", { name: "Produto" }));

    expect(screen.getByText("1 produto")).toHaveAttribute("aria-live", "polite");
  });

  it("keeps a disabled picker closed and without a clear button", async () => {
    render(<Picker disabled clearLabel="Limpar produto" />);

    await user().click(screen.getByRole("combobox", { name: "Produto" }));

    expect(screen.getByRole("combobox", { name: "Produto" })).toBeDisabled();
    expect(screen.queryByRole("option")).not.toBeInTheDocument();
  });
});

describe("AsyncCombobox, special options and states", () => {
  it("keeps the screen's special options first and last, apart from the results", async () => {
    const onChange = vi.fn();
    render(
      <AsyncCombobox
        value={null}
        selectedLabel={null}
        onChange={onChange}
        options={[]}
        leadingOptions={[{ value: "companhia", label: "Estoque da companhia" }]}
        trailingOptions={[{ value: "sem-safra", label: "Sem safra" }]}
        onSearchChange={vi.fn()}
        placeholder="Escolha o dono"
        searchLabel="Buscar parceiro"
        emptyText="Nenhum parceiro encontrado."
        countText={(count) => `${count} parceiros`}
        aria-label="Dono"
      />,
    );

    await user().click(screen.getByRole("combobox", { name: "Dono" }));

    const options = screen.getAllByRole("option");
    expect(options.map((option) => option.textContent)).toEqual([
      "Estoque da companhia",
      "Sem safra",
    ]);
    expect(screen.getByText("Nenhum parceiro encontrado.")).toBeInTheDocument();
    expect(screen.getByText("0 parceiros")).toBeInTheDocument();

    await user().click(screen.getByRole("option", { name: "Estoque da companhia" }));
    expect(onChange).toHaveBeenCalledWith({ value: "companhia", label: "Estoque da companhia" });
  });

  it("shows the special options while the results load", async () => {
    render(
      <Picker
        isLoading
        options={[]}
        leadingOptions={[{ value: "todos", label: "Todos os produtos" }]}
      />,
    );

    await user().click(screen.getByRole("combobox", { name: "Produto" }));

    expect(screen.getByRole("option", { name: "Todos os produtos" })).toBeInTheDocument();
    expect(screen.getAllByTestId("combobox-skeleton")).toHaveLength(3);
  });

  it("shows a skeleton in the trigger while the chosen name loads", () => {
    render(
      <AsyncCombobox
        value="42"
        selectedLabel={null}
        selectedLoading
        onChange={vi.fn()}
        options={[]}
        onSearchChange={vi.fn()}
        placeholder="Escolha o produto"
        searchLabel="Buscar produto"
        emptyText="Nenhum produto encontrado."
        countText={(count) => `${count} produtos`}
        aria-label="Produto"
      />,
    );

    const trigger = screen.getByRole("combobox", { name: "Produto" });
    expect(within(trigger).getByTestId("combobox-selected-skeleton")).toBeInTheDocument();
    expect(trigger).not.toHaveTextContent("Escolha o produto");
  });

  it("tells the host when it opens and closes", async () => {
    const onOpenChange = vi.fn();
    render(<Picker onOpenChange={onOpenChange} />);

    await user().click(screen.getByRole("combobox", { name: "Produto" }));
    await user().keyboard("{Escape}");

    expect(onOpenChange.mock.calls).toEqual([[true], [false]]);
  });
});

function SearchingPicker({ onSearch = vi.fn(), ...props }: Partial<AsyncComboboxProps> & { onSearch?: (search: string) => void }) {
  const [search, setSearch] = useState("");
  const [value, setValue] = useState<string | null>(null);
  const needle = search.trim().toLowerCase();
  return (
    <>
      <AsyncCombobox
        value={value}
        selectedLabel={PRODUCTS.find((product) => product.value === value)?.label ?? null}
        onChange={(option) => setValue(option?.value ?? null)}
        options={PRODUCTS.filter((product) => product.label.toLowerCase().includes(needle))}
        onSearchChange={(next) => {
          onSearch(next);
          setSearch(next);
        }}
        searchDelay={60_000}
        placeholder="Escolha o produto"
        searchLabel="Buscar produto"
        emptyText="Nenhum produto encontrado."
        countText={(count) => `${count} produtos`}
        aria-label="Produto"
        {...props}
      />
      <output>{value ?? "nenhum"}</output>
    </>
  );
}

describe("AsyncCombobox, typing faster than the search", () => {
  it("shows only the older options that match what was typed, and Enter on them waits for the search instead of picking", async () => {
    const onSearch = vi.fn();
    render(<SearchingPicker onSearch={onSearch} />);
    await user().click(screen.getByRole("combobox", { name: "Produto" }));

    await user().type(screen.getByRole("combobox", { name: "Buscar produto" }), "soj");
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "SojaGrãos · Soja · kg",
    ]);
    await user().keyboard("{ArrowDown}{Enter}");

    expect(onSearch).not.toHaveBeenCalledWith("soj");
    expect(screen.getByRole("status")).toHaveTextContent("nenhum");
  });

  it("matches the older options without accents or capitals", async () => {
    render(<SearchingPicker />);
    await user().click(screen.getByRole("combobox", { name: "Produto" }));

    await user().type(screen.getByRole("combobox", { name: "Buscar produto" }), "DIÉSEL");

    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "Diesel S10Combustíveis · Diesel S10 · L",
    ]);
  });

  it("shows the loading state, not the empty text, while no older option matches", async () => {
    render(<SearchingPicker />);
    await user().click(screen.getByRole("combobox", { name: "Produto" }));

    await user().type(screen.getByRole("combobox", { name: "Buscar produto" }), "123");

    expect(screen.queryByRole("option")).not.toBeInTheDocument();
    expect(screen.getAllByTestId("combobox-skeleton")).toHaveLength(3);
    expect(screen.queryByText("Nenhum produto encontrado.")).not.toBeInTheDocument();
  });

  it("announces the count and the hint of more results only for the list of what was typed", async () => {
    render(<SearchingPicker hasMore />);
    await user().click(screen.getByRole("combobox", { name: "Produto" }));
    expect(screen.getByText("Digite para encontrar outros.")).toBeInTheDocument();
    expect(screen.getByText("2 produtos")).toHaveAttribute("aria-live", "polite");

    await user().type(screen.getByRole("combobox", { name: "Buscar produto" }), "soj");

    expect(screen.queryByText("Digite para encontrar outros.")).not.toBeInTheDocument();
    expect(screen.queryByText(/produtos$/)).not.toBeInTheDocument();
  });

  it("delivers each keystroke at once when the options are filtered on the page", async () => {
    const onSearch = vi.fn();
    render(<SearchingPicker onSearch={onSearch} searchDelay={0} />);
    await user().click(screen.getByRole("combobox", { name: "Produto" }));
    const search = screen.getByRole("combobox", { name: "Buscar produto" });

    for (const text of ["d", "di", "die"]) fireEvent.change(search, { target: { value: text } });

    expect(onSearch.mock.calls.map(([text]) => text)).toEqual(["d", "di", "die"]);
    fireEvent.keyDown(search, { key: "ArrowDown" });
    fireEvent.keyDown(search, { key: "Enter" });
    expect(screen.getByRole("status")).toHaveTextContent("2");
  });

  it("gives the whole list back to the host when it closes after the text was erased", async () => {
    const onSearch = vi.fn();
    render(<SearchingPicker onSearch={onSearch} searchDelay={SEARCH_DEBOUNCE_MS} />);
    await user().click(screen.getByRole("combobox", { name: "Produto" }));
    const search = screen.getByRole("combobox", { name: "Buscar produto" });
    await user().type(search, "soj");
    act(() => {
      vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS);
    });
    expect(onSearch).toHaveBeenLastCalledWith("soj");
    await user().clear(search);

    await user().keyboard("{Escape}");

    expect(onSearch).toHaveBeenLastCalledWith("");
  });
});

describe("AsyncCombobox, footer and narrow columns", () => {
  it("shows the screen's footer line under the options", async () => {
    render(<Picker footer="Mostrando as 50 mais recentes. Digite para filtrar." />);

    await user().click(screen.getByRole("combobox", { name: "Produto" }));

    const footer = screen.getByText("Mostrando as 50 mais recentes. Digite para filtrar.");
    expect(footer).toBeInTheDocument();
    expect(screen.getByRole("option", { name: /Diesel S10/ }).compareDocumentPosition(footer)).toBe(
      Node.DOCUMENT_POSITION_FOLLOWING,
    );
  });

  it("has no footer line unless the screen gives one", async () => {
    const { container } = render(<Picker />);

    await user().click(screen.getByRole("combobox", { name: "Produto" }));

    expect(container.ownerDocument.querySelector("[data-slot='combobox-footer']")).toBeNull();
  });

  it("lets the trigger and its text shrink, so a long name truncates inside a narrow column", () => {
    render(<Picker value="1" selectedLabel={"Soja transgênica de alta produtividade ".repeat(5)} />);

    const trigger = screen.getByRole("combobox", { name: "Produto" });
    expect(trigger).toHaveClass("min-w-0");
    expect(trigger.parentElement).toHaveClass("min-w-0");
    const text = within(trigger).getByText(/Soja transgênica/);
    expect(text).toHaveClass("min-w-0", "truncate");
  });

  it("keeps the dark tint of the trigger on hover, so the placeholder keeps its contrast, and shows the hover on the border", () => {
    render(<Picker />);

    const trigger = screen.getByRole("combobox", { name: "Produto" });
    expect(trigger).toHaveClass("dark:hover:bg-input/30", "dark:hover:border-muted-foreground");
    expect(trigger).not.toHaveClass("dark:hover:bg-input/50");
  });
});
