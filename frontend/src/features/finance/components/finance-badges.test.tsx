import { render, screen } from "@testing-library/react";
import { expect, it } from "vitest";

import { CommissionStatusBadge, TitleStatusBadge } from "./finance-badges";

it("names a conta closed by a reversal", () => {
  render(<TitleStatusBadge status="reversed" kind="receivable" />);
  expect(screen.getByText("Estornado")).toBeInTheDocument();
});

it("shows a status it doesn't know as it came, never as Em aberto", () => {
  render(<TitleStatusBadge status="new_status" kind="receivable" />);
  expect(screen.getByText("new_status")).toBeInTheDocument();
  expect(screen.queryByText("Em aberto")).not.toBeInTheDocument();
});

it("names a reversed commission", () => {
  render(<CommissionStatusBadge status="reversed" />);
  expect(screen.getByText("Estornada")).toBeInTheDocument();
});
