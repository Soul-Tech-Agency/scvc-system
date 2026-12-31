import { render, screen } from "@testing-library/react";
import { expect, it } from "vitest";

import { CommissionStatusBadge, TitleBadges, TitleStatusBadge } from "./finance-badges";

it("names a conta closed by a reversal", () => {
  render(<TitleStatusBadge status="reversed" kind="receivable" />);
  expect(screen.getByText("Estornada")).toBeInTheDocument();
});

it("shows a status it doesn't know as it came, never as Em aberto", () => {
  render(<TitleStatusBadge status="new_status" kind="receivable" />);
  expect(screen.getByText("new_status")).toBeInTheDocument();
  expect(screen.queryByText("Em aberto")).not.toBeInTheDocument();
});

it("marks what a paid guide has a mais beside its situation, and nothing when there is none", () => {
  const { rerender } = render(<TitleBadges status="settled" kind="payable" overdue={false} difference={16_300} />);
  expect(screen.getByText("Paga")).toBeInTheDocument();
  expect(screen.getByText("R$ 163,00 a mais")).toBeInTheDocument();
  rerender(<TitleBadges status="settled" kind="payable" overdue={false} difference={0} />);
  expect(screen.queryByText(/a mais/)).not.toBeInTheDocument();
});

it("names a reversed commission", () => {
  render(<CommissionStatusBadge status="reversed" />);
  expect(screen.getByText("Estornada")).toBeInTheDocument();
});
