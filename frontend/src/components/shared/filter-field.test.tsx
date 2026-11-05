import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { FilterField } from "./filter-field";

function field(kind: Parameters<typeof FilterField>[0]["kind"]) {
  render(
    <FilterField kind={kind}>
      <button type="button">Controle</button>
    </FilterField>,
  );
  return screen.getByRole("button", { name: "Controle" }).parentElement;
}

describe("FilterField", () => {
  it.each([
    ["combobox", "md:w-auto"],
    ["select", "md:w-auto"],
    ["period", "md:w-auto"],
    ["switch", "md:w-auto"],
  ] as const)("gives a %s the width of its kind from 768 px and the full row below", (kind, desktop) => {
    const wrapper = field(kind);

    expect(wrapper).toHaveClass("w-full", desktop);
    expect(wrapper?.className).not.toMatch(/md:w-full/);
  });

  it("limits a select between 9rem and 16rem", () => {
    const className = field("select")?.className;

    expect(className).toContain("md:[&>*]:min-w-36");
    expect(className).toContain("md:[&>*]:max-w-64");
  });
});
