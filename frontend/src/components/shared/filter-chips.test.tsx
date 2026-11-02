import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useRef, useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { FilterChips } from "./filter-chips";

describe("FilterChips", () => {
  it("renders nothing without chips", () => {
    render(<FilterChips chips={[]} />);

    expect(screen.queryByRole("list")).not.toBeInTheDocument();
  });

  it("lists each chip as a removable button named with its text", async () => {
    const onRemove = vi.fn();
    render(<FilterChips chips={[{ key: "safra", label: "Safra", value: "2025/26", onRemove }]} />);

    const list = screen.getByRole("list", { name: "Filtros aplicados" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(1);
    await userEvent.click(within(list).getByRole("button", { name: "Safra: 2025/26 (remover filtro)" }));

    expect(onRemove).toHaveBeenCalledOnce();
  });

  it("shows a chip without value as just its label and names it with the remove suffix", () => {
    render(<FilterChips chips={[{ key: "movimento", label: "Só deste movimento", onRemove: vi.fn() }]} />);

    const chip = screen.getByRole("button", { name: "Só deste movimento (remover filtro)" });
    expect(chip).toHaveTextContent("Só deste movimento");
    expect(chip).not.toHaveTextContent(":");
  });

  it("sends the focus to the next chip, then the previous one, when a chip is removed", async () => {
    function Harness() {
      const [keys, setKeys] = useState(["a", "b", "c"]);
      return (
        <FilterChips
          chips={keys.map((key) => ({
            key,
            label: `Chip ${key}`,
            onRemove: () => setKeys((current) => current.filter((each) => each !== key)),
          }))}
        />
      );
    }
    render(<Harness />);

    await userEvent.click(screen.getByRole("button", { name: "Chip b (remover filtro)" }));
    expect(screen.getByRole("button", { name: "Chip c (remover filtro)" })).toHaveFocus();
    await userEvent.click(screen.getByRole("button", { name: "Chip c (remover filtro)" }));
    expect(screen.getByRole("button", { name: "Chip a (remover filtro)" })).toHaveFocus();
  });

  it("falls back to the given element, else to the page heading, when the last chip is removed", async () => {
    function Harness({ withFallback }: { withFallback: boolean }) {
      const [shown, setShown] = useState(true);
      const fallback = useRef<HTMLButtonElement>(null);
      return (
        <>
          <h1>Movimentos</h1>
          <button ref={fallback} type="button">
            Mais filtros
          </button>
          <FilterChips
            chips={shown ? [{ key: "x", label: "Só deste movimento", onRemove: () => setShown(false) }] : []}
            fallbackFocus={withFallback ? fallback : undefined}
          />
        </>
      );
    }
    const first = render(<Harness withFallback />);
    await userEvent.click(screen.getByRole("button", { name: "Só deste movimento (remover filtro)" }));
    expect(screen.getByRole("button", { name: "Mais filtros" })).toHaveFocus();
    first.unmount();

    render(<Harness withFallback={false} />);
    await userEvent.click(screen.getByRole("button", { name: "Só deste movimento (remover filtro)" }));
    expect(screen.getByRole("heading", { name: "Movimentos" })).toHaveFocus();
  });
});
