import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { createRef, useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import {
  OptionCombobox,
  filterOptions,
  normalizeSearch,
  type OptionComboboxProps,
} from "./option-combobox";

beforeEach(() => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
});

afterEach(() => {
  vi.useRealTimers();
});

const user = () => userEvent.setup({ advanceTimers: vi.advanceTimersByTime });

const CROPS = [
  { value: "soy", label: "Soja" },
  { value: "corn", label: "Milho" },
  { value: "coffee", label: "Café" },
];

const countText = (count: number) => (count === 1 ? "1 cultura" : `${count} culturas`);

function Filter(props: Partial<OptionComboboxProps> & { initial?: string | null }) {
  const { initial = null, ...rest } = props;
  const [value, setValue] = useState<string | null>(initial);
  return (
    <>
      <OptionCombobox
        variant="filter"
        label="Cultura"
        allLabel="Todas"
        allOptionLabel="Todas as culturas"
        searchLabel="Buscar cultura"
        emptyText="Nenhuma cultura encontrada."
        countText={countText}
        options={CROPS}
        value={value}
        onChange={setValue}
        {...rest}
      />
      <output>{value ?? "todas"}</output>
    </>
  );
}

function Field(props: Partial<OptionComboboxProps> & { initial?: string | null }) {
  const { initial = null, ...rest } = props;
  const [value, setValue] = useState<string | null>(initial);
  return (
    <>
      <label htmlFor="crop">Cultura</label>
      <OptionCombobox
        id="crop"
        placeholder="Escolha a cultura"
        searchLabel="Buscar cultura"
        emptyText="Nenhuma cultura encontrada."
        countText={countText}
        options={CROPS}
        value={value}
        onChange={setValue}
        {...rest}
      />
      <output>{value ?? "nenhuma"}</output>
    </>
  );
}

async function search(text: string) {
  await user().type(screen.getByRole("combobox", { name: "Buscar cultura" }), text);
  act(() => {
    vi.advanceTimersByTime(300);
  });
}

describe("normalizeSearch and filterOptions", () => {
  it("marks a filter only when it has a value", () => {
    const { rerender } = render(<Filter key="all" />);
    expect(screen.getByRole("combobox", { name: "Cultura: Todas" })).toHaveAttribute("data-active", "false");

    rerender(<Filter key="corn" initial="corn" />);
    expect(screen.getByRole("combobox", { name: "Cultura: Milho" })).toHaveAttribute("data-active", "true");
  });

  it("ignores accents, case, and the spaces around", () => {
    expect(normalizeSearch("  CAFÉ Arábica ")).toBe("cafe arabica");
  });

  it("keeps the options whose name has the search, and all of them without a search", () => {
    expect(filterOptions(CROPS, "cafe")).toEqual([{ value: "coffee", label: "Café" }]);
    expect(filterOptions(CROPS, "  ")).toBe(CROPS);
  });
});

describe("OptionCombobox as a filter", () => {
  it("names the trigger by the filter and its value, and offers everything first", async () => {
    render(<Filter />);

    const trigger = screen.getByRole("combobox", { name: "Cultura: Todas" });
    expect(trigger).toHaveTextContent("Cultura: Todas");
    await user().click(trigger);

    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "Todas as culturas",
      "Soja",
      "Milho",
      "Café",
    ]);
  });

  it("chooses an option and goes back to all of them", async () => {
    render(<Filter />);
    await user().click(screen.getByRole("combobox", { name: "Cultura: Todas" }));

    await user().click(screen.getByRole("option", { name: "Milho" }));

    expect(screen.getByRole("status")).toHaveTextContent("corn");
    const trigger = screen.getByRole("combobox", { name: "Cultura: Milho" });
    await user().click(trigger);
    await user().click(screen.getByRole("option", { name: "Todas as culturas" }));
    expect(screen.getByRole("status")).toHaveTextContent("todas");
  });

  it("searches without accents and hides the everything option while searching", async () => {
    render(<Filter />);
    await user().click(screen.getByRole("combobox", { name: "Cultura: Todas" }));

    await search("cafe");

    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual(["Café"]);
  });

  it("says nothing was found in the screen's words", async () => {
    render(<Filter />);
    await user().click(screen.getByRole("combobox", { name: "Cultura: Todas" }));

    await search("trigo");

    expect(screen.getByText("Nenhuma cultura encontrada.")).toBeInTheDocument();
    expect(screen.queryByRole("option", { name: "Todas as culturas" })).not.toBeInTheDocument();
  });

  it("names a value the options do not list by the label the screen knows", () => {
    render(<Filter initial="wheat" selectedLabel="Trigo" />);

    expect(screen.getByRole("combobox", { name: "Cultura: Trigo" })).toBeInTheDocument();
  });

  it("shows a skeleton, never the id, while the chosen name loads", () => {
    render(<Filter initial="wheat" options={[]} selectedLoading />);

    const trigger = screen.getByRole("combobox", { name: "Cultura" });
    expect(within(trigger).getByTestId("combobox-selected-skeleton")).toBeInTheDocument();
    expect(trigger).not.toHaveTextContent("wheat");
  });

  it("offers to try again when the options do not load, and tells the host it opened", async () => {
    const onRetry = vi.fn();
    const onOpenChange = vi.fn();
    render(<Filter options={[]} isError onRetry={onRetry} onOpenChange={onOpenChange} />);

    await user().click(screen.getByRole("combobox", { name: "Cultura: Todas" }));
    expect(onOpenChange).toHaveBeenCalledWith(true);
    await user().click(screen.getByRole("option", { name: "Não foi possível carregar. Tentar de novo." }));

    expect(onRetry).toHaveBeenCalledTimes(1);
  });
});

