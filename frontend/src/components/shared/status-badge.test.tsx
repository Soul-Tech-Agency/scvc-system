import { render, screen } from "@testing-library/react";
import { CheckCircle2, Clock, Info, Truck, Undo2, XCircle } from "lucide-react";
import { describe, expect, it } from "vitest";

import { StatusBadge, type StatusBadgeVariant } from "./status-badge";

describe("StatusBadge", () => {
  it("shows an icon and a word, never color alone", () => {
    const { container } = render(<StatusBadge variant="success" icon={CheckCircle2} label="No estoque" />);

    expect(screen.getByText("No estoque")).toBeInTheDocument();
    expect(container.querySelector("svg")).toHaveAttribute("aria-hidden", "true");
  });

  it.each<[StatusBadgeVariant, string]>([
    ["success", "bg-success-soft"],
    ["warning", "bg-warning-soft"],
    ["destructive", "bg-destructive-soft"],
    ["info", "bg-info-soft"],
    ["secondary", "bg-secondary"],
    ["default", "bg-primary"],
    ["outline", "bg-secondary"],
  ])("uses the %s look from the theme", (variant, token) => {
    render(<StatusBadge variant={variant} icon={Info} label="Situação" />);

    expect(screen.getByText("Situação")).toHaveClass(token);
  });

  it("carries a title for abbreviations", () => {
    render(
      <StatusBadge variant="outline" icon={Truck} label="CIF" title="CIF: o vendedor paga o frete" />,
    );

    expect(screen.getByText("CIF")).toHaveAttribute("title", "CIF: o vendedor paga o frete");
  });

  it("sizes its icon at 16 px", () => {
    const { container } = render(
      <>
        <StatusBadge variant="warning" icon={Clock} label="Sem preço" />
        <StatusBadge variant="destructive" icon={XCircle} label="Recusado pelo estoque" />
        <StatusBadge variant="secondary" icon={Undo2} label="Estornado" />
      </>,
    );

    for (const badge of container.querySelectorAll('[data-slot="badge"]')) {
      expect(badge.className).toContain("[&>svg]:size-4!");
      expect(badge.className).toContain("rounded-full");
    }
  });
});
