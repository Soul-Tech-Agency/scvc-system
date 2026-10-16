import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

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
