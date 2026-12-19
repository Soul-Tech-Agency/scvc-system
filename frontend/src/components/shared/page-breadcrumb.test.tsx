import { render, screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { PageBreadcrumb } from "./page-breadcrumb";

describe("PageBreadcrumb", () => {
  it("shows the trail to the list and the current page on a wide screen", () => {
    render(
      <PageBreadcrumb
        trail={[
          { label: "Safras", href: "/estoque/safras" },
          { label: "Soja 2025/26", href: "/estoque/safras/f1" },
        ]}
        current="Custos"
      />,
    );

    const nav = screen.getByRole("navigation", { name: "Trilha de navegação" });
    expect(nav).toHaveClass("max-sm:hidden");
    expect(within(nav).getByRole("link", { name: "Safras" })).toHaveAttribute(
      "href",
      "/estoque/safras",
    );
    expect(within(nav).getByRole("link", { name: "Soja 2025/26" })).toHaveAttribute(
      "href",
      "/estoque/safras/f1",
    );
    expect(within(nav).getByText("Custos")).toHaveAttribute("aria-current", "page");
    expect(nav).toHaveTextContent("Safras/Soja 2025/26/Custos");
  });

  it("becomes a single link back to the parent on a phone", () => {
    render(
      <PageBreadcrumb trail={[{ label: "Parceiros", href: "/parceiros" }]} current="Novo parceiro" />,
    );

    const back = screen
      .getAllByRole("link", { name: "Parceiros" })
      .find((link) => link.classList.contains("sm:hidden"));
    expect(back).toHaveAttribute("href", "/parceiros");
    expect(back?.querySelector("svg")).toHaveAttribute("aria-hidden", "true");
  });

  it("wraps a long parent name on a phone instead of widening the page", () => {
    const label = "Conta de energia elétrica da sede da fazenda Santa Luzia do Rio Grande, outubro";
    render(
      <PageBreadcrumb
        trail={[
          { label: "Contas a pagar", href: "/financeiro/contas-a-pagar" },
          { label, href: "/financeiro/contas-a-pagar/t1" },
        ]}
        current="Registrar baixa"
      />,
    );

    const back = screen
      .getAllByRole("link", { name: label })
      .find((link) => link.classList.contains("sm:hidden"));
    expect(back).toHaveClass("whitespace-normal", "h-auto", "min-h-11", "max-w-full");
    expect(back).not.toHaveClass("whitespace-nowrap");
    expect(back?.querySelector("span")).toHaveClass("min-w-0", "wrap-anywhere");
  });

  it("shows a step without a link as plain text and no phone link when no step has one", () => {
    render(<PageBreadcrumb trail={[{ label: "Tickets" }]} current="Novo ticket manual" />);

    const nav = screen.getByRole("navigation", { name: "Trilha de navegação" });
    expect(nav).toHaveTextContent("Tickets/Novo ticket manual");
    expect(screen.queryByRole("link", { name: "Tickets" })).not.toBeInTheDocument();
    expect(document.querySelectorAll("a")).toHaveLength(0);
  });

  it("goes back on a phone to the last step that has a link", () => {
    render(
      <PageBreadcrumb
        trail={[{ label: "Balança", href: "/balanca/tickets" }, { label: "Tickets" }]}
        current="Novo ticket manual"
      />,
    );

    const back = screen
      .getAllByRole("link", { name: "Balança" })
      .find((link) => link.classList.contains("sm:hidden"));
    expect(back).toHaveAttribute("href", "/balanca/tickets");
  });
});
