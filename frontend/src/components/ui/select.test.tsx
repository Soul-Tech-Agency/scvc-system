import { act, fireEvent, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { giveUpAndPress, neverFinishLeaving } from "@/test/leaving-layers";

import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "./select";

describe("SelectTrigger", () => {
  it("keeps the dark tint on hover, so the placeholder keeps 4.5:1, and shows the hover on the border", () => {
    render(
      <Select>
        <SelectTrigger aria-label="Tipo">
          <SelectValue placeholder="Escolha o tipo" />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value="customer">Cliente</SelectItem>
        </SelectContent>
      </Select>,
    );

    const trigger = screen.getByRole("combobox", { name: "Tipo" });
    expect(trigger).toHaveClass("dark:bg-input/30", "dark:hover:border-muted-foreground");
    expect(trigger.className).not.toMatch(/dark:hover:bg-/);
  });
});

describe("SelectContent", () => {
  it("lets go of the focused item when a finger moves the list, and keeps the keyboard in it", () => {
    render(
      <Select defaultOpen defaultValue="supplier">
        <SelectTrigger aria-label="Tipo">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value="customer">Cliente</SelectItem>
          <SelectItem value="supplier">Fornecedor</SelectItem>
        </SelectContent>
      </Select>,
    );

    const item = screen.getByRole("option", { name: "Fornecedor" });
    act(() => item.focus());
    fireEvent.touchMove(item, { changedTouches: [{ clientX: 0, clientY: 0 }] });
    expect(screen.getByRole("listbox")).toHaveFocus();
  });

  it.each(["{Enter}", " "])("keeps the value with %j while the list is still leaving after Esc", async (key) => {
    neverFinishLeaving();
    const onValueChange = vi.fn();
    render(
      <Select defaultOpen defaultValue="supplier" onValueChange={onValueChange}>
        <SelectTrigger aria-label="Tipo">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value="customer">Cliente</SelectItem>
          <SelectItem value="supplier">Fornecedor</SelectItem>
        </SelectContent>
      </Select>,
    );
    const item = screen.getByRole("option", { name: "Cliente" });
    act(() => item.focus());

    await giveUpAndPress(item, key);

    expect(onValueChange).not.toHaveBeenCalled();
  });
});
