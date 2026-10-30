import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Ticket } from "../api/tickets";
import { TICKET_ID, aTicket } from "../test/factories";
import { lastQuery, renderPage, serveTicket, serveTickets } from "../test/helpers";
import { TicketPage } from "./ticket-page";
import { TicketsPage } from "./tickets-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 8_000 });

const BANNER_TEXT =
  "Este ticket foi excluído na balança em 29/10/2026 11:20 e continua no sistema. Confira se ele deve ser removido ou corrigido.";
const IN_STOCK_TEXT = "Este ticket já está no estoque. Desfaça o lançamento antes de remover.";

const open = {
  id: "01960000-0000-7000-8000-000000000e01",
  status: "open" as const,
  detected_at: "2026-10-29T14:20:05Z",
  removed_at_scale_at: "2026-10-29T14:18:40Z",
  kept_at: null,
  kept_by_user_id: null,
  kept_by_name: null,
  returned_at: null,
};

function removed(overrides: Partial<Ticket> = {}): Ticket {
  return aTicket({ stock_status: "rejected", stock_movement_id: null, scale_removal: open, ...overrides });
}

async function findBanner() {
  const title = await screen.findByText("Excluído na balança", { selector: "[data-slot='alert-title']" });
  const banner = title.closest("[data-slot='alert']");
  if (!(banner instanceof HTMLElement)) throw new Error("No banner");
  return banner;
}

