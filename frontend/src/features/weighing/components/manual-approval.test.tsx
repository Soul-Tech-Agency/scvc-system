import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { ManualInfo } from "../lib/manual-ticket";
import { renderPage, serveTicket } from "../test/helpers";
import { MANUAL_TICKET_ID, aManualTicket, pick, safra, serveRecords } from "../test/manual";
import { APPROVE_LABEL, ASK_APPROVER, REFUSE_LABEL, RELAUNCH_TO_APPROVE, WAITING_TEXT } from "./manual-approval";
import { HARVEST_ASKS_APPROVAL } from "./repost-ticket-dialog";
import { TicketPage } from "./ticket-page";
import { STATUS_HEADING_ID } from "./ticket-status-block";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
const flag = vi.hoisted(() => ({ approval: false }));
vi.mock("../lib/manual-ticket", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/manual-ticket")>()),
  get MANUAL_APPROVAL_OFFERED() {
    return flag.approval;
  },
}));

vi.setConfig({ testTimeout: 30_000 });

const NOBODY = { decided_at: null, decided_by_user_id: null, decided_by_name: null, reason: null };
const ANA = {
  decided_at: "2026-12-30T13:00:00Z",
  decided_by_user_id: "01960000-0000-7000-8000-000000000002",
  decided_by_name: "Ana Souza",
  reason: null,
};

function ticketWith(stock: Parameters<typeof aManualTicket>[0], approval: ManualInfo["approval"]) {
  return aManualTicket({ stock_movement_id: null, ...stock }, { approval });
}

const waiting = ticketWith(
  { stock_status: "rejected", stock_rejection: "awaiting_approval" },
  { status: "waiting", version: 3, ...NOBODY },
);
const approved = ticketWith(
  { stock_status: "requested", stock_rejection: null },
  { status: "approved", version: 4, ...ANA },
);
const refused = ticketWith(
  { stock_status: "rejected", stock_rejection: "approval_refused" },
  { status: "refused", version: 4, ...ANA, reason: "Peso não confere" },
);

