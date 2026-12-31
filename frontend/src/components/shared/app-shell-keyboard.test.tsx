import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import type { Membership } from "@/lib/permissions";
import { setViewportWidth } from "@/test/match-media";
import { renderWithProviders } from "@/test/render";

import { AppShell } from "./app-shell";

const { pathname } = vi.hoisted(() => ({ pathname: { current: "/parceiros" } }));

vi.mock("next/navigation", () => ({
  usePathname: () => pathname.current,
}));

const member: Membership = {
  role: "restricted",
  permissions: [
    "stock_balance:read",
    "movement:read",
    "product:read",
    "harvest:read",
    "partner:read",
    "member:read",
    "integration_key:read",
    "change_record:read",
    "request_record:read",
  ],
};

function renderShell() {
  return renderWithProviders(
    <AppShell
      kind="grain_merchant"
      membership={member}
      companySwitcher={<button type="button">Cerealista Boa Safra</button>}
      userMenu={<button type="button">Lauro</button>}
    >
      <h1>Parceiros</h1>
      <button type="button">Cadastrar parceiro</button>
    </AppShell>,
  );
}

function sidebar(): HTMLElement {
  const element = document.querySelector<HTMLElement>("[data-slot=sidebar]");
  if (!element) throw new Error("no sidebar rendered");
  return element;
}

describe("AppShell with the keyboard", () => {
  afterEach(() => {
    pathname.current = "/parceiros";
    vi.restoreAllMocks();
  });

  it("follows the reading order: skip link, menu, header, content", async () => {
    renderShell();
    const user = userEvent.setup();

    const order: string[] = [];
    for (let step = 0; step < 20; step += 1) {
      await user.tab();
      const focused = document.activeElement;
      order.push(
        focused?.getAttribute("aria-label") ?? focused?.textContent ?? "",
      );
    }

    expect(order).toEqual([
      "Ir para o conteúdo",
      "Dashboard",
      "Saldos",
      "Dívidas de grão",
      "Movimentos",
      "Produtos",
      "Resíduo da limpeza",
      "Safras",
      "Hoje",
      "Minhas tarefas",
      "Parceiros",
      "Dados da companhia",
      "Membros",
      "Chaves de integração",
      "Assistentes conectados",
      "Alterações",
      "Requisições",
      "Abrir ou fechar o menu",
      "Cerealista Boa Safra",
      "Lauro",
    ]);
  });

  it("collapses and expands the menu with Ctrl+B", async () => {
    renderShell();
    const user = userEvent.setup();
    expect(sidebar()).toHaveAttribute("data-state", "expanded");

    await user.keyboard("{Control>}b{/Control}");
    expect(sidebar()).toHaveAttribute("data-state", "collapsed");

    await user.keyboard("{Control>}b{/Control}");
    expect(sidebar()).toHaveAttribute("data-state", "expanded");
  });

  it("collapses the menu with Cmd+B", async () => {
    renderShell();
    const user = userEvent.setup();

    await user.keyboard("{Meta>}b{/Meta}");

    expect(sidebar()).toHaveAttribute("data-state", "collapsed");
  });

  it("leaves the focus where it was when the menu collapses on a wide screen", async () => {
    renderShell();
    const user = userEvent.setup();
    const content = screen.getByRole("button", { name: "Cadastrar parceiro" });
    content.focus();

    await user.keyboard("{Control>}b{/Control}");

    expect(sidebar()).toHaveAttribute("data-state", "collapsed");
    expect(content).toHaveFocus();
  });

  it("does not take the letter b alone as a shortcut", async () => {
    renderShell();
    const user = userEvent.setup();

    await user.keyboard("b");

    expect(sidebar()).toHaveAttribute("data-state", "expanded");
  });

  it("keeps the names of the links when the menu is a rail", () => {
    setViewportWidth(900);
    renderShell();

    const nav = screen.getByRole("navigation", { name: "Menu principal" });
    expect(within(nav).getByRole("link", { name: "Parceiros" })).toBeInTheDocument();
    expect(within(nav).getByRole("link", { name: "Membros" })).toBeInTheDocument();
  });

  it("shows the label of a link as a tooltip when the rail is focused", async () => {
    setViewportWidth(900);
    renderShell();
    const user = userEvent.setup();

    await user.tab();
    await user.tab();

    expect(await screen.findByRole("tooltip")).toHaveTextContent("Dashboard");
  });

  it("shows no sidebar item as current outside the company pages", () => {
    pathname.current = "/companhias/nova";
    renderShell();

    const nav = screen.getByRole("navigation", { name: "Menu principal" });
    expect(within(nav).queryAllByRole("link", { current: "page" })).toHaveLength(0);
  });

  it("puts the connection notice between the header and the content", () => {
    renderShell();
    vi.spyOn(window.navigator, "onLine", "get").mockReturnValue(false);

    act(() => {
      window.dispatchEvent(new Event("offline"));
    });

    const notice = screen.getByRole("status");
    expect(notice).toHaveTextContent("Sem conexão com a internet.");
    expect(
      screen.getByRole("banner").compareDocumentPosition(notice) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(
      notice.compareDocumentPosition(screen.getByRole("main")) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
  });
});

describe("AppShell menu as a sheet on a phone", () => {
  afterEach(() => {
    pathname.current = "/parceiros";
  });

  it("starts closed, with no menu on the page", () => {
    setViewportWidth(360);
    renderShell();

    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.queryByRole("navigation", { name: "Menu principal" })).not.toBeInTheDocument();
  });

  it("moves focus into the sheet when it opens", async () => {
    setViewportWidth(360);
    renderShell();
    const user = userEvent.setup();

    await user.click(screen.getByRole("button", { name: "Abrir ou fechar o menu" }));

    const sheet = await screen.findByRole("dialog", { name: "Menu" });
    expect(sheet.contains(document.activeElement)).toBe(true);
  });

  it("closes with Esc and gives the focus back to the button that opened it", async () => {
    setViewportWidth(360);
    renderShell();
    const user = userEvent.setup();
    const opener = screen.getByRole("button", { name: "Abrir ou fechar o menu" });

    await user.click(opener);
    await screen.findByRole("dialog", { name: "Menu" });
    await user.keyboard("{Escape}");

    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    await waitFor(() => expect(opener).toHaveFocus());
  });

  it("closes when a link is chosen", async () => {
    setViewportWidth(360);
    renderShell();
    const user = userEvent.setup();

    await user.click(screen.getByRole("button", { name: "Abrir ou fechar o menu" }));
    const sheet = await screen.findByRole("dialog", { name: "Menu" });
    document.addEventListener("click", (event) => event.preventDefault(), {
      once: true,
    });
    await user.click(within(sheet).getByRole("link", { name: "Membros" }));

    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("opens with Ctrl+B", async () => {
    setViewportWidth(360);
    renderShell();
    const user = userEvent.setup();

    await user.keyboard("{Control>}b{/Control}");

    expect(await screen.findByRole("dialog", { name: "Menu" })).toBeInTheDocument();
  });

  it("makes every link of the menu at least 44 px high", async () => {
    setViewportWidth(360);
    renderShell();
    const user = userEvent.setup();

    await user.click(screen.getByRole("button", { name: "Abrir ou fechar o menu" }));
    const sheet = await screen.findByRole("dialog", { name: "Menu" });

    for (const link of within(sheet).getAllByRole("link")) {
      expect(link.className).toContain("max-md:h-11");
    }
  });
});