describe("OptionCombobox as a form field", () => {
  it("is named by its label, shows the placeholder, and has no everything option", async () => {
    render(<Field />);

    const trigger = screen.getByRole("combobox", { name: "Cultura" });
    expect(trigger).toHaveTextContent("Escolha a cultura");
    await user().click(trigger);

    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual([
      "Soja",
      "Milho",
      "Café",
    ]);
    await user().keyboard("{ArrowDown}{Enter}");
    expect(screen.getByRole("status")).toHaveTextContent("corn");
    expect(screen.getByRole("combobox", { name: "Cultura" })).toHaveTextContent("Milho");
  });

  it("passes the form's ref and state to the trigger", () => {
    const ref = createRef<HTMLButtonElement>();
    render(<Field ref={ref} aria-invalid aria-required aria-describedby="crop-error" />);

    const trigger = screen.getByRole("combobox", { name: "Cultura" });
    expect(ref.current).toBe(trigger);
    expect(trigger).toHaveAttribute("aria-invalid", "true");
    expect(trigger).toHaveAttribute("aria-required", "true");
    expect(trigger).toHaveAttribute("aria-describedby", "crop-error");
  });

  it("stays closed when disabled", async () => {
    render(<Field disabled />);

    await user().click(screen.getByRole("combobox", { name: "Cultura" }));

    expect(screen.getByRole("combobox", { name: "Cultura" })).toBeDisabled();
    expect(screen.queryByRole("option")).not.toBeInTheDocument();
  });

});

describe("OptionCombobox, typing fast", () => {
  it("filters on each keystroke, so a fast arrow and Enter choose from what was typed", async () => {
    render(<Filter />);
    await user().click(screen.getByRole("combobox", { name: "Cultura: Todas" }));
    const search = screen.getByRole("combobox", { name: "Buscar cultura" });

    fireEvent.change(search, { target: { value: "mi" } });
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual(["Milho"]);
    fireEvent.keyDown(search, { key: "ArrowDown" });
    fireEvent.keyDown(search, { key: "Enter" });

    expect(screen.getByRole("status")).toHaveTextContent("corn");
  });
});


describe("OptionCombobox, footer", () => {
  it("passes the screen's footer line to the options", async () => {
    render(<Field footer="Mostrando as 50 mais recentes. Digite para filtrar." />);

    await user().click(screen.getByRole("combobox", { name: "Cultura" }));

    expect(screen.getByText("Mostrando as 50 mais recentes. Digite para filtrar.")).toBeInTheDocument();
  });
});

describe("OptionCombobox with onSearch", () => {
  it("reports the search after the delay and shows the options as given, without local filtering", async () => {
    const onSearch = vi.fn();
    render(<Filter onSearch={onSearch} />);

    await user().click(screen.getByRole("combobox", { name: "Cultura: Todas" }));
    await search("zzz");

    expect(onSearch).toHaveBeenLastCalledWith("zzz");
    expect(within(screen.getByRole("listbox")).getAllByRole("option").map((option) => option.textContent)).toEqual([
      "Soja",
      "Milho",
      "Café",
    ]);
  });

  it("keeps the local filter when onSearch is not given", async () => {
    render(<Filter />);

    await user().click(screen.getByRole("combobox", { name: "Cultura: Todas" }));
    await search("zzz");

    expect(screen.getByText("Nenhuma cultura encontrada.")).toBeInTheDocument();
  });
});
