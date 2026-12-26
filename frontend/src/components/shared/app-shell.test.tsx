import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type { Membership } from "@/lib/permissions";
import { renderWithProviders } from "@/test/render";
import { setViewportWidth } from "@/test/match-media";

import { AppShell } from "./app-shell";

const { pathname } = vi.hoisted(() => ({ pathname: { current: "/parceiros" } }));

vi.mock("next/navigation", () => ({
  usePathname: () => pathname.current,
}));

const owner: Membership = { role: "owner", permissions: [] };

function renderShell(
  props: Partial<Parameters<typeof AppShell>[0]> = {},
) {
  return renderWithProviders(
    <AppShell
      kind="grain_merchant"
      membership={owner}
      companySwitcher={<button type="button">Cerealista Boa Safra</button>}
      userMenu={<button type="button">Lauro</button>}
      {...props}
    >
      <h1>Parceiros</h1>
    </AppShell>,
  );
}

describe("AppShell", () => {
  it("renders the landmarks, the skip link first, and the content in main", () => {
    renderShell();

    const skipLink = screen.getByRole("link", { name: "Ir para o conteúdo" });
    expect(skipLink).toHaveAttribute("href", "#conteudo");
    expect(document.body.querySelector("a, button")).toBe(skipLink);
    expect(screen.getByRole("banner")).toBeInTheDocument();
    const main = screen.getByRole("main");
    expect(main).toHaveAttribute("id", "conteudo");
    expect(within(main).getByRole("heading", { level: 1, name: "Parceiros" }))
      .toBeInTheDocument();
  });

  it("puts the switcher and the user menu in the header slots", () => {
    renderShell();

    const header = screen.getByRole("banner");
    expect(
      within(header).getByRole("button", { name: "Abrir ou fechar o menu" }),
    ).toBeInTheDocument();
    expect(
      within(header).getByRole("button", { name: "Cerealista Boa Safra" }),
    ).toBeInTheDocument();
    expect(within(header).getByRole("button", { name: "Lauro" })).toBeInTheDocument();
  });

  it("shows the menu filtered by the member's permissions", () => {
    renderShell({
      membership: { role: "restricted", permissions: ["partner:read"] },
    });

    const nav = screen.getByRole("navigation", { name: "Menu principal" });
    expect(within(nav).getByRole("list", { name: "Cadastros" })).toBeInTheDocument();
    expect(within(nav).getByRole("link", { name: "Parceiros" })).toBeInTheDocument();
    expect(
      within(nav).getByRole("link", { name: "Dados da companhia" }),
    ).toBeInTheDocument();
    expect(within(nav).queryByRole("link", { name: "Membros" })).not.toBeInTheDocument();
    expect(
      within(nav).queryByRole("link", { name: "Chaves de integração" }),
    ).not.toBeInTheDocument();
  });

  it("marks the item of the current route", () => {
    pathname.current = "/parceiros/novo";
    renderShell();

    const nav = screen.getByRole("navigation", { name: "Menu principal" });
    expect(within(nav).getByRole("link", { name: "Parceiros" })).toHaveAttribute(
      "aria-current",
      "page",
    );
    expect(
      within(nav).getByRole("link", { name: "Dados da companhia" }),
    ).not.toHaveAttribute("aria-current");
    pathname.current = "/parceiros";
  });

  it("renders nothing in the banner slot when there is no notice", () => {
    renderShell();

    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("renders the notices given to the banner slot", () => {
    renderShell({ banner: <div role="status">Aviso da companhia</div> });

    expect(screen.getByRole("status")).toHaveTextContent("Aviso da companhia");
  });

  it("starts expanded from 1024 px and as a rail below", () => {
    const { unmount } = renderShell();
    expect(
      document.querySelector("[data-slot=sidebar]"),
    ).toHaveAttribute("data-state", "expanded");
    unmount();

    setViewportWidth(900);
    renderShell();
    expect(
      document.querySelector("[data-slot=sidebar]"),
    ).toHaveAttribute("data-state", "collapsed");
  });

  it("opens the menu as a sheet named in pt-BR below 768 px", async () => {
    setViewportWidth(360);
    renderShell();

    await userEvent.click(
      screen.getByRole("button", { name: "Abrir ou fechar o menu" }),
    );

    const sheet = await screen.findByRole("dialog", { name: "Menu" });
    expect(sheet).toHaveAccessibleDescription("Menu de navegação da companhia.");
    expect(
      within(sheet).getByRole("navigation", { name: "Menu principal" }),
    ).toBeInTheDocument();
  });

  it("keeps the person's choice over the default", async () => {
    renderShell({ sidebarOpen: false });
    const sidebar = document.querySelector("[data-slot=sidebar]");
    expect(sidebar).toHaveAttribute("data-state", "collapsed");

    await userEvent.click(
      screen.getByRole("button", { name: "Abrir ou fechar o menu" }),
    );

    expect(sidebar).toHaveAttribute("data-state", "expanded");
    expect(document.cookie).toContain("sidebar_state=true");
  });
});
