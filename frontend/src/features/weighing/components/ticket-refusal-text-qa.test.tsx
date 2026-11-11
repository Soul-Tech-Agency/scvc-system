import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setViewportWidth } from "@/test/match-media";
import { resetNavigation } from "@/test/navigation";

import { TICKET_ID, aTicket, aTicketParticipant, aTicketProduct } from "../test/factories";
import { renderPage, serveTicket } from "../test/helpers";
import { TicketCorrectionPage } from "./ticket-correction-page";
import { TicketPage } from "./ticket-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 8_000 });

const OWN = "O estoque da companhia não tem essa quantidade. Se o grão saiu mesmo, o ticket entra na sobra técnica no fechamento da safra.";
const NON_GRAIN =
  "O produtor não tem essa quantidade deste produto no estoque, e só grão pode ficar com saldo negativo. Registre a entrada do produto para ele, ou a venda se ele comprou da empresa, e depois relance o ticket.";
const OLD = "O produtor não tem essa quantidade no estoque. Se ele vai comprar a diferença, registre a venda para ele e relance o ticket.";
const OLD_SHORT = "o produtor não tem essa quantidade no estoque.";
const OWN_SHORT = "o estoque da companhia não tem essa quantidade.";
const NON_GRAIN_SHORT = "o produtor não tem essa quantidade deste produto no estoque.";

const own = aTicketParticipant({ partner_id: null, partner_name: null, own_stock: true });
const partner = aTicketParticipant({ own_stock: false });
const grain = aTicketProduct({ product_category: "grain" });
const seed = aTicketProduct({ product_category: "seed", product_subcategory: "corn" });

interface Case {
  name: string;
  overrides: Parameters<typeof aTicket>[0];
  text: string;
  short: string;
  sale: boolean;
}

const cases: Case[] = [
  { name: "own stock + grain", overrides: { product: grain, participants: [own] }, text: OWN, short: OWN_SHORT, sale: false },
  { name: "own stock + seed", overrides: { product: seed, participants: [own] }, text: OWN, short: OWN_SHORT, sale: false },
  { name: "partner + seed", overrides: { product: seed, participants: [partner] }, text: NON_GRAIN, short: NON_GRAIN_SHORT, sale: false },
  { name: "partner + grain", overrides: { product: grain, participants: [partner] }, text: OLD, short: OLD_SHORT, sale: true },
  { name: "unknown product", overrides: { product: null, participants: [partner] }, text: OLD, short: OLD_SHORT, sale: false },
];

const refused = (overrides: Parameters<typeof aTicket>[0]) =>
  aTicket({ direction: "outbound", stock_status: "rejected", stock_rejection: "insufficient_stock", stock_movement_id: null, ...overrides });

beforeEach(() => {
  resetNavigation();
  setViewportWidth(1280);
});

describe.each(cases)("insufficient_stock refusal: $name", ({ overrides, text, short, sale }) => {
  it("shows its text on the ticket page, with or without the sale button, and in the repost dialog", async () => {
    serveTicket(refused(overrides));
    renderPage(<TicketPage id={TICKET_ID} />);

    const heading = await screen.findByRole("heading", { level: 2, name: "Situação no estoque: Recusado pelo estoque" });
    const block = heading.closest("[data-slot='alert']") as HTMLElement;
    expect(block).toHaveTextContent(text);
    if (text !== OLD) expect(block).not.toHaveTextContent("O produtor não tem essa quantidade no estoque.");
    if (text !== OLD) expect(block).not.toHaveTextContent("comprar a diferença");
    const link = within(block).queryByRole("link", { name: "Registrar a venda" });
    if (sale) expect(link).toBeInTheDocument();
    else expect(link).not.toBeInTheDocument();
    expect(within(block).getByRole("button", { name: "Relançar no estoque" })).toBeInTheDocument();

    await userEvent.click(within(block).getByRole("button", { name: "Relançar no estoque" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByRole("status")).toHaveTextContent(`O estoque recusou este ticket antes: ${short}`);
  });

  it("shows its text on the correction page inside a status region", async () => {
    serveTicket(refused(overrides));
    renderPage(<TicketCorrectionPage id={TICKET_ID} />);

    await screen.findByRole("heading", { level: 1, name: "Corrigir ticket 48213" });
    const region = screen.getByText("O estoque recusou este ticket. Corrija o que estiver errado e relance o ticket.").closest("[role='status']");
    expect(region).toHaveTextContent(text);
    if (text !== OLD) expect(region).not.toHaveTextContent("comprar a diferença");
  });
});

describe("insufficient_stock refusal at phone width", () => {
  it("keeps the own-stock text and has no sale button at 360px", async () => {
    setViewportWidth(360);
    serveTicket(refused({ product: grain, participants: [own] }));
    renderPage(<TicketPage id={TICKET_ID} />);
    const heading = await screen.findByRole("heading", { level: 2, name: "Situação no estoque: Recusado pelo estoque" });
    const block = heading.closest("[data-slot='alert']") as HTMLElement;
    expect(block).toHaveTextContent(OWN);
    expect(within(block).queryByRole("link", { name: "Registrar a venda" })).not.toBeInTheDocument();
    expect(within(block).getByRole("button", { name: "Relançar no estoque" })).toBeInTheDocument();
  });
});

describe("other refusal codes stay unchanged for an own-stock ticket", () => {
  it("keeps product_unit_not_kilogram text and fix button, and shows the unknown code", async () => {
    serveTicket(refused({ stock_rejection: "product_unit_not_kilogram", product: grain, participants: [own] }));
    const { unmount } = renderPage(<TicketPage id={TICKET_ID} />);
    const heading = await screen.findByRole("heading", { level: 2, name: "Situação no estoque: Recusado pelo estoque" });
    const block = heading.closest("[data-slot='alert']") as HTMLElement;
    expect(block).not.toHaveTextContent("O estoque da companhia");
    expect(within(block).getByRole("button", { name: "Trocar o produto vinculado" })).toBeInTheDocument();
    unmount();

    serveTicket(refused({ stock_rejection: "weird_code", product: seed, participants: [own] }));
    renderPage(<TicketPage id={TICKET_ID} />);
    const other = (
      await screen.findByRole("heading", { level: 2, name: "Situação no estoque: Recusado pelo estoque" })
    ).closest("[data-slot='alert']") as HTMLElement;
    expect(other).toHaveTextContent("O estoque recusou este ticket. Tente relançar");
    expect(other).toHaveTextContent("Código: weird_code");
    expect(other).not.toHaveTextContent("O estoque da companhia");
  });
});
