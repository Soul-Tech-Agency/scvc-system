import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";

import { PageHeader } from "./page-header";

describe("PageHeader", () => {
  it("renders the title as the page's h1", () => {
    render(<PageHeader title="Parceiros" />);

    expect(
      screen.getByRole("heading", { level: 1, name: "Parceiros" }),
    ).toBeInTheDocument();
  });

  it("renders the count, the description, the actions, and the breadcrumb", () => {
    render(
      <PageHeader
        title="Parceiros"
        count="134 parceiros"
        description="Clientes, produtores e transportadoras da companhia."
        actions={<button type="button">Novo parceiro</button>}
        breadcrumb={<nav aria-label="Trilha">Parceiros</nav>}
      />,
    );

    expect(screen.getByText("134 parceiros")).toBeInTheDocument();
    expect(
      screen.getByText("Clientes, produtores e transportadoras da companhia."),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Novo parceiro" })).toBeInTheDocument();
    expect(screen.getByRole("navigation", { name: "Trilha" })).toBeInTheDocument();
  });

  it("puts the actions under the title on a phone, or beside it when asked", () => {
    const menu = <button type="button">Mais ações</button>;
    const { rerender } = render(<PageHeader title="Observação" actions={menu} />);
    const row = () => screen.getByRole("button", { name: "Mais ações" }).parentElement?.parentElement;
    expect(row()).toHaveClass("flex-col");

    rerender(<PageHeader title="Observação" actions={menu} actionsBesideTitle />);
    expect(row()).not.toHaveClass("flex-col");
  });

  it("keeps the menu beside the title and the primary action in a line of its own below", () => {
    render(
      <PageHeader
        title="Folha de 10/2026"
        actions={<button type="button">Mais ações</button>}
        primaryAction={<button type="button">Corrigir</button>}
        actionsBesideTitle
      />,
    );
    const actions = screen.getByRole("button", { name: "Mais ações" }).parentElement;
    expect(actions).toHaveClass("max-sm:contents");
    expect(actions?.parentElement).toHaveClass("max-sm:flex-wrap");
    expect(screen.getByRole("button", { name: "Corrigir" }).parentElement).toHaveClass("max-sm:w-full");
  });

  it("makes only the primary action full width below 640 px", () => {
    render(
      <PageHeader
        title="Parceiros"
        actions={<button type="button">Exportar</button>}
        primaryAction={<button type="button">Novo parceiro</button>}
      />,
    );

    const primary = screen.getByRole("button", { name: "Novo parceiro" });
    const secondary = screen.getByRole("button", { name: "Exportar" });
    expect(primary.parentElement).toHaveClass("max-sm:w-full", "max-sm:*:w-full");
    expect(secondary.parentElement).not.toHaveClass("max-sm:*:w-full");
  });

  it("renders nothing optional when not given", () => {
    const { container } = render(<PageHeader title="Parceiros" />);

    expect(container.querySelectorAll("p")).toHaveLength(0);
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });
});

describe("PageHeader actions", () => {
  it("makes only the primary action full width on a phone", () => {
    render(
      <PageHeader
        title="Parceiros"
        actions={<button type="button">Importar</button>}
        primaryAction={<button type="button">Cadastrar parceiro</button>}
      />,
    );

    const primary = screen.getByRole("button", { name: "Cadastrar parceiro" })
      .parentElement;
    expect(primary).toHaveAttribute("data-slot", "page-header-primary");
    expect(primary?.className).toContain("max-sm:w-full");
    expect(screen.getByRole("button", { name: "Importar" }).parentElement?.className)
      .not.toContain("max-sm:w-full");
  });

  it("renders no action area without actions", () => {
    const { container } = render(<PageHeader title="Parceiros" />);

    expect(container.querySelector("[data-slot=page-header-primary]")).toBeNull();
  });
});

describe("PageHeader badges", () => {
  it("shows the status badges next to the title, outside the heading's name", () => {
    render(
      <PageHeader
        title="Entrada de Soja"
        badges={
          <>
            <span>Entrada</span>
            <span>Estornado</span>
          </>
        }
      />,
    );

    const heading = screen.getByRole("heading", { level: 1, name: "Entrada de Soja" });
    const badges = screen.getByText("Estornado").parentElement;
    expect(badges).toHaveAttribute("data-slot", "page-header-badges");
    expect(badges).toHaveTextContent("EntradaEstornado");
    expect(heading.nextElementSibling).toBe(badges);
  });

  it("renders no badge area without badges", () => {
    const { container } = render(<PageHeader title="Movimentos" />);

    expect(container.querySelector("[data-slot=page-header-badges]")).toBeNull();
  });
});

describe("PageHeader with a long name", () => {
  it("breaks a 200-character name without spaces inside the h1, with or without badges", () => {
    const name = "C".repeat(200);
    const { rerender } = render(<PageHeader title={name} />);
    expect(screen.getByRole("heading", { level: 1, name })).toHaveClass("wrap-anywhere");

    rerender(<PageHeader title={name} badges={<span>Estornado</span>} />);
    expect(screen.getByRole("heading", { level: 1, name })).toHaveClass("wrap-anywhere");
  });
});

describe("PageHeader links", () => {
  const links = [
    { label: "Contas removidas", href: "/removidas" },
    { label: "Novo cartão", href: "/novo-cartao" },
  ];

  it("puts them in Mais ações on a phone, beside the primary action", async () => {
    render(<PageHeader title="Contas" links={links} primaryAction={<button type="button">Nova conta</button>} />);

    for (const { label } of links) expect(screen.getByRole("link", { name: label })).toHaveClass("max-sm:hidden");
    const menu = screen.getByRole("button", { name: "Mais ações" });
    expect(menu).toHaveClass("sm:hidden");
    await userEvent.click(menu);
    expect(screen.getAllByRole("menuitem").map((item) => item.getAttribute("href"))).toEqual(["/removidas", "/novo-cartao"]);
  });

  it("keeps them as buttons when there is no primary action", () => {
    render(<PageHeader title="Contas" links={links} />);

    expect(screen.getByRole("link", { name: "Novo cartão" })).not.toHaveClass("max-sm:hidden");
    expect(screen.queryByRole("button", { name: "Mais ações" })).not.toBeInTheDocument();
  });
});