describe("a manual ticket that waits for approval", () => {
  beforeEach(() => {
    resetNavigation();
    flag.approval = false;
  });

  it("goes to the stock only after the person confirms what they read", async () => {
    let current = waiting;
    const sent: unknown[] = [];
    serveTicket(() => current);
    server.use(
      http.post("/manual-tickets/{id}/approve", async ({ request, response }) => {
        sent.push(await request.json());
        current = approved;
        return response(200).json({ data: approved });
      }),
    );
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);

    expect(await screen.findByText(WAITING_TEXT)).toBeInTheDocument();
    expect(screen.queryByText(/Recusado pelo estoque/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Relançar no estoque" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: APPROVE_LABEL }));
    const dialog = await screen.findByRole("alertdialog", { name: "Aprovar o ticket manual M-12?" });
    for (const label of ["Produto", "Produtor", "Data", "Placas", "Descontos", "Peso final", "Safra"]) {
      expect(within(dialog).getByText(label)).toBeInTheDocument();
    }
    expect(sent).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: APPROVE_LABEL }));

    expect(await screen.findByText(/^Ana Souza, /)).toBeInTheDocument();
    expect(sent).toEqual([{ version: 3 }]);
    await waitFor(() => expect(document.getElementById(STATUS_HEADING_ID)).toHaveFocus());
    expect(screen.queryByRole("button", { name: APPROVE_LABEL })).not.toBeInTheDocument();
  });

  it("is refused only with a reason, and stays with it on the page", async () => {
    let current = waiting;
    const sent: unknown[] = [];
    serveTicket(() => current);
    server.use(
      http.post("/manual-tickets/{id}/refuse", async ({ request, response }) => {
        sent.push(await request.json());
        current = refused;
        return response(200).json({ data: refused });
      }),
    );
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: REFUSE_LABEL }));
    const dialog = await screen.findByRole("alertdialog", { name: "Recusar o ticket manual M-12?" });
    await userEvent.click(within(dialog).getByRole("button", { name: REFUSE_LABEL }));
    expect(await within(dialog).findByText("Informe o motivo.")).toBeInTheDocument();
    expect(sent).toEqual([]);
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo da recusa" }), "Peso não confere");
    await userEvent.click(within(dialog).getByRole("button", { name: REFUSE_LABEL }));

    expect(await screen.findByText("Peso não confere")).toBeInTheDocument();
    expect(sent).toEqual([{ version: 3, reason: "Peso não confere" }]);
    expect(screen.getByRole("button", { name: APPROVE_LABEL })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: REFUSE_LABEL })).not.toBeInTheDocument();
  });

  it("shows who decided first when two people decide at once", async () => {
    let current = waiting;
    serveTicket(() => current);
    server.use(
      http.post("/manual-tickets/{id}/approve", ({ response }) => {
        current = refused;
        return response(409).json(errorBody("conflict", "Este ticket mudou enquanto você lia. Confira de novo."));
      }),
    );
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: APPROVE_LABEL }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: APPROVE_LABEL }));

    expect(await within(dialog).findByText(/mudou enquanto você lia/)).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: APPROVE_LABEL })).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Fechar" }));
    expect(await screen.findByText(/^Ana Souza, /)).toBeInTheDocument();
  });

  it("says that an undone and corrected ticket still has to be relaunched before anyone can approve it", async () => {
    serveTicket(
      ticketWith({ stock_status: "reverted", stock_rejection: null }, { status: "waiting", version: 6, ...NOBODY }),
    );
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);

    expect(await screen.findByText(RELAUNCH_TO_APPROVE)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Relançar no estoque" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: APPROVE_LABEL })).not.toBeInTheDocument();
  });

  it("warns that relaunching an approved ticket with another harvest asks for a new approval", async () => {
    let current = ticketWith(
      { stock_status: "reverted", stock_rejection: null },
      { status: "approved", version: 6, ...ANA },
    );
    const bodies: unknown[] = [];
    serveRecords();
    serveTicket(() => current);
    server.use(
      http.post("/tickets/{id}/repost", async ({ request, response }) => {
        bodies.push(await request.json());
        current = waiting;
        return response(200).json({ data: waiting });
      }),
    );
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);

    expect(await screen.findByRole("button", { name: "Relançar no estoque" })).toBeInTheDocument();
    expect(screen.queryByText(RELAUNCH_TO_APPROVE)).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Relançar no estoque" }));
    const dialog = await screen.findByRole("dialog", { name: "Relançar o ticket M-12 no estoque?" });
    expect(within(dialog).queryByText(HARVEST_ASKS_APPROVAL)).not.toBeInTheDocument();
    await pick("Safra (opcional)", /Soja 2026\/27/);
    expect(await within(dialog).findByText(HARVEST_ASKS_APPROVAL)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Relançar no estoque" }));

    expect(await screen.findByText(WAITING_TEXT)).toBeInTheDocument();
    expect(bodies).toEqual([{ harvest_id: safra.id }]);
  });

  it.each([true, false])(
    "warns about another harvest on a ticket typed before the rule only while the approval is on (%s)",
    async (on) => {
      flag.approval = on;
      serveRecords();
      serveTicket(ticketWith({ stock_status: "reverted", stock_rejection: null }, undefined));
      renderPage(<TicketPage id={MANUAL_TICKET_ID} />);

      await userEvent.click(await screen.findByRole("button", { name: "Relançar no estoque" }));
      const dialog = await screen.findByRole("dialog", { name: "Relançar o ticket M-12 no estoque?" });
      expect(within(dialog).queryByText(HARVEST_ASKS_APPROVAL)).not.toBeInTheDocument();
      await pick("Safra (opcional)", /Soja 2026\/27/);

      expect(within(dialog).queryAllByText(HARVEST_ASKS_APPROVAL)).toHaveLength(on ? 1 : 0);
    },
  );

  it("warns as soon as the dialog opens when the chosen harvest was removed, because none is sent", async () => {
    serveRecords();
    serveTicket(
      ticketWith(
        { stock_status: "reverted", stock_rejection: null, harvest_id: "01960000-0000-7000-8000-0000000000ff", harvest_name: null },
        { status: "approved", version: 6, ...ANA },
      ),
    );
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Relançar no estoque" }));
    const dialog = await screen.findByRole("dialog", { name: "Relançar o ticket M-12 no estoque?" });

    expect(within(dialog).getByText(HARVEST_ASKS_APPROVAL)).toBeInTheDocument();
  });

  it("tells who cannot decide whom to ask", async () => {
    serveTicket(waiting);
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />, {
      membership: restrictedTo("ticket:read", "ticket:update", "manual_ticket:create"),
    });

    expect(await screen.findByText(ASK_APPROVER)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: APPROVE_LABEL })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: REFUSE_LABEL })).not.toBeInTheDocument();
  });
});
