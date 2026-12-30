import { render, screen } from "@testing-library/react";
import { expect, it } from "vitest";

import { TitleStatusBadge } from "./finance-badges";

it("names a conta closed by a reversal", () => {
  render(<TitleStatusBadge status="reversed" kind="receivable" />);
  expect(screen.getByText("Estornado")).toBeInTheDocument();
});
