import { render, screen } from "@testing-library/react";
import { ShoppingCart } from "lucide-react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { resetNavigation, setLocation } from "@/test/navigation";

import { SectionNav } from "./section-nav";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const LINKS = [
  { href: "/comercial/compras", label: "Grão (produtores)", icon: ShoppingCart, highlighted: true },
  { href: "/comercial/compras/pedidos", label: "Pedidos de compra" },
];

describe("SectionNav", () => {
  beforeEach(() => resetNavigation());

  it("draws an icon and keeps the highlighted item semibold when it is not the current one", () => {
    setLocation("/comercial/compras/pedidos");
    render(<SectionNav label="Tipos de compra" links={LINKS} />);

    const grain = screen.getByRole("link", { name: "Grão (produtores)" });
    expect(grain.querySelector("svg")).toHaveAttribute("aria-hidden", "true");
    expect(grain).toHaveClass("font-semibold");
    expect(grain).not.toHaveAttribute("aria-current");
    expect(screen.getByRole("link", { name: "Pedidos de compra" })).toHaveAttribute("aria-current", "page");
  });

  it("is not drawn with a single item", () => {
    setLocation("/comercial/compras");
    render(<SectionNav label="Tipos de compra" links={LINKS.slice(0, 1)} />);

    expect(screen.queryByRole("navigation")).not.toBeInTheDocument();
  });

  it("shares the width equally at 44 px below 640 px", () => {
    setLocation("/comercial/compras");
    render(<SectionNav label="Tipos de compra" links={LINKS} />);

    const items = screen.getAllByRole("listitem");
    for (const item of items) expect(item).toHaveClass("max-sm:flex-1");
    expect(screen.getByRole("link", { name: "Pedidos de compra" })).toHaveClass("min-h-11");
  });
});
