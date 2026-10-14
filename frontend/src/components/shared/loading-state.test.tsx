import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { LoadingState } from "./loading-state";

describe("LoadingState", () => {
  it("is a busy status with a hidden text", () => {
    render(<LoadingState />);

    const status = screen.getByRole("status");
    expect(status).toHaveAttribute("aria-busy", "true");
    expect(status).toHaveTextContent("Carregando…");
  });

  it("shows 8 rows, of which 5 below 768 px", () => {
    render(<LoadingState />);

    const rows = screen.getAllByTestId("loading-row");
    expect(rows).toHaveLength(8);
    expect(rows.filter((row) => row.className.includes("max-md:hidden"))).toHaveLength(3);
  });
});
