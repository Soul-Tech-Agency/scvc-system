import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { resetNavigation } from "@/test/navigation";

import { aTicketParticipant } from "../test/factories";
import { renderPage, serveTicket } from "../test/helpers";
import { MANUAL_TICKET_ID, aManualTicket } from "../test/manual";
import { TicketPage } from "./ticket-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

describe("TicketPage of a manual ticket", () => {
  beforeEach(() => resetNavigation());

  it("shows who typed it, the Manual mark, and the Lançamento manual section", async () => {
    serveTicket(aManualTicket({}, { reason: "other", reason_text: "Balança sem energia desde cedo" }));
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Ticket M-12" })).toBeInTheDocument();
    expect(screen.getByText(/Lançado manualmente por Lauro Tavares em 15\/12\/2026/)).toBeInTheDocument();
    expect(screen.getAllByText("Manual").length).toBeGreaterThan(0);
    const section = screen.getByRole("region", { name: "Lançamento manual" });
    expect(within(section).getByText("Outro: Balança sem energia desde cedo")).toBeInTheDocument();
    expect(within(section).getByText("8841")).toBeInTheDocument();
  });

  it("names Ex-membro when the author left, and leaves out every scale block", async () => {
    serveTicket(aManualTicket({}, { created_by_name: null, source_document: null }));
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);

    await screen.findByRole("heading", { level: 1, name: "Ticket M-12" });
    expect(screen.getByText(/Lançado manualmente por Ex-membro/)).toBeInTheDocument();
    const facts = screen.getByRole("region", { name: "O ticket" });
    expect(within(facts).getByText("Número")).toBeInTheDocument();
    expect(within(facts).queryByText("Balança")).not.toBeInTheDocument();
    expect(within(facts).queryByText("ID na balança")).not.toBeInTheDocument();
    expect(within(facts).queryByText("Pesagem avulsa")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Vincular|Trocar vínculo/ })).not.toBeInTheDocument();
    expect(screen.queryByText("Na balança")).not.toBeInTheDocument();
  });

  it("names the company's own stock and the registry names", async () => {
    serveTicket(
      aManualTicket({
        participants: [aTicketParticipant({ name: null, external_id: null, partner_id: null, partner_name: null, own_stock: true })],
      }),
    );
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);
    const section = await screen.findByRole("region", { name: "Produto e participantes" });
    expect(within(section).getByText("Estoque da companhia")).toBeInTheDocument();
    expect(within(section).getByRole("link", { name: "Soja" })).toHaveAttribute("href", expect.stringContaining("/estoque/produtos/"));
  });

  it("explains a zero final weight and the manual refusals with Corrigir ticket", async () => {
    serveTicket(aManualTicket({ stock_status: "rejected", stock_rejection: "owner_not_found" }));
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);
    expect(
      await screen.findByText("O produtor do ticket não existe mais no sistema. Corrija o ticket, escolha outro produtor e relance."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Corrigir ticket" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Relançar no estoque" })).toBeInTheDocument();
  });

  it.each([
    ["awaiting_approval", /^Este ticket manual espera a aprovação de um responsável\./],
    ["approval_refused", /^Um responsável recusou este ticket manual\./],
  ])("explains a ticket the next version left %s, with no way to relaunch it", async (stock_rejection, text) => {
    serveTicket(aManualTicket({ stock_status: "rejected", stock_rejection }));
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);
    expect(await screen.findByText(text)).toHaveTextContent("Por enquanto, ele não pode ser aprovado nem relançado.");
    expect(screen.queryByRole("button", { name: "Relançar no estoque" })).not.toBeInTheDocument();
  });

  it("says a skipped manual ticket has a final weight of 0", async () => {
    serveTicket(aManualTicket({ stock_status: "skipped", net_weight_kg: 0, final_weight_kg: "0", stock_weight_kg: null }));
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);
    expect(
      await screen.findByText("O peso final é 0 kg, então não há o que lançar. Se os pesos estão errados, corrija o ticket."),
    ).toBeInTheDocument();
  });

  it("offers no avulsa action and removes with the manual wording", async () => {
    serveTicket(aManualTicket({ stock_status: "reverted" }));
    renderPage(<TicketPage id={MANUAL_TICKET_ID} />);
    await screen.findByRole("heading", { level: 1, name: "Ticket M-12" });
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    expect(screen.queryByRole("menuitem", { name: "Marcar como avulsa" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("menuitem", { name: "Remover" }));
    expect(
      await screen.findByText(
        "Ele sai da lista de tickets e nunca entra no estoque. O número M-12 não será usado de novo. Esta ação não pode ser desfeita.",
      ),
    ).toBeInTheDocument();
  });
});
