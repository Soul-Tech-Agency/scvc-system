import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Ticket } from "../api/tickets";
import { TICKET_ID, aProductAlias, aTicket } from "../test/factories";
import { renderPage, serveProductAliases, serveTicket } from "../test/helpers";
import { TicketCorrectionPage } from "./ticket-correction-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function capturePatch(answer: (ticket: Ticket) => Ticket = (ticket) => ticket) {
  const bodies: unknown[] = [];
  server.use(
    http.patch("/tickets/{id}", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(200).json({ data: answer(aTicket({ corrected: true })) });
    }),
  );
  return bodies;
}

async function typeReason(text: string) {
  await userEvent.type(screen.getByRole("textbox", { name: "Motivo da correção" }), text);
}

describe("TicketCorrectionPage", () => {
  beforeEach(() => resetNavigation());

  it("locks what moves the stock in a posted ticket and sends only the plate that changed", async () => {
    serveTicket(aTicket());
    const bodies = capturePatch();
    renderPage(<TicketCorrectionPage id={TICKET_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Corrigir ticket 48213" })).toBeInTheDocument();
    expect(screen.getByText("Este ticket está no estoque")).toBeInTheDocument();
    expect(screen.getByText("Bloqueado enquanto o ticket está no estoque: Sentido.")).toBeInTheDocument();
    expect(screen.getByText("Bloqueado enquanto o ticket está no estoque: Peso bruto, Tara, 2ª pesagem.")).toBeInTheDocument();
    expect(screen.getByText("Bloqueado enquanto o ticket está no estoque: Produto, Produtor, Cliente.")).toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "Entrada" })).not.toBeInTheDocument();
    expect(screen.getAllByText(", bloqueado: desfaça o lançamento para corrigir").length).toBeGreaterThan(0);
    expect(screen.getByText("Nada foi alterado ainda. Mude o que está errado acima.")).toBeInTheDocument();

    const plate = screen.getByRole("textbox", { name: "Placa do cavalo (opcional)" });
    await userEvent.clear(plate);
    await userEvent.type(plate, "abc-1d24");
    expect(plate).toHaveValue("ABC1D24");
    expect(await screen.findByText("Placa do cavalo: de ABC1D23 para ABC1D24.")).toBeInTheDocument();

    await typeReason("Placa digitada errada");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/balanca/tickets/${TICKET_ID}`));
    expect(bodies).toEqual([{ tractor_plate: "ABC1D24", reason: "Placa digitada errada" }]);
  });

  it("does not send a correction that changes nothing", async () => {
    serveTicket(aTicket());
    const bodies = capturePatch();
    renderPage(<TicketCorrectionPage id={TICKET_ID} />);

    await screen.findByRole("heading", { level: 1, name: "Corrigir ticket 48213" });
    await typeReason("Sem mudança");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));

    expect(
      await screen.findByText("Você não mudou nenhum campo. Altere o que está errado e informe o motivo."),
    ).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Código do ticket" })).toHaveFocus());
    expect(bodies).toEqual([]);
  });

  it("asks for a reason of at least 3 characters", async () => {
    serveTicket(aTicket());
    renderPage(<TicketCorrectionPage id={TICKET_ID} />);

    const code = await screen.findByRole("textbox", { name: "Código do ticket" });
    await userEvent.type(code, "9");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));
    expect(await screen.findByText("Informe o motivo da correção.")).toBeInTheDocument();
    await typeReason("ab");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));
    expect(await screen.findByText("Use pelo menos 3 caracteres.")).toBeInTheDocument();
  });

  it("frees the stock fields of a reverted ticket, checks the weights, and saves and relaunches", async () => {
    serveTicket(aTicket({ stock_status: "reverted", stock_movement_id: null }));
    const bodies = capturePatch((ticket) => ({ ...ticket, stock_status: "reverted" }));
    const reposts: unknown[] = [];
    server.use(
      http.post("/tickets/{id}/repost", async ({ request, response }) => {
        reposts.push(await request.json());
        return response(200).json({ data: aTicket({ stock_status: "requested" }) });
      }),
    );
    renderPage(<TicketCorrectionPage id={TICKET_ID} />);

    expect(
      await screen.findByText("O lançamento foi desfeito. Corrija o que estiver errado e relance o ticket."),
    ).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Entrada" })).toBeChecked();
    const gross = screen.getByRole("textbox", { name: "Peso bruto" });
    await userEvent.clear(gross);
    await userEvent.type(gross, "14000");
    await typeReason("Peso errado");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));
    expect(await screen.findByText("O peso bruto não pode ser menor que a tara.")).toBeInTheDocument();

    await userEvent.clear(gross);
    await userEvent.type(gross, "32800");
    expect(await screen.findByText("Peso bruto: de 32.500 kg para 32.800 kg.")).toBeInTheDocument();
    expect(screen.getByText(/Peso líquido 18\.300 kg \(305,00 sc\) · Peso final 17\.760 kg \(296,00 sc\)/)).toBeInTheDocument();

    await userEvent.click(screen.getAllByRole("button", { name: "Salvar e relançar" })[1]);
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/balanca/tickets/${TICKET_ID}`));
    expect(bodies).toEqual([{ gross_weight_kg: 32_800, reason: "Peso errado" }]);
    expect(reposts).toEqual([{}]);
  });

  it("asks to confirm 60.000 kg or more on a scale ticket and refuses above 100.000 kg", async () => {
    serveTicket(aTicket({ stock_status: "reverted", stock_movement_id: null }));
    const bodies = capturePatch();
    renderPage(<TicketCorrectionPage id={TICKET_ID} />);

    const gross = await screen.findByRole("textbox", { name: "Peso bruto" });
    await userEvent.clear(gross);
    await userEvent.type(gross, "100001");
    await typeReason("Conferido no papel");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));
    expect(await screen.findByText("O peso bruto não pode passar de 100.000 kg.")).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();

    await userEvent.clear(gross);
    await userEvent.type(gross, "100000");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));
    const dialog = await screen.findByRole("alertdialog", { name: /Confirmar o peso bruto de 100\.000\skg\?/ });
    expect(dialog).toHaveTextContent("O limite é 100.000 kg.");
    expect(bodies).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar e salvar" }));

    await waitFor(() =>
      expect(bodies).toEqual([{ gross_weight_kg: 100_000, reason: "Conferido no papel", weight_confirmed: true }]),
    );
  });

  it("corrects the plate of a scale ticket already above 100.000 kg", async () => {
    serveTicket(aTicket({ stock_status: "reverted", stock_movement_id: null, gross_weight_kg: 120_000 }));
    const bodies = capturePatch();
    renderPage(<TicketCorrectionPage id={TICKET_ID} />);

    const plate = await screen.findByRole("textbox", { name: "Placa do cavalo (opcional)" });
    await userEvent.clear(plate);
    await userEvent.type(plate, "abc-1d24");
    await typeReason("Placa digitada errada");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));

    await waitFor(() => expect(bodies).toEqual([{ tractor_plate: "ABC1D24", reason: "Placa digitada errada" }]));
  });

  it("rejects discounts above the net weight", async () => {
    serveTicket(aTicket({ stock_status: "skipped" }));
    renderPage(<TicketCorrectionPage id={TICKET_ID} />);

    const weight = await screen.findByRole("textbox", { name: "Peso descontado" });
    await userEvent.clear(weight);
    await userEvent.type(weight, "20000");
    await typeReason("Desconto");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));

    expect(
      await screen.findByText("Os descontos somam 20.000 kg e passam do peso líquido (18.000 kg). Confira os pesos."),
    ).toBeInTheDocument();
  });

  it("changes the product with the scale's codes", async () => {
    serveTicket(aTicket({ stock_status: "awaiting_links" }));
    const served = serveProductAliases([
      aProductAlias({ id: "pa1", name: "SOJA", external_id: "1", product_id: "p9", product_name: "Soja", product_category: "grain" }),
    ]);
    const bodies = capturePatch();
    renderPage(<TicketCorrectionPage id={TICKET_ID} />);

    const product = await screen.findByRole("combobox", { name: "Produto" });
    expect(product).toHaveTextContent("MILHO EM GRAO · código 3 · Vinculado a Milho");
    await userEvent.click(product);
    const option = await screen.findByRole("option", { name: /SOJA/ });
    expect(option).toHaveTextContent("Código 1 · Vinculado a Soja");
    await userEvent.click(option);
    expect(served.queries[0]?.get("scale_id")).toBe(aTicket().scale_id);
    expect(await screen.findByText("Produto: de MILHO EM GRAO (código 3) para SOJA (código 1).")).toBeInTheDocument();

    await typeReason("Produto errado");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));
    await waitFor(() => expect(bodies).toEqual([{ product: "pa1", reason: "Produto errado" }]));
  });

  it("warns when the ticket entered the stock meanwhile, and refreshes it", async () => {
    serveTicket(aTicket({ stock_status: "skipped" }));
    server.use(
      http.patch("/tickets/{id}", ({ response }) =>
        response(422).json(
          errorBody("ticket_in_stock", "Desfaça o lançamento do ticket no estoque antes de corrigir este campo."),
        ),
      ),
    );
    renderPage(<TicketCorrectionPage id={TICKET_ID} />);

    const avulsa = await screen.findByRole("checkbox", { name: "Esta é uma pesagem avulsa" });
    await userEvent.click(avulsa);
    expect(screen.getByText("Ao salvar, o ticket sai do estoque e fica como «Fora do estoque».")).toBeInTheDocument();
    await typeReason("Caminhão de terceiros");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));

    expect(
      await screen.findByText("Desfaça o lançamento do ticket no estoque antes de corrigir este campo."),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Atualizar o ticket" }));
    await waitFor(() =>
      expect(
        screen.queryByText("Desfaça o lançamento do ticket no estoque antes de corrigir este campo."),
      ).not.toBeInTheDocument(),
    );
    expect(screen.getByRole("checkbox", { name: "Esta é uma pesagem avulsa" })).not.toBeChecked();
  });

  it("explains a code that no longer exists", async () => {
    serveTicket(aTicket({ stock_status: "skipped" }));
    server.use(
      http.patch("/tickets/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    renderPage(<TicketCorrectionPage id={TICKET_ID} />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Código do ticket" }), "9");
    await typeReason("Código errado");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));

    expect(
      await screen.findByText(
        "Confira o produto, os participantes e os descontos: algum código pode ter deixado de existir.",
      ),
    ).toBeInTheDocument();
  });

  it("shows the API's unchanged answer in the summary and an invalid field under it", async () => {
    serveTicket(aTicket({ stock_status: "skipped" }));
    let attempt = 0;
    server.use(
      http.patch("/tickets/{id}", ({ response }) => {
        attempt += 1;
        return attempt === 1
          ? response(422).json(errorBody("ticket_unchanged", "A correção não altera nenhum campo do ticket."))
          : response(422).json(errorBody("invalid", "A tara deve ser maior que zero.", "tare_weight_kg"));
      }),
    );
    renderPage(<TicketCorrectionPage id={TICKET_ID} />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Código do ticket" }), "9");
    await typeReason("Teste da API");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));
    expect(await screen.findByText("A correção não altera nenhum campo do ticket.")).toBeInTheDocument();

    await userEvent.type(screen.getByRole("textbox", { name: "Motivo da correção" }), "!");
    await userEvent.click(screen.getByRole("button", { name: "Salvar correção" }));
    expect(await screen.findByText("A tara deve ser maior que zero.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Tara" })).toHaveAttribute("aria-invalid", "true");
  });

  it("adds and removes trailer plates", async () => {
    serveTicket(aTicket({ trailer_plates: ["DEF2G34"] }));
    renderPage(<TicketCorrectionPage id={TICKET_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Adicionar placa da carreta" }));
    const second = await screen.findByRole("textbox", { name: "Placa 2 da carreta" });
    await waitFor(() => expect(second).toHaveFocus());
    await userEvent.type(second, "xyz 9a99");
    expect(await screen.findByText("Placas da carreta: de DEF2G34 para DEF2G34, XYZ9A99.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remover a placa 1 da carreta" }));
    expect(await screen.findByText("Placas da carreta: de DEF2G34 para XYZ9A99.")).toBeInTheDocument();
  });

  it("is read-only without ticket:update", async () => {
    serveTicket(aTicket());
    renderPage(<TicketCorrectionPage id={TICKET_ID} />, { membership: restrictedTo("ticket:read") });

    expect(await screen.findByText("Você pode ver este ticket, mas não pode corrigi-lo.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar ao ticket" })).toHaveAttribute("href", `/balanca/tickets/${TICKET_ID}`);
    expect(screen.queryByRole("button", { name: "Salvar correção" })).not.toBeInTheDocument();
  });

  it("opens the undo of the launch from the notice", async () => {
    serveTicket(aTicket());
    renderPage(<TicketCorrectionPage id={TICKET_ID} />);

    const notice = (await screen.findByText("Este ticket está no estoque")).closest("[data-slot='alert']");
    await userEvent.click(within(notice as HTMLElement).getByRole("button", { name: "Desfazer lançamento" }));
    expect(await screen.findByRole("alertdialog", { name: "Desfazer o lançamento do ticket 48213?" })).toBeInTheDocument();
  });
});
