import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { Area, Duration, Quantity } from "./formatted-values";

const text = (element: HTMLElement) => element.textContent?.replaceAll(" ", " ");

describe("Quantity with a weight as a decimal string", () => {
  it("writes the kilos from the string, and the sacas from the grams", () => {
    const { container } = render(<Quantity value="33442.5" unit="kg" base="kg" also="sc" />);

    expect(text(container)).toBe("33.442,5 kg557,38 sc");
  });

  it("writes a whole string without decimals", () => {
    const { container } = render(<Quantity value="857" unit="kg" base="kg" />);

    expect(text(container)).toBe("857 kg");
  });

  it("explains a weight too large to show", () => {
    render(<Quantity value="99999999999999999.5" unit="kg" base="kg" />);

    expect(screen.getByText("Valor muito grande")).toBeInTheDocument();
  });
});

describe("Duration", () => {
  it("writes hours worked, and a dash read as não informado when absent", () => {
    const { container, rerender } = render(<Duration minutes={484} />);
    expect(text(container)).toBe("8h04");

    rerender(<Duration minutes={null} />);
    expect(text(container)).toBe("—não informado");
  });
});

describe("Area", () => {
  it("shows the three units on one line", () => {
    const { container } = render(<Area m2={2_420_000} />);

    expect(text(container)).toBe("242,00 ha · 100,00 alq. paulista · 50,00 alq. mineiro");
  });

  it("stacks the alqueires under the hectares", () => {
    const { container } = render(<Area m2={2_420_000} variant="stacked" />);

    expect(container.querySelectorAll("span > span")).toHaveLength(2);
    expect(text(container)).toBe("242,00 ha100,00 alq. paulista · 50,00 alq. mineiro");
  });

  it("shows one unit, with the abbreviation explained when asked", () => {
    render(<Area m2={2_420_000} variant="value" unit="alqueire_paulista" abbr />);

    expect(screen.getByTitle("alqueire paulista")).toHaveTextContent("alq.");
  });

  it("is a dash when there is no area", () => {
    const { container } = render(<Area m2={null} />);

    expect(text(container)).toBe("—não informado");
  });
});
