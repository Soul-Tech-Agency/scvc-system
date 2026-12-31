import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";

import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setViewportWidth } from "@/test/match-media";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { TICKET_ID, aTicket, aTicketParticipant, aTicketProduct } from "../test/factories";
import { renderPage, serveTicket } from "../test/helpers";
import { TicketPage } from "./ticket-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 8_000 });

const STALE_START = "O estoque recusou este ticket pela regra antiga";
const own = aTicketParticipant({ partner_id: null, partner_name: null, own_stock: true });
const partner = aTicketParticipant({ own_stock: false });
const categories = [
  ["grain", aTicketProduct({ product_category: "grain" })],
  ["seed", aTicketProduct({ product_category: "seed", product_subcategory: "corn" })],
  ["fuel", aTicketProduct({ product_category: "fuel", product_subcategory: "diesel_s10", product_unit: "liter" })],
] as const;

const refused = (overrides: Parameters<typeof aTicket>[0]) =>
  aTicket({ direction: "outbound", stock_status: "rejected", stock_rejection: "insufficient_stock", stock_movement_id: null, ...overrides });

const blockOf = async () =>
  (await screen.findByRole("heading", { level: 2, name: "Situação no estoque: Recusado pelo estoque" })).closest("[data-slot='alert']") as HTMLElement;

beforeEach(() => {
  resetNavigation();
  setViewportWidth(1280);
});

describe("AC-24: stale insufficient_stock refusal of a partner ticket, any product", () => {
  it.each(categories)("%s: old-rule text, Relançar is the only and primary button, nothing says only grain", async (_name, product) => {
    serveTicket(refused({ product, participants: [partner] }));
    renderPage(<TicketPage id={TICKET_ID} />);

    const block = await blockOf();
    expect(block).toHaveTextContent(STALE_START);
    expect(block).not.toHaveTextContent(/só grão|so grao/i);
    expect(block).not.toHaveTextContent("O estoque da companhia");
    const buttons = within(block).getAllByRole("button");
    expect(buttons.map((b) => b.textContent)).toEqual(["Relançar no estoque"]);
    expect(within(block).queryByRole("link")).not.toBeInTheDocument();
    // Primary (default) variant, not the outline used when another fix leads.
    expect(buttons[0]).toHaveAttribute("data-variant", "default");
  });

  it("a member without ticket:update sees the text but no Relançar", async () => {
    serveTicket(refused({ product: categories[1][1], participants: [partner] }));
    renderPage(<TicketPage id={TICKET_ID} />, { membership: restrictedTo("ticket:read") });

    const block = await blockOf();
    expect(block).toHaveTextContent(STALE_START);
    expect(within(block).queryByRole("button", { name: "Relançar no estoque" })).not.toBeInTheDocument();
  });

  it("own stock keeps its own refusal text, for non-grain too", async () => {
    serveTicket(refused({ product: categories[1][1], participants: [own] }));
    renderPage(<TicketPage id={TICKET_ID} />);

    const block = await blockOf();
    expect(block).toHaveTextContent("O estoque da companhia não tem essa quantidade.");
    expect(block).not.toHaveTextContent(STALE_START);
  });

  it("Relançar is reachable by keyboard at 360px and opens the dialog with the old-rule reason", async () => {
    setViewportWidth(360);
    serveTicket(refused({ product: categories[1][1], participants: [partner] }));
    renderPage(<TicketPage id={TICKET_ID} />);

    const block = await blockOf();
    const button = within(block).getByRole("button", { name: "Relançar no estoque" });
    button.focus();
    expect(button).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByRole("status")).toHaveTextContent(
      "O estoque recusou este ticket antes: o saldo do parceiro não podia ficar negativo (regra antiga).",
    );
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(button).toHaveFocus();
  });

  it("a posted ticket that still carries the code does not show the sale shortcut", async () => {
    serveTicket(aTicket({ stock_status: "posted", stock_rejection: "insufficient_stock", participants: [partner] }));
    renderPage(<TicketPage id={TICKET_ID} />);
    await screen.findByRole("heading", { level: 2, name: /Situação no estoque/ });
    expect(screen.queryByRole("link", { name: "Registrar a venda" })).not.toBeInTheDocument();
  });
});

describe("nothing in the weighing feature still says only grain may go negative", () => {
  const walk = (dir: string): string[] =>
    readdirSync(dir).flatMap((name) => {
      const path = join(dir, name);
      if (statSync(path).isDirectory()) return walk(path);
      return /\.(ts|tsx)$/.test(name) && !/\.test\./.test(name) ? [path] : [];
    });

  it("has no user-facing sentence tying a negative balance, or the sale shortcut, to grain", () => {
    const root = join(__dirname, "..");
    for (const file of walk(root)) {
      const source = readFileSync(file, "utf8");
      expect(source, file).not.toMatch(/só grão pode ficar/i);
      expect(source, file).not.toMatch(/Registrar a venda/);
      expect(source, file).not.toMatch(/comprar a diferença/);
    }
  });
});
