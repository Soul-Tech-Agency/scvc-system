import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";

import { SearchInput } from "./search-input";

function renderEnterMode(value = "", onSearch = vi.fn()) {
  const view = render(
    <SearchInput
      value={value}
      onSearch={onSearch}
      searchOn="enter"
      label="Buscar contratos pelo número"
      placeholder="Buscar pelo número do contrato"
    />,
  );
  return { onSearch, ...view };
}

const field = () => screen.getByRole("textbox", { name: "Buscar contratos pelo número" });
const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

describe("SearchInput in the Enter mode (6.2)", () => {
  it("does not search while typing, even after the debounce time has passed", async () => {
    const { onSearch } = renderEnterMode();

    await userEvent.type(field(), "004/2026");
    await wait(450);

    expect(onSearch).not.toHaveBeenCalled();
  });

  it("searches the whole text, trimmed, on Enter, and asks again on a second Enter", async () => {
    const { onSearch } = renderEnterMode();

    await userEvent.type(field(), "  004/2026  {Enter}");
    await userEvent.keyboard("{Enter}");

    expect(onSearch).toHaveBeenNthCalledWith(1, "004/2026");
    expect(onSearch).toHaveBeenCalledTimes(2);
  });

  it("clears the search with Enter on an emptied field", async () => {
    const { onSearch } = renderEnterMode("004/2026");

    await userEvent.clear(field());
    await wait(450);
    expect(onSearch).not.toHaveBeenCalled();
    await userEvent.keyboard("{Enter}");

    expect(onSearch).toHaveBeenCalledWith("");
  });

  it("follows the address when the value changes from outside, as the back button does", () => {
    const { rerender } = renderEnterMode("004/2026");
    expect(field()).toHaveValue("004/2026");

    rerender(
      <SearchInput
        value="005/2026"
        onSearch={vi.fn()}
        searchOn="enter"
        label="Buscar contratos pelo número"
        placeholder="Buscar pelo número do contrato"
      />,
    );

    expect(field()).toHaveValue("005/2026");
  });

  it("clears with the keyboard on the X and keeps the focus in the field", async () => {
    const { onSearch } = renderEnterMode("004/2026");

    screen.getByRole("button", { name: "Limpar busca" }).focus();
    await userEvent.keyboard("{Enter}");

    expect(onSearch).toHaveBeenCalledWith("");
    expect(field()).toHaveFocus();
    expect(field()).toHaveValue("");
  });

  it("keeps the label and has no serious axe violation", async () => {
    renderEnterMode("004/2026");

    expect(await seriousAxeViolations()).toEqual([]);
    expect(screen.getByRole("search", { name: "Buscar contratos pelo número" })).toBeInTheDocument();
  });

  it("still searches while typing when the mode is not asked for", async () => {
    const onSearch = vi.fn();
    render(<SearchInput value="" onSearch={onSearch} label="Buscar" placeholder="Buscar por nome" />);

    await userEvent.type(screen.getByRole("textbox", { name: "Buscar" }), "ana");
    await wait(450);

    expect(onSearch).toHaveBeenCalledWith("ana");
  });
});
