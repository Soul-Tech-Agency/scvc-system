import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { TICKET_ID, aTicket } from "@/features/weighing/test/factories";
import { renderPage, serveTicket } from "@/features/weighing/test/helpers";
import { aPartnerDetail, anInvoice, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { TicketRouteView } from "./ticket-route-view";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });

const note = anInvoice({
  id: "n1",
  direction: "received",
  number: "4821",
  issuer_name: "João da Silva",
  issuer_document: "52998224725",
  total: 3_000_000,
});

describe("the ticket's page with the window of the notes", () => {
  beforeEach(resetNavigation);

  it("ties a received note to the entry ticket and leaves the focus on it, in the line of the page", async () => {
    const ticket = aTicket();
    const ties: unknown[] = [];
    serveTicket(ticket);
    server.use(
      http.get("/partners/{id}", ({ response }) =>
        response(200).json({ data: aPartnerDetail({ document: note.issuer_document }) }),
      ),
      http.get("/invoices", ({ request, response }) => {
        const ofTicket = new URL(request.url).searchParams.has("ticket_id");
        return response(200).json(pageOf(ofTicket && ties.length === 0 ? [] : [note], ofTicket ? 1 : 20));
      }),
      http.get("/invoices/{id}", ({ response }) => response(200).json({ data: note })),
      http.put("/invoices/{id}/ticket", async ({ params, request, response }) => {
        ties.push([params.id, await request.json()]);
        return response(200).json({
          data: { id: ticket.id, code: "48213", day: "2026-10-14", weight_kg: "17460", inbound: true, removed: false },
        });
      }),
    );
    renderPage(<TicketRouteView id={ticket.id} />);

    await userEvent.click(await screen.findByRole("button", { name: "Ligar a uma nota" }));
    const dialog = await screen.findByRole("dialog", { name: "Ligar a uma nota" });
    expect(dialog).toHaveAccessibleDescription("Ticket 48213");
    await userEvent.click(await within(dialog).findByRole("radio", { name: /^Nota 4821 · / }));
    const confirm = within(dialog).getByRole("button", { name: "Ligar a nota" });
    await waitFor(() => expect(confirm).toBeEnabled());
    await userEvent.click(confirm);

    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("link", { name: /^Nota 4821 · João da Silva · / })).toHaveFocus());
    expect(ties).toEqual([["n1", { ticket_id: ticket.id }]]);
    expect(screen.queryByRole("button", { name: "Ligar a uma nota" })).not.toBeInTheDocument();
  });
});

const PURCHASE_ID = "01960000-0000-7000-8000-0000000000f1";
const BY_TICKET = `/comercial/compras/nova?ticket=${TICKET_ID}`;
const BY_NOTE = "/comercial/compras/nova?nota=n1";
const PURCHASE = `/comercial/compras/${PURCHASE_ID}`;
const fromNote = { id: PURCHASE_ID, purchased_on: "2026-10-28", status: "pending", opened_from_note: true };

function noteWith(extra: Record<string, unknown>): typeof note {
  return { ...note, ...extra };
}

function serveTiedNote(extra: Record<string, unknown>, total = 1) {
  const reads = { count: 0 };
  server.use(
    http.get("/invoices", ({ response }) =>
      response(200).json({ data: [note], meta: { page: 1, per_page: 1, total } }),
    ),
    http.get("/invoices/{id}", ({ response }) => {
      reads.count += 1;
      return response(200).json({ data: noteWith(extra) });
    }),
  );
  return reads;
}

async function openMenu(options?: Parameters<typeof renderPage>[1]) {
  renderPage(<TicketRouteView id={TICKET_ID} />, options);
  await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
  return within(await screen.findByRole("menu"));
}

