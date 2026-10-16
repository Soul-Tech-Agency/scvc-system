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
});
