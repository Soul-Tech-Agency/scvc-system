import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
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
});