describe("the purchase of a ticket tied to a note (#176, AC-7)", () => {
  beforeEach(resetNavigation);

  it.each<[string, Record<string, unknown>, string, string]>([
    ["the form by the ticket, while the server doesn't tell the note's purchase", {}, "Registrar compra", BY_TICKET],
    ["the form by the note, when it has no purchase", { purchase: null }, "Registrar compra", BY_NOTE],
    [
      "the form by the note, when its purchase was canceled",
      { purchase: { ...fromNote, status: "canceled" } },
      "Registrar compra",
      BY_NOTE,
    ],
    ["the purchase opened from the note", { purchase: fromNote }, "Ver a compra", PURCHASE],
    [
      "the purchase linked to the note by hand",
      { operation: "purchase", operation_id: PURCHASE_ID, purchase: { ...fromNote, opened_from_note: false } },
      "Ver a compra",
      PURCHASE,
    ],
  ])("leads to %s", async (_where, extra, label, href) => {
    serveTicket(aTicket());
    serveTiedNote(extra);
    const menu = await openMenu();

    expect(await menu.findByRole("menuitem", { name: label })).toHaveAttribute("href", href);
    expect(menu.getAllByRole("menuitem", { name: /compra/ })).toHaveLength(1);
  });

  it("only says that there is a purchase to who can't see it", async () => {
    serveTicket(aTicket());
    serveTiedNote({ purchase: { hidden: true } });
    const menu = await openMenu({ membership: restrictedTo("ticket:read", "invoice:read", "purchase:create") });

    const item = await menu.findByRole("menuitem", { name: /A nota deste ticket já tem uma compra\.$/ });
    expect(item).toHaveTextContent(/^Registrar compra/);
    expect(item).toHaveAttribute("aria-disabled", "true");
    expect(item).not.toHaveAttribute("href");
  });

  it("starts no purchase of grain from a note whose purchase is of supplies (#184)", async () => {
    serveTicket(aTicket());
    serveTiedNote({ purchase: null, input_purchase: { ...fromNote, status: "registered" } });
    const menu = await openMenu();

    const item = await menu.findByRole("menuitem", { name: /A nota deste ticket já tem uma compra\.$/ });
    expect(item).not.toHaveAttribute("href");
    expect(menu.queryByRole("menuitem", { name: "Ver a compra" })).not.toBeInTheDocument();
  });

  it("keeps the way to the purchase when the ticket leaves the stock, and starts no other", async () => {
    serveTicket(aTicket({ stock_status: "reverted" }));
    serveTiedNote({ purchase: fromNote });
    const menu = await openMenu();

    expect(await menu.findByRole("menuitem", { name: "Ver a compra" })).toHaveAttribute("href", PURCHASE);
    expect(menu.queryByRole("menuitem", { name: /^Registrar compra/ })).not.toBeInTheDocument();
  });

  it("starts none by a free note either while the ticket is out of the stock", async () => {
    serveTicket(aTicket({ stock_status: "reverted" }));
    const reads = serveTiedNote({ purchase: null });
    const menu = await openMenu();

    await waitFor(() => expect(reads.count).toBe(1));
    const item = menu.getByRole("menuitem", { name: /^Registrar compra/ });
    expect(item).toHaveTextContent("Disponível quando o ticket estiver no estoque.");
    expect(item).not.toHaveAttribute("href");
  });

  it.each<[string, number, Parameters<typeof renderPage>[1]]>([
    ["who can't see notes", 1, { membership: restrictedTo("ticket:read", "purchase:create") }],
    ["a ticket on a server that ignores the filter and answers every note", 37, undefined],
  ])("reads no note for %s, and the form opens by the ticket", async (_who, total, options) => {
    serveTicket(aTicket());
    const reads = serveTiedNote({ purchase: fromNote }, total);
    const menu = await openMenu(options);

    expect(await menu.findByRole("menuitem", { name: "Registrar compra" })).toHaveAttribute("href", BY_TICKET);
    expect(reads.count).toBe(0);
  });

  it("opens by the ticket when it has no note, or when its note can't be read", async () => {
    serveTicket(aTicket());
    const free = await openMenu();
    expect(await free.findByRole("menuitem", { name: "Registrar compra" })).toHaveAttribute("href", BY_TICKET);
    cleanup();

    serveTiedNote({ purchase: fromNote });
    server.use(http.get("/invoices/{id}", ({ response }) => response(500).json(errorBody("internal", "Erro interno."))));
    const unread = await openMenu();
    expect(await unread.findByRole("menuitem", { name: "Registrar compra" })).toHaveAttribute("href", BY_TICKET);
  });

  it("waits for the note, so that nobody registers its purchase twice", async () => {
    let answer: () => void = () => undefined;
    const held = new Promise<void>((resolve) => {
      answer = resolve;
    });
    serveTicket(aTicket());
    serveTiedNote({});
    server.use(
      http.get("/invoices/{id}", async ({ response }) => {
        await held;
        return response(200).json({ data: noteWith({ purchase: fromNote }) });
      }),
    );
    const menu = await openMenu();

    const waiting = await menu.findByRole("menuitem", { name: /^Registrar compra/ });
    expect(waiting).toHaveTextContent("Carregando a nota deste ticket…");
    expect(waiting).toHaveAttribute("aria-disabled", "true");
    expect(waiting).not.toHaveAttribute("href");
    answer();
    expect(await menu.findByRole("menuitem", { name: "Ver a compra" })).toHaveAttribute("href", PURCHASE);
  });
});
