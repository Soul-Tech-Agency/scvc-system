import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { resetNavigation } from "@/test/navigation";

import { aScale, aScaleRemoval, aTicket, aTicketParticipant } from "../test/factories";
import { lastQuery, renderPage, serveScales, serveTickets } from "../test/helpers";
import { aB3Ticket, aScaleChange, aScaleRedo } from "../test/scale-b3";
import { TicketsPage } from "./tickets-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 8_000 });

describe("TicketsPage, what the scale did", () => {
  beforeEach(() => resetNavigation());

  it("marks the tickets, shows the driver under the plate, and filters by Na balança", async () => {
    serveScales([aScale()]);
    const served = serveTickets(() => [
      aTicket({
        participants: [
          aTicketParticipant(),
          aTicketParticipant({ alias_id: "d1", partner_type: "driver", name: "Motorista Exemplo", external_id: "41" }),
        ],
        scale_removal: aScaleRemoval(),
      }),
    ]);
    renderPage(<TicketsPage />, { searchParams: "?balanca_status=sem-motivo" });

    const table = await screen.findByRole("table");
    const row = (await within(table).findByRole("link", { name: "48213" })).closest("tr");
    if (!row) throw new Error("No row");
    expect(within(row).getByText("Excluído na balança")).toBeInTheDocument();
    expect(within(row).getByText("para revisar")).toBeInTheDocument();
    expect(within(row).getByText("Motivo pendente")).toBeInTheDocument();
    expect(within(row).getByTitle("Motorista Exemplo")).toHaveTextContent("Motorista Exemplo");
    expect(lastQuery(served).get("scale_review")).toBe("reason_pending");

    await userEvent.click(within(row).getByRole("button", { name: "Ações do ticket 48213" }));
    expect(await screen.findByRole("menuitem", { name: "Informar motivo da exclusão" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Desfazer lançamento" })).not.toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Corrigir" })).not.toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: /Marcar como avulsa/ })).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("menuitem", { name: /Marcar como avulsa/ })).toHaveTextContent(
      "Decida a exclusão na balança antes de alterar o ticket.",
    );
  });

  it("marks a change in review and the confirmed redo pairs that the list carries", async () => {
    serveScales([aScale()]);
    serveTickets(() => [
      aB3Ticket({
        scale_change: aScaleChange(),
        scale_redos: [
          aScaleRedo({ status: "confirmed", role: "new", other_scale_code: "48100" }),
          aScaleRedo({ id: "p2", status: "suggested", other_scale_code: "48300" }),
        ],
      }),
    ]);
    renderPage(<TicketsPage />);

    const table = await screen.findByRole("table");
    const row = (await within(table).findByRole("link", { name: "48213" })).closest("tr");
    if (!row) throw new Error("No row");
    expect(within(row).getByText("Alteração para revisar")).toBeInTheDocument();
    expect(within(row).getByText("Substitui 48100")).toBeInTheDocument();
    expect(within(row).queryByText(/48300/)).not.toBeInTheDocument();
  });

  it("sends each Na balança choice as its API filter", async () => {
    serveScales([aScale()]);
    const cases: [string, string, string][] = [
      ["excluidos", "removed_at_scale", "true"],
      ["revisar", "scale_review", "removal"],
      ["mantidos", "scale_kept", "true"],
    ];
    for (const [value, key, expected] of cases) {
      const served = serveTickets(() => []);
      const { unmount } = renderPage(<TicketsPage />, { searchParams: `?balanca_status=${value}` });
      await waitFor(() => expect(lastQuery(served).get(key)).toBe(expected));
      unmount();
    }
  });
});
