import { fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { neverFinishLeaving } from "@/test/leaving-layers";
import { renderWithProviders } from "@/test/render";

import { NameInput } from "./name-input";

const STORES = ["Agropecuária Boa Terra", "Agro Center", "Casa do Produtor"];

function Controlled({
  suggest = vi.fn(async (term: string) => STORES.filter((name) => name.toLowerCase().includes(term.toLowerCase()))),
  canSuggest = true,
  onSubmit = vi.fn(),
}: {
  suggest?: (term: string) => Promise<readonly string[]>;
  canSuggest?: boolean;
  onSubmit?: () => void;
}) {
  const [value, setValue] = useState("");
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit();
      }}
    >
      <label htmlFor="loja">Loja</label>
      <NameInput
        id="loja"
        value={value}
        onChange={setValue}
        suggest={suggest}
        suggestKey={(term) => ["stores", term]}
        canSuggest={canSuggest}
      />
      <output>{value}</output>
    </form>
  );
}

describe("NameInput (6.12)", () => {
  it("suggests the names already used after one character, and keeps the focus in the input", async () => {
    renderWithProviders(<Controlled />);
    const input = screen.getByRole("combobox", { name: "Loja" });

    await userEvent.click(input);
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
    await userEvent.type(input, "agro");

    expect(await screen.findByRole("option", { name: "Agropecuária Boa Terra" })).toBeInTheDocument();
    expect(screen.getByText("2 sugestões")).toBeInTheDocument();
    expect(input).toHaveFocus();
    expect(input).toHaveAttribute("aria-expanded", "true");
  });

  it("moves with the arrows and fills the exact spelling with Enter", async () => {
    const onSubmit = vi.fn();
    renderWithProviders(<Controlled onSubmit={onSubmit} />);
    const input = screen.getByRole("combobox", { name: "Loja" });

    await userEvent.type(input, "agro");
    await screen.findByRole("option", { name: "Agro Center" });
    await userEvent.keyboard("{ArrowDown}{ArrowDown}");
    expect(input).toHaveAttribute("aria-activedescendant", screen.getByRole("option", { name: "Agro Center" }).id);
    await userEvent.keyboard("{Enter}");

    expect(screen.getByRole("status")).toHaveTextContent("Agro Center");
    expect(onSubmit).not.toHaveBeenCalled();
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
  });

  it("scrolls the suggestion chosen with the arrows into view, and not the one under the pointer", async () => {
    const scroll = vi.spyOn(Element.prototype, "scrollIntoView");
    renderWithProviders(<Controlled />);

    await userEvent.type(screen.getByRole("combobox", { name: "Loja" }), "agro");
    const first = await screen.findByRole("option", { name: "Agropecuária Boa Terra" });
    const last = screen.getByRole("option", { name: "Agro Center" });
    await userEvent.hover(first);
    expect(scroll).not.toHaveBeenCalled();

    await userEvent.keyboard("{ArrowDown}{ArrowDown}{ArrowUp}");
    expect(scroll.mock.contexts).toEqual([last, first, last]);
    expect(scroll).toHaveBeenCalledWith({ block: "nearest" });
    scroll.mockRestore();
  });

  it("keeps a new name, closes with Esc, and lets Enter submit with nothing highlighted", async () => {
    const onSubmit = vi.fn();
    renderWithProviders(<Controlled onSubmit={onSubmit} />);
    const input = screen.getByRole("combobox", { name: "Loja" });

    await userEvent.type(input, "Agro");
    await screen.findByRole("listbox");
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
    expect(input).toHaveValue("Agro");

    await userEvent.type(input, " Nova{Enter}");
    expect(onSubmit).toHaveBeenCalled();
  });

  it("ignores a press on a suggestion that is still leaving after Esc", async () => {
    neverFinishLeaving();
    renderWithProviders(<Controlled />);
    const input = screen.getByRole("combobox", { name: "Loja" });
    await userEvent.type(input, "agro");
    const suggestion = await screen.findByRole("option", { name: "Agro Center" });

    await userEvent.keyboard("{Escape}");
    fireEvent.click(suggestion);

    expect(suggestion).toBeInTheDocument();
    expect(input).toHaveValue("agro");
  });

  it("stays closed when nothing matches, and says when the suggestions fail", async () => {
    const failing = vi.fn(async () => {
      throw new Error("down");
    });
    renderWithProviders(<Controlled suggest={failing} />);

    await userEvent.type(screen.getByRole("combobox", { name: "Loja" }), "x");

    expect(await screen.findByText("Não foi possível carregar as sugestões.")).toBeInTheDocument();
  });

  it("is plain text without the permission that reads the names", async () => {
    const suggest = vi.fn(async () => STORES);
    renderWithProviders(<Controlled suggest={suggest} canSuggest={false} />);

    await userEvent.type(screen.getByRole("textbox", { name: "Loja" }), "Agro");

    await waitFor(() => expect(screen.getByRole("status")).toHaveTextContent("Agro"));
    expect(suggest).not.toHaveBeenCalled();
    expect(screen.queryByRole("combobox")).not.toBeInTheDocument();
  });

  it("limits the name to 200 characters", () => {
    renderWithProviders(<Controlled />);

    expect(screen.getByRole("combobox", { name: "Loja" })).toHaveAttribute("maxlength", "200");
  });
});
