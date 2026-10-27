import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { Brand, BrandMark } from "./brand-mark";

describe("BrandMark", () => {
  it("shows the app's initial, hidden from assistive technology", () => {
    const { container } = render(<BrandMark />);

    expect(container.firstChild).toHaveTextContent("S");
    expect(container.firstChild).toHaveAttribute("aria-hidden", "true");
  });

  it("is followed by the app name in Brand", () => {
    render(<Brand />);

    expect(screen.getByText("SCVC Sistemas")).toBeInTheDocument();
  });
});
