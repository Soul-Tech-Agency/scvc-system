import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { HttpResponse } from "msw";

import { notify } from "@/lib/notify";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import { settledText } from "../lib/use-waited-ticket";
import { renderPage, serveTicket } from "../test/helpers";
import { aTicketDiscount, aTicketParticipant } from "../test/factories";
import { MANUAL_TICKET_ID, aManualTicket, joao, magno, pick, serveRecords } from "../test/manual";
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

  it("shows the number, the reason and the discounts of a posted ticket as values, and no avulsa", async () => {
    serveTicket(aManualTicket());
    renderPage(<TicketCorrectionPage id={MANUAL_TICKET_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Corrigir ticket M-12" })).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Código do ticket" })).not.toBeInTheDocument();
    expect(screen.getByText("O número é do sistema e não muda.")).toBeInTheDocument();
    expect(screen.getByText("Lançado em 15/12/2026: Pesado em outra balança")).toBeInTheDocument();
    expect(screen.getByText("Descontos")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Umidade" })).not.toBeInTheDocument();
    expect(screen.queryByText("Pesagem avulsa")).not.toBeInTheDocument();
  });

  it("keeps every value of an old ticket with all the fields, and sends only the one corrected", async () => {
    serveTicket(
      aManualTicket(
        {
          stock_status: "reverted",
          gross_weight_kg: 32_500,
          tare_weight_kg: 14_500,
          first_weighing_at: "2026-12-15T11:00:00Z",
          trailer_plates: ["DEF2G34", "HIJ3K45"],
          discounts: [
            aTicketDiscount({ external_id: "moisture", name: "Umidade", discount_percentage: "4", weight_kg: "720" }),
          ],
          participants: [
            aTicketParticipant({ name: null, external_id: null }),
            ...(["customer", "carrier", "driver", "grain_merchant"] as const).map((partner_type) =>
              aTicketParticipant({
                partner_type,
                name: null,
                external_id: null,
                partner_id: magno.id,
                partner_name: magno.name,
              }),
            ),
          ],
        },
        { reason: "other", reason_text: "Balança sem energia desde cedo" },
      ),
    );
    const bodies = capturePatch();
    renderPage(<TicketCorrectionPage id={MANUAL_TICKET_ID} />);

    await screen.findByRole("heading", { level: 1, name: "Corrigir ticket M-12" });
    expect(screen.getByText("Lançado em 15/12/2026: Outro")).toBeInTheDocument();
    for (const [role, name] of [
      [/^Produtor/, joao.name],
      [/^Cliente/, magno.name],
      [/^Transportadora/, magno.name],
      [/^Motorista/, magno.name],
      [/^Cerealista/, magno.name],
    ] as const) {
      await waitFor(() => expect(screen.getByRole("combobox", { name: role })).toHaveTextContent(name));
    }
    const document = screen.getByRole("textbox", { name: /Nº do documento de origem/ });
    expect(document).toHaveValue("8841");
    await userEvent.clear(document);
    await userEvent.type(document, "9001");
    await typeReason("Documento trocado");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));

    await waitFor(() => expect(bodies).toEqual([{ source_document: "9001", reason: "Documento trocado" }]));
  });

  it("corrects an old ticket without a plate, and one saved without a reason, asking for neither", async () => {
    serveTicket(
      aManualTicket(
        { stock_status: "reverted", tractor_plate: null },
        { reason: "other", reason_text: "Não informado" },
      ),
    );
    const bodies = capturePatch();
    renderPage(<TicketCorrectionPage id={MANUAL_TICKET_ID} />);

    await screen.findByRole("heading", { level: 1, name: "Corrigir ticket M-12" });
    expect(screen.getByText("Lançado em 15/12/2026: Não informado")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Placa do cavalo (opcional)" })).toHaveValue("");
    const document = screen.getByRole("textbox", { name: /Nº do documento de origem/ });
    await userEvent.clear(document);
    await userEvent.type(document, "9001");
    await typeReason("Documento trocado");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));

    await waitFor(() => expect(bodies).toEqual([{ source_document: "9001", reason: "Documento trocado" }]));
  });

  it("asks for the plate of a manual ticket that has one, and shows the API's refusal to take it off", async () => {
    serveTicket(aManualTicket());
    const bodies = capturePatch(() =>
      HttpResponse.json(errorBody("invalid", "Informe a placa do cavalo.", "tractor_plate"), { status: 422 }),
    );
    renderPage(<TicketCorrectionPage id={MANUAL_TICKET_ID} />);

    const plate = await screen.findByRole("textbox", { name: "Placa do cavalo" });
    expect(plate).toBeRequired();
    await userEvent.clear(plate);
    await typeReason("Placa digitada errada");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));

    expect(await screen.findByText("Informe a placa do cavalo.")).toBeInTheDocument();
    expect(plate).toBeInvalid();
    expect(bodies).toEqual([{ tractor_plate: null, reason: "Placa digitada errada" }]);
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

  it("relaunches after the correction and says the ticket waits for approval", async () => {
    serveTicket(aManualTicket({ stock_status: "reverted", stock_movement_id: null }));
    server.use(
      http.patch("/tickets/{id}", ({ response }) =>
        response(200).json({ data: aManualTicket({ stock_status: "reverted", stock_movement_id: null, corrected: true }) }),
      ),
    );
    const reposts: unknown[] = [];
    server.use(
      http.post("/tickets/{id}/repost", async ({ request, response }) => {
        reposts.push(await request.json());
        return response(200).json({
          data: aManualTicket({
            stock_status: "rejected",
            stock_rejection: "awaiting_approval",
            stock_movement_id: null,
          }),
        });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<TicketCorrectionPage id={MANUAL_TICKET_ID} />);

    await screen.findByRole("heading", { level: 1, name: "Corrigir ticket M-12" });
    await pick("Produtor", /Magno Antonio/);
    await typeReason("Produtor trocado");
    await userEvent.click(screen.getAllByRole("button", { name: "Salvar e relançar" })[1]);

    await waitFor(() =>
      expect(success).toHaveBeenCalledWith(`Ticket corrigido. ${settledText("esperando_aprovacao")}`),
    );
    expect(reposts).toEqual([{}]);
    expect(router.push).toHaveBeenCalledWith(`/balanca/tickets/${MANUAL_TICKET_ID}`);
  });

  it("corrects the discounts by percentage and shows the new final weight", async () => {
    serveTicket(
      aManualTicket({
        stock_status: "reverted",
        gross_weight_kg: 32_500,
        tare_weight_kg: 14_500,
        discounts: [
          aTicketDiscount({ external_id: "moisture", name: "Umidade", discount_percentage: "4", weight_kg: "720" }),
        ],
      }),
    );
    const bodies = capturePatch();
    renderPage(<TicketCorrectionPage id={MANUAL_TICKET_ID} />);

    const moisture = await screen.findByRole("textbox", { name: "Umidade" });
    expect(moisture).toHaveValue("4");
    await userEvent.clear(moisture);
    await userEvent.type(moisture, "2,5");
    await userEvent.type(screen.getByRole("textbox", { name: "Avariado" }), "1");
    expect(screen.getByText(/^Total dos descontos: 630\skg · Peso final 17\.370\skg$/)).toBeInTheDocument();
    expect(
      screen.getByText("Descontos: de Umidade 4% para Umidade 2,5%, Avariado 1%."),
    ).toBeInTheDocument();
    await typeReason("Desconto errado");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({ manual_discounts: { moisture: "2.5", damaged: "1" }, reason: "Desconto errado" });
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
