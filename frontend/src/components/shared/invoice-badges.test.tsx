import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { HomologationBadge, InvoiceStatusBadge } from "./invoice-badges";

describe("invoice badges", () => {
  it.each([
    ["processing", "Processando"],
    ["authorized", "Autorizada"],
    ["rejected", "Rejeitada"],
    ["denied", "Denegada"],
    ["canceled", "Cancelada"],
  ] as const)("writes %s as %s, with an icon that is not read", (status, label) => {
    const { container } = render(<InvoiceStatusBadge status={status} />);

    expect(screen.getByText(label)).toBeInTheDocument();
    expect(container.querySelector("svg")).toHaveAttribute("aria-hidden", "true");
  });

  it("explains the homologation mark in its title", () => {
    render(<HomologationBadge />);

    expect(screen.getByText("Homologação").closest("[title]")).toHaveAttribute(
      "title",
      "Nota de teste, sem valor fiscal",
    );
  });
});
