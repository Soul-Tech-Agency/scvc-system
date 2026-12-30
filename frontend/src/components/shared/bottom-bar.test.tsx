import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http, HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Membership } from "@/lib/permissions";
import { setViewportWidth } from "@/test/match-media";
import { server } from "@/test/msw/server";
import { renderWithProviders } from "@/test/render";

import { AppShell } from "./app-shell";

const { pathname } = vi.hoisted(() => ({ pathname: { current: "/" } }));

vi.mock("next/navigation", () => ({ usePathname: () => pathname.current }));

const owner: Membership = { role: "owner", permissions: [] };

function shell(kind: "farm" | "grain_merchant" = "grain_merchant", membership = owner) {
  return (
    <AppShell kind={kind} membership={membership}>
      <h1>Página</h1>
    </AppShell>
  );
}

const bar = () => screen.findByRole("navigation", { name: "Atalhos" });
const more = async () => within(await bar()).findByRole("button", { name: /^Mais/ });

describe("BottomBar", () => {
  beforeEach(() => {
    setViewportWidth(360);
    server.use(
      http.get("*/employees/me", () => HttpResponse.json({ error: { code: "not_found", message: "" } }, { status: 404 })),
      http.get("*/scale-reviews/summary", () => HttpResponse.json({ data: { removals: 0, changes: 0, months_closed: 0 } })),
    );
  });

  afterEach(() => {
    setViewportWidth(1280);
    pathname.current = "/";
  });

  it("is not drawn on a computer", () => {
    setViewportWidth(1280);
    renderWithProviders(shell());

    expect(screen.queryByRole("navigation", { name: "Atalhos" })).not.toBeInTheDocument();
  });

  it("shows four destinations with the menu's full names, after the content", async () => {
    renderWithProviders(shell());

    await more();
    const links = within(await bar()).getAllByRole("link");
    expect(links.map((link) => link.textContent)).toEqual(["Dashboard", "Tickets", "A pagar", "Saldos"]);
    expect(within(await bar()).getByRole("link", { name: "Contas a pagar" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-pagar",
    );
    const order = screen.getByRole("main").compareDocumentPosition(await bar());
    expect(order & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it("keeps the destination active on its sub-pages", async () => {
    pathname.current = "/balanca/tickets/42";
    renderWithProviders(shell());

    await more();
    const current = within(await bar()).getAllByRole("link").filter((link) => link.hasAttribute("aria-current"));
    expect(current.map((link) => link.textContent)).toEqual(["Tickets"]);
    expect(await more()).toHaveAccessibleName("Mais");
  });

  it("marks Mais when the current page is only in the menu", async () => {
    pathname.current = "/parceiros";
    renderWithProviders(shell());

    expect(await more()).toHaveAccessibleName("Mais, contém a página atual");
  });

  it("opens the menu from Mais and takes the focus back when it closes", async () => {
    const user = userEvent.setup();
    renderWithProviders(shell());
    const button = await more();
    expect(button).toHaveAttribute("aria-haspopup", "dialog");
    expect(button).toHaveAttribute("aria-expanded", "false");

    await user.click(button);
    expect(await screen.findByRole("dialog", { name: "Menu" })).toBeInTheDocument();
    expect(button).toHaveAttribute("aria-expanded", "true");
    await user.keyboard("{Escape}");

    await waitFor(() => expect(button).toHaveFocus());
  });

  it("gives the focus back to the header's button when that one opened the menu", async () => {
    const user = userEvent.setup();
    renderWithProviders(shell());
    await more();
    const opener = screen.getByRole("button", { name: "Abrir ou fechar o menu" });

    await user.click(opener);
    await screen.findByRole("dialog", { name: "Menu" });
    await user.keyboard("{Escape}");

    await waitFor(() => expect(opener).toHaveFocus());
  });

  it("has no Mais when the menu has nothing else", async () => {
    renderWithProviders(shell("farm", { role: "restricted", permissions: [] }));

    expect(await within(await bar()).findByRole("link", { name: "Minhas tarefas" })).toBeInTheDocument();
    expect(within(await bar()).queryByRole("button")).not.toBeInTheDocument();
  });

  it("follows the company when it changes", async () => {
    const { rerender } = renderWithProviders(shell());
    await more();
    rerender(shell("farm"));

    const links = within(await bar()).getAllByRole("link");
    expect(links.map((link) => link.textContent)).toEqual(["Dashboard", "Aplicações", "Colheitas", "A pagar"]);
  });

  it("does not wait for the permission catalog", async () => {
    server.use(http.get("*/permissions", () => new Promise<never>(() => undefined)));
    renderWithProviders(shell());

    expect(await more()).toBeInTheDocument();
  });

  it("keeps the last visible height while a text field hides it", async () => {
    const measures: (() => void)[] = [];
    vi.stubGlobal("ResizeObserver", class {
      constructor(measure: () => void) {
        measures.push(measure);
      }
      observe() {}
      unobserve() {}
      disconnect() {}
    });
    const height = vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockReturnValue(57);
    const { unmount } = renderWithProviders(shell());
    await more();
    const reserved = () => document.documentElement.style.getPropertyValue("--bottom-bar-height");

    measures.forEach((measure) => measure());
    expect(reserved()).toBe("57px");
    height.mockReturnValue(0);
    measures.forEach((measure) => measure());
    expect(reserved()).toBe("57px");
    unmount();
    expect(reserved()).toBe("");
    height.mockRestore();
    vi.unstubAllGlobals();
  });

  it("tells on Mais how many records wait for review", async () => {
    server.use(http.get("*/scale-reviews/summary", () => HttpResponse.json({ data: { removals: 1, changes: 2, months_closed: 1 } })));
    renderWithProviders(shell());

    expect(await screen.findByTestId("bottom-bar-review-dot")).toBeInTheDocument();
    expect(await more()).toHaveAccessibleName("Mais, 4 para revisar");
  });

  it("sums the other two counts when the answer has no closed months", async () => {
    server.use(http.get("*/scale-reviews/summary", () => HttpResponse.json({ data: { removals: 1, changes: 2 } })));
    renderWithProviders(shell());

    expect(await screen.findByTestId("bottom-bar-review-dot")).toBeInTheDocument();
    expect(await more()).toHaveAccessibleName("Mais, 3 para revisar");
  });

  it("counts the person's tasks on Minhas tarefas, or on Mais when the bar has no place for it", async () => {
    server.use(
      http.get("*/tasks/mine/notice", () =>
        HttpResponse.json({ data: { new: 2, due_today: 1, overdue: 0, total: 3 } }),
      ),
    );
    const { unmount } = renderWithProviders(shell("farm", { role: "restricted", permissions: [] }));

    const link = await within(await bar()).findByRole("link", { name: "Minhas tarefas, 3 precisam de você" });
    expect(within(link).getByText("3")).toHaveAttribute("aria-hidden", "true");
    unmount();

    renderWithProviders(shell());
    await waitFor(async () => expect(await more()).toHaveAccessibleName("Mais, 3 precisam de você em Minhas tarefas"));
    expect(screen.getByTestId("bottom-bar-review-dot")).toBeInTheDocument();
  });

  it("keeps its place, empty, until it knows whether the person is an employee", async () => {
    server.use(http.get("*/employees/me", () => new Promise<never>(() => undefined)));
    renderWithProviders(shell());

    expect(within(await bar()).getByRole("list")).toBeEmptyDOMElement();
  });
});