describe("Ticket removed at the scale", () => {
  beforeEach(() => resetNavigation());

  it("shows the banner with its text and the three actions on a ticket outside the stock", async () => {
    serveTicket(removed());
    renderPage(<TicketPage id={TICKET_ID} />);

    const banner = await findBanner();
    expect(banner).toHaveAttribute("role", "status");
    expect(banner).toHaveTextContent(BANNER_TEXT);
    expect(banner).not.toHaveTextContent(IN_STOCK_TEXT);
    expect(within(banner).getByRole("button", { name: "Remover ticket" })).toBeInTheDocument();
    expect(within(banner).getByRole("link", { name: "Corrigir" })).toBeInTheDocument();
    expect(within(banner).getByRole("button", { name: "Manter no sistema" })).toBeInTheDocument();
    expect(screen.getByText("Excluído na balança", { selector: "[data-slot='badge'] *, [data-slot='badge']" })).toBeInTheDocument();
  });

  it("removes the ticket through the existing confirmation", async () => {
    serveTicket(removed());
    renderPage(<TicketPage id={TICKET_ID} />);

    await userEvent.click(within(await findBanner()).getByRole("button", { name: "Remover ticket" }));
    expect(await screen.findByRole("alertdialog", { name: "Remover o ticket 48213?" })).toBeInTheDocument();
  });

  it.each(["requested", "posted", "reversal_requested"] as const)(
    "says the ticket is in the stock and does not offer removal when it is %s",
    async (stock_status) => {
      serveTicket(removed({ stock_status }));
      renderPage(<TicketPage id={TICKET_ID} />);

      const banner = await findBanner();
      expect(banner).toHaveTextContent(IN_STOCK_TEXT);
      expect(within(banner).queryByRole("button", { name: "Remover ticket" })).not.toBeInTheDocument();
      expect(within(banner).getByRole("button", { name: "Manter no sistema" })).toBeInTheDocument();
    },
  );

  it("shows only the text to someone who can only read tickets", async () => {
    serveTicket(removed());
    renderPage(<TicketPage id={TICKET_ID} />, { membership: restrictedTo("ticket:read") });

    const banner = await findBanner();
    expect(banner).toHaveTextContent(BANNER_TEXT);
    expect(within(banner).queryByRole("button")).not.toBeInTheDocument();
    expect(within(banner).queryByRole("link")).not.toBeInTheDocument();
  });

  it("offers removal without keeping or correcting to someone who can only delete", async () => {
    serveTicket(removed());
    renderPage(<TicketPage id={TICKET_ID} />, { membership: restrictedTo("ticket:read", "ticket:delete") });

    const banner = await findBanner();
    expect(within(banner).getByRole("button", { name: "Remover ticket" })).toBeInTheDocument();
    expect(within(banner).queryByRole("button", { name: "Manter no sistema" })).not.toBeInTheDocument();
    expect(within(banner).queryByRole("link", { name: "Corrigir" })).not.toBeInTheDocument();
  });

  it("keeps the ticket in the system: posts, toasts, and the banner goes away after the refetch", async () => {
    const success = vi.spyOn(notify, "success");
    let current = removed();
    serveTicket(() => current);
    const calls: string[] = [];
    server.use(
      http.post("/tickets/{id}/scale-removal/keep", ({ params, response }) => {
        calls.push(params.id);
        const kept = { ...open, status: "kept" as const, kept_at: "2026-10-29T15:00:00Z", kept_by_user_id: "u1", kept_by_name: "Ana Souza" };
        current = removed({ scale_removal: kept, scale_removals: [kept] });
        return response(200).json({ data: current });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    await userEvent.click(within(await findBanner()).getByRole("button", { name: "Manter no sistema" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Ticket mantido no sistema."));
    expect(calls).toEqual([TICKET_ID]);
    await waitFor(() => expect(screen.queryByText(BANNER_TEXT)).not.toBeInTheDocument());
    expect(screen.getByRole("heading", { level: 1, name: "Ticket 48213" })).toHaveFocus();
    const history = screen.getByRole("list", { name: "Exclusões do ticket na balança" });
    expect(within(history).getAllByRole("listitem").map((item) => item.textContent)).toEqual([
      "Excluído na balança em 29/10/2026 11:20.",
      "Mantido no sistema por Ana Souza em 29/10/2026 12:00.",
    ]);
  });

  it("toasts the API's message when keeping fails", async () => {
    const error = vi.spyOn(notify, "error");
    serveTicket(removed());
    server.use(
      http.post("/tickets/{id}/scale-removal/keep", ({ response }) =>
        response(422).json(errorBody("scale_removal_not_open", "O alerta deste ticket já foi resolvido.")),
      ),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    await userEvent.click(within(await findBanner()).getByRole("button", { name: "Manter no sistema" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("O alerta deste ticket já foi resolvido."));
  });

  it("has no banner for a kept alert, and lists the history with the return", async () => {
    serveTicket(
      aTicket({
        scale_removal: null,
        scale_removals: [
          { ...open, status: "returned", kept_at: "2026-10-29T15:00:00Z", returned_at: "2026-10-30T12:00:00Z" },
        ],
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    const history = await screen.findByRole("list", { name: "Exclusões do ticket na balança" });
    expect(within(history).getAllByRole("listitem").map((item) => item.textContent)).toEqual([
      "Excluído na balança em 29/10/2026 11:20.",
      "Mantido no sistema por um ex-membro em 29/10/2026 12:00.",
      "Voltou na balança em 30/10/2026 09:00.",
    ]);
    expect(screen.queryByText("Excluído na balança", { selector: "[data-slot='alert-title']" })).not.toBeInTheDocument();
    expect(screen.queryByText("Excluído na balança", { selector: "[data-slot='badge']" })).not.toBeInTheDocument();
  });

  it("marks the row in the list and filters by the alert", async () => {
    const served = serveTickets(() => [removed({ id: "t9", scale_code: "48999" }), aTicket({ id: "t1" })]);
    renderPage(<TicketsPage />, { searchParams: "?excluido=true&periodo=todos" });

    await screen.findByRole("table");
    expect(lastQuery(served).get("removed_at_scale")).toBe("true");
    expect(screen.getByRole("combobox", { name: "Excluído na balança: Só excluídos na balança" })).toBeInTheDocument();
    const row = screen.getByRole("row", { name: /48999/ });
    expect(within(row).getByText("Excluído na balança")).toBeInTheDocument();
    expect(within(screen.getByRole("row", { name: /48213/ })).queryByText("Excluído na balança")).not.toBeInTheDocument();
  });

  it("does not send the filter when it is off, and offers it as 'Só excluídos na balança'", async () => {
    const served = serveTickets(() => [aTicket()]);
    renderPage(<TicketsPage />, { searchParams: "?periodo=todos" });

    await screen.findByRole("table");
    await userEvent.click(screen.getByRole("combobox", { name: "Excluído na balança: Todos" }));
    expect(screen.getAllByRole("option").map((option) => option.textContent)).toEqual(["Todos", "Só excluídos na balança"]);
    expect(lastQuery(served).has("removed_at_scale")).toBe(false);
  });
});
