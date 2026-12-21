import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Ticket } from "../api/tickets";
import { TICKET_ID, aScaleRemoval, aTicket, aTicketParticipant } from "../test/factories";
import { renderPage, serveTicket } from "../test/helpers";
import { NEW_ID, REDO_ID, aB3Ticket, aScaleChange, aScaleRedo, b3Http } from "../test/scale-b3";
import { TicketPage } from "./ticket-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 8_000 });

function show(ticket: Ticket, options: Parameters<typeof renderPage>[1] = {}) {
  serveTicket(ticket);
  return renderPage(<TicketPage id={TICKET_ID} />, options);
}

async function section(name: string) {
  const heading = await screen.findByRole("heading", { level: 2, name });
  const element = heading.closest("section");
  if (!(element instanceof HTMLElement)) throw new Error(`No section ${name}`);
  return element;
}

beforeEach(() => {
  resetNavigation();
  vi.restoreAllMocks();
});

describe("TicketPage, Transporte", () => {
  it("shows the driver with the scale code, the plates and the carrier, and moves them out of the other sections", async () => {
    show(
      aTicket({
        participants: [
          aTicketParticipant(),
          aTicketParticipant({ alias_id: "d1", partner_type: "driver", name: "Motorista Exemplo", external_id: "41", partner_id: null, partner_name: null }),
          aTicketParticipant({ alias_id: "c1", partner_type: "carrier", name: "Transportes Alfa", external_id: "7" }),
        ],
      }),
    );

    const transport = await section("Transporte");
    expect(transport).toHaveTextContent("Motorista Exemplo");
    expect(transport).toHaveTextContent("código na balança 41");
    expect(within(transport).getByText("Sem vínculo")).toBeInTheDocument();
    expect(within(transport).getByRole("button", { name: "Vincular: Motorista" })).toBeInTheDocument();
    expect(transport).toHaveTextContent("ABC1D23");
    expect(transport).toHaveTextContent("DEF2G34, HIJ3K45");
    expect(within(transport).getByRole("link", { name: "Transportes Alfa" })).toBeInTheDocument();
    expect(within(transport).getByRole("button", { name: "Trocar vínculo: Transportadora" })).toBeInTheDocument();
    expect(await section("O ticket")).not.toHaveTextContent("Placa do cavalo");
    expect(await section("Produto e participantes")).not.toHaveTextContent("Motorista");
  });

  it("says what the scale did not send and hides the carrier row without a carrier", async () => {
    show(aTicket({ tractor_plate: null, trailer_plates: [] }));

    const transport = await section("Transporte");
    expect(within(transport).getAllByText("Não informado pela balança")).toHaveLength(3);
    expect(transport).not.toHaveTextContent("Transportadora");
  });
});

describe("TicketPage, Histórico", () => {
  it("lists the changes field by field, newest first, with the origin of each", async () => {
    show(
      aB3Ticket({
        corrected: true,
        corrections: [
          {
            corrected_at: "2026-12-01T13:00:00Z",
            fields: ["gross_weight_kg"],
            reason: "Peso digitado errado",
            user_id: "u1",
            user_name: "Ana Souza",
            source: "user",
            changes: [{ field: "gross_weight_kg", before: "34300", after: "34200" }],
          },
          {
            corrected_at: "2026-12-02T13:00:00Z",
            fields: ["participants.driver"],
            reason: "Transporte completado pela balança",
            user_id: null,
            user_name: null,
            source: "scale_transport",
            changes: [{ field: "participants.driver", before: null, after: { alias_id: "d", external_id: "41", name: "Motorista Exemplo" } }],
          },
        ],
      }),
    );

    const history = await section("Histórico (2)");
    const list = within(history).getByRole("list", { name: "Histórico do ticket, da mais recente para a mais antiga" });
    const items = within(list).getAllByRole("listitem").filter((item) => item.parentElement === list);
    expect(items[0]).toHaveTextContent("Transporte completado pela balança em 02/12/2026 10:00");
    expect(within(items[0] as HTMLElement).getByText("Motorista: de vazio para Motorista Exemplo")).toBeInTheDocument();
    expect(items[1]).toHaveTextContent("Corrigido por Ana Souza em 01/12/2026 10:00");
    expect(items[1]).toHaveTextContent("Motivo: Peso digitado errado");
    expect(screen.getByRole("link", { name: "Ver correções" })).toHaveAttribute("href", "#historico");
    expect(await section("Transporte")).toHaveTextContent("Completado pela balança em 02/12/2026 10:00.");
  });

  it("shows ten entries and then ten more", async () => {
    const corrections = Array.from({ length: 12 }, (_, index) => ({
      corrected_at: `2026-12-${String(index + 1).padStart(2, "0")}T13:00:00Z`,
      fields: ["scale_code"],
      reason: `Motivo ${index + 1}`,
      user_id: "u1",
      user_name: "Ana Souza",
      source: "user" as const,
      changes: [{ field: "scale_code", before: "1", after: "2" }],
    }));
    show(aB3Ticket({ corrected: true, corrections }));

    const history = await section("Histórico (12)");
    expect(within(history).getAllByText(/^Corrigido por Ana Souza/)).toHaveLength(10);
    await userEvent.click(within(history).getByRole("button", { name: "Mostrar mais antigas" }));
    expect(within(history).getAllByText(/^Corrigido por Ana Souza/)).toHaveLength(12);
    expect(within(history).queryByRole("button", { name: "Mostrar mais antigas" })).not.toBeInTheDocument();
  });

  it("is absent on a ticket with no history", async () => {
    show(aTicket());
    await screen.findByRole("heading", { level: 1, name: "Ticket 48213" });
    expect(screen.queryByRole("heading", { level: 2, name: /Histórico/ })).not.toBeInTheDocument();
  });
});

