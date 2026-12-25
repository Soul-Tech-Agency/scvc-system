import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { resetNavigation, router } from "@/test/navigation";
import {
  ALREADY_SAVED,
  describeConfirmedRetries,
  describeRegisterRetries,
  finished,
  formAlert,
  hold,
  lose,
  open,
  press,
  serveRegister,
  type,
  type RegisterCase,
} from "@/test/register-retries";
import { restrictedTo } from "@/test/render";

import { manualTicketKeys, ticketKeys } from "../api/keys";
import { MANUAL_TICKET_ID, aManualTicket, reachReview, serveManual, serveRecords } from "../test/manual";
import { ManualTicketPage } from "./manual-ticket-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const ticket: RegisterCase = {
  path: "/manual-tickets",
  data: { data: aManualTicket() },
  page: <ManualTicketPage />,
  submit: "Registrar ticket",
  done: "Ticket manual M-12 registrado.",
  link: { name: "Ver tickets (abre em outra aba)", href: "/balanca/tickets" },
  detail: `/balanca/tickets/${MANUAL_TICKET_ID}`,
  cached: ticketKeys.detail(MANUAL_TICKET_ID),
  list: "/balanca/tickets",
  another: "Registrar e adicionar outro",
  steps: true,
  confirmation: { flag: "weight_confirmed", code: "weight_confirmation_required", button: "Confirmar e registrar" },
  refreshed: [ticketKeys.lists(), ticketKeys.counts(), manualTicketKeys.all],
  serve: () => {
    serveRecords();
    serveManual();
  },
  fill: () => reachReview(),
  edit: async () => {
    await press("Editar etapa Motivo e documento");
    await type("Nº do documento de origem (opcional)", "8841");
    await press("Voltar à conferência");
    await screen.findByRole("heading", { level: 2, name: "Conferir" });
  },
};

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  setActiveCompanyId("c1");
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-12-15T15:00:00Z"));
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describeRegisterRetries([ticket]);
describeConfirmedRetries(ticket);

describe("a manual ticket sent again", () => {
  it("offers no list to who can't see the tickets, and clears the form", async () => {
    ticket.serve();
    const world = serveRegister(ticket.path, ticket.data);
    open(ticket.page, restrictedTo("manual_ticket:create", "product:read", "partner:read", "harvest:read"));
    await ticket.fill();
    world.resent = true;
    await press(ticket.submit);
    await waitFor(() => expect(formAlert()).toHaveTextContent(ALREADY_SAVED));
    expect(screen.queryByRole("link", { name: /^Ver tickets/ })).not.toBeInTheDocument();

    world.resent = false;
    await press("Registrar como novo");
    expect((await screen.findAllByText(new RegExp(`^${ticket.done} Formulário limpo\\.`))).length).toBeGreaterThan(0);
    expect(router.push).not.toHaveBeenCalled();
  });

  it("doesn't ask again for a heavy weight that was confirmed when the answer was lost", async () => {
    ticket.serve();
    const world = serveRegister(ticket.path, ticket.data);
    open(ticket.page);
    await reachReview({ gross: "62300" });
    world.answers = false;
    await press(ticket.submit);
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar e registrar" }));
    await waitFor(() => expect(formAlert()).toHaveFocus());
    world.answers = true;
    await press(ticket.submit);
    await finished(ticket);
    expect(world.sent[1]).toEqual(world.sent[0]);
    expect(world.saved.size).toBe(1);
  });

  it("tells the refusal in a toast when the form was left before the confirmation was asked", async () => {
    ticket.serve();
    const world = serveRegister(ticket.path, ticket.data, ticket.confirmation);
    world.needsConfirmation = true;
    const error = vi.spyOn(notify, "error");
    const release = hold(world);
    const view = open(ticket.page);
    await ticket.fill();
    await press(ticket.submit);
    await waitFor(() => expect(world.sent).toHaveLength(1));
    view.unmount();
    release();
    await waitFor(() => expect(error).toHaveBeenCalledWith("Confirme para registrar."));
    expect(world.saved.size).toBe(0);
  });

  it("offers the ticket already saved when another was asked", async () => {
    ticket.serve();
    const world = serveRegister(ticket.path, ticket.data);
    const info = vi.spyOn(notify, "info");
    open(ticket.page);
    await ticket.fill();
    await lose(world, ticket.another ?? "");
    await press(ticket.another ?? "");
    await waitFor(() =>
      expect(info).toHaveBeenCalledWith(`${ALREADY_SAVED} Formulário limpo.`, {
        action: { label: "Ver ticket", onClick: expect.any(Function) },
      }),
    );
  });
});
