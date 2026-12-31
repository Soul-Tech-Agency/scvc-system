import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { anInvoice, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Ticket } from "../api/tickets";
import { aTicket } from "../test/factories";
import { renderPage, serveTicket } from "../test/helpers";
import { aManualTicket } from "../test/manual";
import { TicketPage } from "./ticket-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });

const note = anInvoice({ id: "n1", direction: "received", number: "4821", issuer_name: "João da Silva", total: 3_000_000 });
const NOTE = /^Nota 4821 · João da Silva · R\$\s30\.000,00$/;
const NONE = "Nenhuma nota ligada a este ticket.";

function serveNotes(total: number) {
  const queries: Record<string, string>[] = [];
  server.use(
    http.get("/invoices", ({ request, response }) => {
      queries.push(Object.fromEntries(new URL(request.url).searchParams));
      return response(200).json({ data: total > 0 ? [note] : [], meta: { page: 1, per_page: 1, total } });
    }),
  );
  return queries;
}

async function openTicket(ticket: Ticket, options?: Parameters<typeof renderPage>[1]) {
  renderPage(<TicketPage id={ticket.id} />, options);
  return screen.findByRole("region", { name: "O ticket" });
}

describe("the note of an entry ticket", () => {
  beforeEach(resetNavigation);

  it.each([
    ["from the scale", aTicket()],
    ["typed by hand", aManualTicket()],
  ])("is on a ticket %s, with who issued it and its total, and leads to its page", async (_what, ticket) => {
    serveTicket(ticket);
    const queries = serveNotes(1);
    const facts = await openTicket(ticket);

    expect(await within(facts).findByRole("link", { name: NOTE })).toHaveAttribute("href", "/fiscal/notas/n1");
    expect(queries).toEqual([{ ticket_id: ticket.id, per_page: "1" }]);
  });

  it("says that the ticket has none", async () => {
    serveTicket(aTicket());
    serveNotes(0);
    expect(await within(await openTicket(aTicket())).findByText(NONE)).toBeInTheDocument();
  });

  it("shows no note that isn't the ticket's, when an older server ignores the filter and answers them all", async () => {
    serveTicket(aTicket());
    const queries = serveNotes(37);
    const facts = await openTicket(aTicket());

    await waitFor(() => expect(queries).toHaveLength(1));
    await waitFor(() => expect(within(facts).queryByText("Nota")).not.toBeInTheDocument());
    expect(within(facts).queryByRole("link", { name: NOTE })).not.toBeInTheDocument();
  });

  it("says that it couldn't be read, and reads it again when asked", async () => {
    serveTicket(aTicket());
    server.use(http.get("/invoices", ({ response }) => response(500).json(errorBody("internal", "Erro interno."))));
    const facts = await openTicket(aTicket());

    expect(await within(facts).findByText("Não foi possível carregar a nota deste ticket.")).toBeInTheDocument();
    serveNotes(1);
    await userEvent.click(within(facts).getByRole("button", { name: "Tentar de novo" }));
    expect(await within(facts).findByRole("link", { name: NOTE })).toBeInTheDocument();
  });

  it("goes away when the API refuses the notes to who lost the permission", async () => {
    serveTicket(aTicket());
    server.use(
      http.get("/invoices", ({ response }) => response(403).json(errorBody("forbidden", "Você não tem permissão."))),
    );
    const facts = await openTicket(aTicket());

    await waitFor(() => expect(within(facts).queryByText("Nota")).not.toBeInTheDocument());
  });

  it.each([
    ["for who can't see notes", aTicket(), restrictedTo("ticket:read")],
    ["on an exit", aTicket({ direction: "outbound" }), undefined],
  ])("isn't there nor asked %s", async (_what, ticket, membership) => {
    serveTicket(ticket);
    const queries = serveNotes(1);
    const facts = await openTicket(ticket, { membership });

    expect(within(facts).queryByText("Nota")).not.toBeInTheDocument();
    expect(queries).toEqual([]);
  });
});
