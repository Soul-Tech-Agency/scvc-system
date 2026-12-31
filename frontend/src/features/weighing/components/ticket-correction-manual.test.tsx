import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { HttpResponse } from "msw";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import { renderPage, serveTicket } from "../test/helpers";
import { MANUAL_TICKET_ID, aManualTicket, pick, serveRecords } from "../test/manual";
import { TicketCorrectionPage } from "./ticket-correction-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function capturePatch(
  answer: (body: Record<string, unknown>) => Response | null = () => null,
) {
  const bodies: Record<string, unknown>[] = [];
  server.use(
    http.patch("/tickets/{id}", async ({ request, response }) => {
      const body = (await request.json()) as Record<string, unknown>;
      bodies.push(body);
      const custom = answer(body);
      if (custom) return custom;
      return response(200).json({ data: aManualTicket({ corrected: true }) });
    }),
  );
  return bodies;
}

async function typeReason(text: string) {
  await userEvent.type(screen.getByRole("textbox", { name: "Motivo da correção" }), text);
}

describe("TicketCorrectionPage of a manual ticket", () => {
  beforeEach(() => {
    resetNavigation();
    serveRecords();
  });

  it("shows the number and the reason as values, and has no discounts or avulsa", async () => {
    serveTicket(aManualTicket());
    renderPage(<TicketCorrectionPage id={MANUAL_TICKET_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Corrigir ticket M-12" })).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Código do ticket" })).not.toBeInTheDocument();
    expect(screen.getByText("O número é do sistema e não muda.")).toBeInTheDocument();
    expect(screen.getByText("Lançado em 15/12/2026: Pesado em outra balança")).toBeInTheDocument();
    expect(screen.queryByText("Descontos")).not.toBeInTheDocument();
    expect(screen.queryByText("Pesagem avulsa")).not.toBeInTheDocument();
  });

  it("sends registry ids and the document, never alias ids", async () => {
    serveTicket(aManualTicket({ stock_status: "reverted" }));
    const bodies = capturePatch();
    renderPage(<TicketCorrectionPage id={MANUAL_TICKET_ID} />);

    await screen.findByRole("heading", { level: 1, name: "Corrigir ticket M-12" });
    await pick("Produtor", /Magno Antonio/);
    const document = screen.getByRole("textbox", { name: /Nº do documento de origem/ });
    await userEvent.clear(document);
    await userEvent.type(document, "9001");
    expect(await screen.findByText("Produtor: de João da Silva para Magno Antonio.")).toBeInTheDocument();
    await typeReason("Produtor trocado");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/balanca/tickets/${MANUAL_TICKET_ID}`));
    expect(bodies).toEqual([
      {
        partners: { producer: "01960000-0000-7000-8000-000000000a92" },
        own_stock: false,
        source_document: "9001",
        reason: "Produtor trocado",
      },
    ]);
  });

  it("corrects a ticket the next version left waiting for approval, without relaunching it", async () => {
    serveTicket(aManualTicket({ stock_status: "rejected", stock_rejection: "awaiting_approval" }));
    renderPage(<TicketCorrectionPage id={MANUAL_TICKET_ID} />);

    expect(await screen.findByText(/^Este ticket manual espera a aprovação de um responsável\./)).toBeInTheDocument();
    expect(screen.queryByText(/relance o ticket/)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Salvar correção" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /relançar/i })).not.toBeInTheDocument();
  });

  it("refuses a source document above 60 characters", async () => {
    serveTicket(aManualTicket({ stock_status: "reverted" }));
    const bodies = capturePatch();
    renderPage(<TicketCorrectionPage id={MANUAL_TICKET_ID} />);

    await screen.findByRole("heading", { level: 1, name: "Corrigir ticket M-12" });
    const document = screen.getByRole("textbox", { name: /Nº do documento de origem/ });
    await userEvent.clear(document);
    await userEvent.type(document, "1".repeat(61));
    await typeReason("Documento trocado");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));

    expect(await screen.findByText("Use no máximo 60 caracteres.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("confirms a changed gross weight from 60.000 kg and refuses above 100.000 kg", async () => {
    serveTicket(aManualTicket({ stock_status: "reverted" }));
    const bodies = capturePatch();
    renderPage(<TicketCorrectionPage id={MANUAL_TICKET_ID} />);

    await screen.findByRole("heading", { level: 1, name: "Corrigir ticket M-12" });
    const gross = screen.getByRole("textbox", { name: "Peso bruto" });
    await userEvent.clear(gross);
    await userEvent.type(gross, "100001");
    await typeReason("Peso digitado errado");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));
    expect(await screen.findByText("O peso bruto não pode passar de 100.000 kg.")).toBeInTheDocument();
    expect(bodies).toHaveLength(0);

    await userEvent.clear(gross);
    await userEvent.type(gross, "62300");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));
    const dialog = await screen.findByRole("alertdialog", { name: /Confirmar o peso bruto de 62\.300\skg\?/ });
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar e salvar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(bodies[0]).toMatchObject({ gross_weight_kg: 62300, weight_confirmed: true });
  });

  it("never asks for the weight when it did not change, and opens the dialog if the API asks", async () => {
    serveTicket(aManualTicket({ stock_status: "reverted" }));
    const bodies = capturePatch((body) =>
      body.weight_confirmed === true || body.gross_weight_kg === undefined
        ? null
        : HttpResponse.json(
            errorBody("weight_confirmation_required", "Confirme o peso bruto: é de 60.000 kg ou mais.", "gross_weight_kg"),
            { status: 422 },
          ),
    );
    renderPage(<TicketCorrectionPage id={MANUAL_TICKET_ID} />);
    await screen.findByRole("heading", { level: 1, name: "Corrigir ticket M-12" });
    const gross = screen.getByRole("textbox", { name: "Peso bruto" });
    await userEvent.clear(gross);
    await userEvent.type(gross, "40000");
    await typeReason("Peso digitado errado");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar e salvar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(bodies.map((body) => body.weight_confirmed)).toEqual([undefined, true]);
  });

  it("limits the trailer plates to 5", async () => {
    serveTicket(aManualTicket({ trailer_plates: ["A1", "A2", "A3", "A4", "A5"] }));
    renderPage(<TicketCorrectionPage id={MANUAL_TICKET_ID} />);
    await screen.findByRole("heading", { level: 1, name: "Corrigir ticket M-12" });
    expect(screen.getByRole("button", { name: "Adicionar placa da carreta" })).toBeDisabled();
    expect(screen.getByText("No máximo 5 placas da carreta.")).toBeInTheDocument();
  });
});