describe("TicketPage, the scale's change and the redo", () => {
  it("marks a change in review in the header", async () => {
    show(aB3Ticket({ scale_change: aScaleChange() }));
    await screen.findByRole("heading", { level: 1, name: "Ticket 48213" });
    expect(screen.getAllByText("Alteração para revisar").length).toBeGreaterThan(0);
  });

  it("on the new ticket, links to the old one and offers to confirm or reject a suggestion", async () => {
    show(
      aB3Ticket({
        scale_redos: [aScaleRedo({ role: "new", other_ticket_id: NEW_ID, other_scale_code: "48200", difference_kg: "-340" })],
      }),
    );
    const rejected: string[] = [];
    server.use(
      b3Http.post("/scale-redos/{id}/reject", ({ params, response }) => {
        rejected.push(params.id);
        return response(200).json({ data: aTicket({ id: NEW_ID }) });
      }),
    );
    const success = vi.spyOn(notify, "success");

    expect(
      await screen.findByText(/este ticket pode ser a nova pesagem do ticket/),
    ).toHaveTextContent("Possível substituto: este ticket pode ser a nova pesagem do ticket 48200, excluído na balança. Confirmar?");
    expect(screen.getByRole("link", { name: "48200" })).toHaveAttribute("href", `/balanca/tickets/${NEW_ID}`);
    await userEvent.click(screen.getByRole("button", { name: "Não é este: ticket 48200" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Pronto. O ticket 48200 não será ligado a este."));
    expect(rejected).toEqual([REDO_ID]);
  });

  it("on the old ticket, lists several candidates and opens the reason to choose", async () => {
    show(
      aB3Ticket({
        scale_removal: aScaleRemoval({ status: "excluded", outcome: "not_in_stock", reasons: [] }),
        scale_redo_candidates: [
          { ticket_id: NEW_ID, scale_code: "48214", difference_kg: "120" },
          { ticket_id: "01960000-0000-7000-8000-000000000e03", scale_code: "48215", difference_kg: "0" },
        ],
      }),
    );

    expect(await screen.findByText(/Possíveis substitutos:/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "48215" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Escolher" }));
    const dialog = await screen.findByRole("dialog", { name: "Motivo da exclusão" });
    expect(within(dialog).getByLabelText("Novo ticket (opcional)")).toBeInTheDocument();
  });

  it("hides the redo buttons without ticket:update", async () => {
    show(aB3Ticket({ scale_removal: aScaleRemoval(), scale_redos: [aScaleRedo()] }), {
      membership: restrictedTo("ticket:read"),
    });
    expect(await screen.findByText(/Possível substituto: ticket/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Não é este|Confirmar:/ })).not.toBeInTheDocument();
  });

  it("undoes a confirmed pair from the reason dialog", async () => {
    show(
      aB3Ticket({
        scale_removal: aScaleRemoval({ reason: "wrong_weight_redone", reason_set_at: "2026-12-03T14:00:00Z", reason_set_by: { kind: "user", user_id: "u1", name: "Ana Souza" } }),
        scale_redos: [aScaleRedo({ status: "confirmed", confirmed_by: { kind: "user", user_id: "u1", name: "Ana Souza" } })],
      }),
    );
    server.use(b3Http.post("/scale-redos/{id}/reject", ({ response }) => response(200).json({ data: aTicket() })));
    const success = vi.spyOn(notify, "success");

    await userEvent.click(await screen.findByRole("button", { name: "Alterar motivo: ticket 48213" }));
    const dialog = await screen.findByRole("dialog", { name: "Motivo da exclusão" });
    expect(within(dialog).getByText("Ligado ao ticket 48214.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Desfazer ligação" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Ligação desfeita."));
    expect(within(dialog).queryByText("Ligado ao ticket 48214.")).not.toBeInTheDocument();
  });

  it("on the new ticket, says when the old one was deleted at the scale", async () => {
    show(
      aB3Ticket({
        scale_redos: [
          aScaleRedo({ role: "new", status: "confirmed", other_scale_code: "4", other_removed_at: "2026-12-03T13:47:00Z" }),
        ],
      }),
    );
    const notice = await screen.findByText(
      (_, element) => element?.tagName === "P" && /^Substitui o ticket 4 \(/.test(element.textContent ?? ""),
    );
    expect(notice).toHaveTextContent(/^Substitui o ticket 4 \(excluído na balança em 03\/12\/2026 10:47\)\. Diferença no peso final: \+120\skg\.$/);
    expect(within(notice).getByRole("link", { name: "4" })).toBeInTheDocument();
  });

  it("does not call a transport fill-in a correction in the header", async () => {
    show(
      aB3Ticket({
        corrected: true,
        corrections: [
          { corrected_at: "2026-12-01T13:00:00Z", fields: ["scale_code"], reason: "x", user_id: "u1", user_name: "Ana Souza", source: "user", changes: [] },
          { corrected_at: "2026-12-02T13:00:00Z", fields: ["participants.driver"], reason: "Transporte completado pela balança", user_id: null, user_name: null, source: "scale_transport", changes: [] },
        ],
      }),
    );
    expect(await screen.findByText(/Corrigido em 01\/12\/2026 10:00 por Ana Souza\./)).toBeInTheDocument();
    expect(screen.queryByText(/Corrigido pela balança em/)).not.toBeInTheDocument();
  });
});
