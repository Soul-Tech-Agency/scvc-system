import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aTicket } from "@/features/weighing/test/factories";
import { renderPage, serveTicket } from "@/features/weighing/test/helpers";
import { aPartnerDetail, anInvoice, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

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
          data: { id: ticket.id, code: "48213", day: "2026-10-14", weight_kg: "17460", removed: false },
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
