import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { TICKET_ID, aTicket } from "../test/factories";
import { renderPage, serveTicket, serveTickets } from "../test/helpers";
import { APPROVE_LABEL, NO_DISCOUNT_TEXT, SINGLE_DISCOUNT_TEXT } from "./single-discount";
import { TicketPage } from "./ticket-page";
import { TicketsPage } from "./tickets-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });

const waiting = aTicket({ single_discount: { approval: null } });
const approved = aTicket({
  single_discount: {
    approval: {
      approved_at: "2026-12-29T13:00:00Z",
      user_id: "01960000-0000-7000-8000-000000000002",
      user_name: "Ana Souza",
      reason: "Só umidade mesmo",
    },
  },
});

describe("a ticket with a single discount", () => {
  beforeEach(() => resetNavigation());

  it("warns until a person says it is right, with a reason", async () => {
    let current = waiting;
    const sent: unknown[] = [];
    serveTicket(() => current);
    server.use(
      http.post("/tickets/{id}/single-discount/approve", async ({ request, response }) => {
        sent.push(await request.json());
        current = approved;
        return response(200).json({ data: approved });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    expect(await screen.findByText(SINGLE_DISCOUNT_TEXT)).toBeInTheDocument();
    expect(screen.getByText("Um só desconto")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: APPROVE_LABEL }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: APPROVE_LABEL }));
    expect(await within(dialog).findByText("Escreva o motivo (pelo menos 3 letras).")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Só umidade mesmo");
    await userEvent.click(within(dialog).getByRole("button", { name: APPROVE_LABEL }));

    const line = await screen.findByText(/^Desconto único conferido por Ana Souza em .* Motivo: Só umidade mesmo$/);
    expect(sent).toEqual([{ reason: "Só umidade mesmo" }]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(line.closest("[role='note']")).toHaveFocus();
    expect(screen.queryByText("Um só desconto")).not.toBeInTheDocument();
  });

  it("asks about an entry with no discount at all", async () => {
    serveTicket(aTicket({ discounts: [], single_discount: { approval: null } }));
    renderPage(<TicketPage id={TICKET_ID} />);

    expect(await screen.findByText(NO_DISCOUNT_TEXT)).toBeInTheDocument();
    expect(screen.getByText("Sem desconto")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: APPROVE_LABEL }));
    expect(await screen.findByRole("dialog", { name: /não tem desconto mesmo\?$/ })).toBeInTheDocument();
  });

  it("shows the warning without the button to who cannot change tickets", async () => {
    serveTicket(waiting);
    renderPage(<TicketPage id={TICKET_ID} />, { membership: restrictedTo("ticket:read") });

    expect(await screen.findByText(SINGLE_DISCOUNT_TEXT)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: APPROVE_LABEL })).not.toBeInTheDocument();
  });

  it("says nothing on a ticket that has no such warning", async () => {
    serveTicket(aTicket());
    renderPage(<TicketPage id={TICKET_ID} />);

    expect(await screen.findByRole("heading", { level: 2, name: "Descontos" })).toBeInTheDocument();
    expect(screen.queryByText(SINGLE_DISCOUNT_TEXT)).not.toBeInTheDocument();
  });

  it("is marked in the list and found by the filter", async () => {
    const served = serveTickets(() => [waiting]);
    renderPage(<TicketsPage />, { searchParams: "?desconto=conferir" });

    expect((await screen.findAllByText("Um só desconto")).length).toBeGreaterThan(0);
    expect(served.queries.at(-1)?.get("single_discount_waiting")).toBe("true");
  });
});
