import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { CHANGE_PROCESSING } from "../lib/scale-removal";
import { TICKET_ID, aScale, aScaleRemoval, aTicket } from "../test/factories";
import { renderPage, serveLinks, serveScales, serveTickets } from "../test/helpers";
import { NEW_ID, REDO_ID, aB3Ticket, aScaleChange, aScaleRedo, b3Http } from "../test/scale-b3";
import { ScaleReviewPage } from "./scale-review-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 8_000 });

function serveSummary() {
  server.use(
    http.get("/scale-reviews/summary", ({ response }) =>
      response(200).json({ data: { removals: 1, changes: 1, reasons_pending: 0, months_closed: 0, awaiting_links: 0, rejected: 0, possible_duplicates: 0, can_decide: true } }),
    ),
  );
}

const changed = () =>
  aB3Ticket({
    scale_change: aScaleChange({
      reasons: ["producer_change", "linked"],
      links: [{ kind: "nfe", reference: "1234", record_id: "n1", detail: { number: "1234" } }],
    }),
  });

describe("ScaleReviewPage, Alterações", () => {
  beforeEach(() => {
    resetNavigation();
    vi.restoreAllMocks();
  });

  it("lists the changes with what changed, the reasons and the decisions", async () => {
    serveSummary();
    serveScales([aScale()]);
    const served = serveTickets(() => [changed()]);
    renderPage(<ScaleReviewPage />, { searchParams: "?aba=alteracoes" });

    const item = await screen.findByRole("region", { name: "Ticket 48213" });
    expect(served.queries.at(-1)?.get("scale_review")).toBe("change");
    expect(within(item).getByText("Alteração para revisar")).toBeInTheDocument();
    expect(within(item).getByText(/^Alterado na balança em .* · detectado em /)).toBeInTheDocument();
    const lines = within(item).getByRole("list", { name: "O que mudou no ticket 48213" });
    expect(within(lines).getByText("Produtor: de Beltrano Exemplo para Ciclano Exemplo")).toBeInTheDocument();
    expect(within(item).getByText("Troca de produtor.")).toBeInTheDocument();
    expect(within(item).getByRole("link", { name: "NF-e 1234" })).toBeInTheDocument();
    expect(within(item).getByRole("button", { name: "Aceitar: ticket 48213" })).toBeInTheDocument();
    expect(within(item).getByRole("button", { name: "Manter como está: ticket 48213" })).toBeInTheDocument();
  });

  it("hides the decisions without ticket:update", async () => {
    serveSummary();
    serveScales([aScale()]);
    serveTickets(() => [changed()]);
    renderPage(<ScaleReviewPage />, { searchParams: "?aba=alteracoes", membership: restrictedTo("ticket:read") });

    const item = await screen.findByRole("region", { name: "Ticket 48213" });
    expect(within(item).queryByRole("button", { name: /Aceitar|Manter/ })).not.toBeInTheDocument();
  });

  it("shows a change still being processed, why it waits, and no decision", async () => {
    serveSummary();
    serveScales([aScale()]);
    serveTickets(() => [
      aB3Ticket({ stock_status: "requested", scale_change: aScaleChange({ status: "open", reasons: [], links_checked_at: null }) }),
    ]);
    renderPage(<ScaleReviewPage />, { searchParams: "?aba=alteracoes" });

    const item = await screen.findByRole("region", { name: "Ticket 48213" });
    expect(within(item).getByText("Alteração em processamento")).toBeInTheDocument();
    expect(within(item).getByText(CHANGE_PROCESSING)).toBeInTheDocument();
    expect(within(item).getByText("O estoque ainda não respondeu sobre este ticket.")).toBeInTheDocument();
    expect(within(item).queryByRole("button", { name: /Aceitar|Manter/ })).not.toBeInTheDocument();
    await userEvent.click(within(item).getByRole("button", { name: "Mais ações: ticket 48213" }));
    expect(await screen.findByRole("menuitem", { name: "Ver ticket" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Corrigir ticket" })).not.toBeInTheDocument();
  });

  it("applies the change after the confirmation", async () => {
    serveSummary();
    serveScales([aScale()]);
    let done = false;
    const bodies: unknown[] = [];
    serveTickets(() => (done ? [] : [changed()]));
    server.use(
      b3Http.post("/tickets/{id}/scale-change/apply", async ({ request, response }) => {
        bodies.push(await request.json());
        done = true;
        return response(200).json({ data: aTicket() });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<ScaleReviewPage />, { searchParams: "?aba=alteracoes" });

    await userEvent.click(await screen.findByRole("button", { name: "Aceitar: ticket 48213" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Aceitar a alteração da balança no ticket 48213?" });
    expect(within(dialog).getByText(/O estoque do ticket será estornado e a versão da balança será aplicada: Produtor: Beltrano Exemplo → Ciclano Exemplo/)).toBeInTheDocument();
    expect(within(dialog).getByText("O sistema aplica a versão da balança e relança o ticket no estoque.")).toBeInTheDocument();
    expect(within(dialog).getByText(/A NF-e 1234 continua emitida/)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Aceitar" }));
    expect(await within(dialog).findByText("Informe o motivo.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Conferido no papel");
    await userEvent.click(within(dialog).getByRole("button", { name: "Aceitar" }));

    await waitFor(() =>
      expect(success).toHaveBeenCalledWith("Alteração aceita no ticket 48213. O estoque está sendo refeito."),
    );
    expect(bodies).toEqual([{ reason: "Conferido no papel" }]);
    expect(await screen.findByText("Nenhuma alteração da balança para revisar.")).toBeInTheDocument();
  });

  it("says before accepting a change that the received note stays tied, and reads nothing to keep the ticket", async () => {
    serveSummary();
    serveScales([aScale()]);
    serveTickets(() => [aB3Ticket({ scale_change: aScaleChange() })]);
    const links = serveLinks([{ kind: "nfe", reference: "4821", record_id: "n1", detail: null }]);
    const { queryClient } = renderPage(<ScaleReviewPage />, { searchParams: "?aba=alteracoes" });

    await userEvent.click(await screen.findByRole("button", { name: "Manter como está: ticket 48213" }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(links.reads).toBe(0);

    await userEvent.click(await screen.findByRole("button", { name: "Aceitar: ticket 48213" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Aceitar a alteração da balança no ticket 48213?" });
    expect(await within(dialog).findByText("A nota 4821 continua ligada ao ticket.")).toBeInTheDocument();
    expect(within(dialog).queryByText(/continua emitida/)).not.toBeInTheDocument();
  });

  it.each<[string, "posted" | "rejected", boolean, number]>([
    ["warns, on a posted ticket with a note,", "posted", true, 1],
    ["says nothing, on a ticket with no note,", "posted", false, 0],
    ["says nothing, on a ticket out of the stock,", "rejected", true, 0],
  ])("%s that a purchase of the note keeps it out of the stock", async (_what, stock_status, tied, sentences) => {
    serveSummary();
    serveScales([aScale()]);
    serveTickets(() => [aB3Ticket({ stock_status, scale_change: aScaleChange() })]);
    const links = serveLinks(tied ? [{ kind: "nfe", reference: "4821", record_id: "n1", detail: null }] : []);
    const { queryClient } = renderPage(<ScaleReviewPage />, { searchParams: "?aba=alteracoes" });

    await userEvent.click(await screen.findByRole("button", { name: "Aceitar: ticket 48213" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Aceitar a alteração da balança no ticket 48213?" });
    await waitFor(() => expect(links.reads).toBe(1));
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(
      within(dialog).queryAllByText(
        "Se ela já tiver uma compra de insumos, o ticket sai do estoque e não volta: a compra é que dá entrada na mercadoria.",
      ),
    ).toHaveLength(sentences);
  });

  it.each<[string, Partial<Parameters<typeof aB3Ticket>[0]>, number]>([
    ["warns about an entry in the stock", { direction: "inbound", stock_status: "posted" }, 1],
    ["says nothing about an exit", { direction: "outbound", stock_status: "posted" }, 0],
    ["says nothing about a ticket out of the stock", { direction: "inbound", stock_status: "rejected" }, 0],
  ])("%s when what is linked can't be read", async (_what, overrides, sentences) => {
    serveSummary();
    serveScales([aScale()]);
    serveTickets(() => [aB3Ticket({ ...overrides, scale_change: aScaleChange() })]);
    let reads = 0;
    server.use(
      http.get("/tickets/{id}/links", ({ response }) => {
        reads += 1;
        return response(500).json(errorBody("internal", "Erro interno."));
      }),
    );
    const { queryClient } = renderPage(<ScaleReviewPage />, { searchParams: "?aba=alteracoes" });

    await userEvent.click(await screen.findByRole("button", { name: "Aceitar: ticket 48213" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Aceitar a alteração da balança no ticket 48213?" });
    await waitFor(() => expect(reads).toBeGreaterThan(0));
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    expect(
      within(dialog).queryAllByText(
        "Se este ticket tiver uma nota com compra de insumos, ele sai do estoque e não volta: a compra é que dá entrada na mercadoria.",
      ),
    ).toHaveLength(sentences);
  });

  it("keeps the API's message in the dialog when the note already has a purchase", async () => {
    serveSummary();
    serveScales([aScale()]);
    serveTickets(() => [aB3Ticket({ stock_status: "rejected", scale_change: aScaleChange() })]);
    serveLinks([]);
    const message = "Uma nota ligada a este ticket já tem uma compra de insumos, que dá entrada no estoque.";
    server.use(
      b3Http.post("/tickets/{id}/scale-change/apply", ({ response }) =>
        response(422).json(errorBody("ticket_note_has_purchase", message)),
      ),
    );
    renderPage(<ScaleReviewPage />, { searchParams: "?aba=alteracoes" });

    await userEvent.click(await screen.findByRole("button", { name: "Aceitar: ticket 48213" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Aceitar a alteração da balança no ticket 48213?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Conferido no papel");
    await userEvent.click(within(dialog).getByRole("button", { name: "Aceitar" }));

    expect(await within(dialog).findByText(message)).toBeInTheDocument();
  });

  it("keeps the dialog open with the API's message and Atualizar on scale_change_not_in_review", async () => {
    serveSummary();
    serveScales([aScale()]);
    serveTickets(() => [changed()]);
    server.use(
      b3Http.post("/tickets/{id}/scale-change/decline", ({ response }) =>
        response(422).json(errorBody("scale_change_not_in_review", "Este ticket não tem alteração da balança para revisar.")),
      ),
    );
    renderPage(<ScaleReviewPage />, { searchParams: "?aba=alteracoes" });

    await userEvent.click(await screen.findByRole("button", { name: "Manter como está: ticket 48213" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Manter o ticket 48213 como está?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Conferido no papel");
    await userEvent.click(within(dialog).getByRole("button", { name: "Manter como está" }));

    expect(await within(dialog).findByText("Este ticket não tem alteração da balança para revisar.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  it("Corrigir ticket keeps the system's version, then opens the correction", async () => {
    serveSummary();
    serveScales([aScale()]);
    serveTickets(() => [changed()]);
    const calls: string[] = [];
    server.use(
      b3Http.post("/tickets/{id}/scale-change/decline", ({ params, response }) => {
        calls.push(params.id);
        return response(200).json({ data: aTicket() });
      }),
    );
    renderPage(<ScaleReviewPage />, { searchParams: "?aba=alteracoes" });

    await userEvent.click(await screen.findByRole("button", { name: "Mais ações: ticket 48213" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Corrigir ticket" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Manter a versão do sistema do ticket 48213 e corrigi-lo?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Vou corrigir o peso");
    await userEvent.click(within(dialog).getByRole("button", { name: "Manter e corrigir" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/balanca/tickets/${TICKET_ID}/corrigir`));
    expect(calls).toEqual([TICKET_ID]);
  });
});

describe("ScaleReviewPage, the redo of a deletion", () => {
  beforeEach(() => {
    resetNavigation();
    vi.restoreAllMocks();
  });

  const deleted = (redo = aScaleRedo()) =>
    aB3Ticket({ scale_removal: aScaleRemoval({ reasons: ["auto_off"] }), scale_redos: [redo] });

  it("rejects a suggested pair with Não é este", async () => {
    serveSummary();
    serveScales([aScale()]);
    serveTickets(() => [deleted()]);
    const rejected: string[] = [];
    server.use(
      b3Http.post("/scale-redos/{id}/reject", ({ params, response }) => {
        rejected.push(params.id);
        return response(200).json({ data: aTicket() });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<ScaleReviewPage />);

    const item = await screen.findByRole("region", { name: "Ticket 48213" });
    expect(within(item).getByText(/Possível substituto: ticket/)).toBeInTheDocument();
    expect(within(item).getByRole("link", { name: "48214" })).toHaveAttribute("href", `/balanca/tickets/${NEW_ID}`);
    await userEvent.click(within(item).getByRole("button", { name: "Não é este: ticket 48214" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Pronto. O ticket 48214 não será ligado a este."));
    expect(rejected).toEqual([REDO_ID]);
  });

  it("Confirmar opens the reason with the pair chosen and sends it", async () => {
    serveSummary();
    serveScales([aScale()]);
    serveTickets(() => [deleted()]);
    const bodies: unknown[] = [];
    server.use(
      b3Http.put("/tickets/{id}/scale-removal/reason", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aTicket() });
      }),
    );
    renderPage(<ScaleReviewPage />);

    const item = await screen.findByRole("region", { name: "Ticket 48213" });
    await userEvent.click(within(item).getByRole("button", { name: "Confirmar: ticket 48214" }));
    const dialog = await screen.findByRole("dialog", { name: "Motivo da exclusão" });
    expect(within(dialog).getByLabelText("Novo ticket (opcional)")).toHaveTextContent("48214");
    expect(within(dialog).getByText("Os dois tickets ficam ligados.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar motivo" }));

    await waitFor(() => expect(bodies).toEqual([{ reason: "wrong_weight_redone", redo_ticket_id: NEW_ID }]));
  });

  it("fills in no new ticket by itself: a person looks it up by the code", async () => {
    const byHand = "01960000-0000-7000-8000-000000000e03";
    serveSummary();
    serveScales([aScale()]);
    serveTickets((query) =>
      query.get("scale_redo_target") === "true" ? [aTicket({ id: byHand, scale_code: "48215" })] : [deleted()],
    );
    const bodies: unknown[] = [];
    server.use(
      b3Http.put("/tickets/{id}/scale-removal/reason", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aTicket() });
      }),
    );
    renderPage(<ScaleReviewPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Informar motivo: ticket 48213" }));
    const dialog = await screen.findByRole("dialog", { name: "Motivo da exclusão" });
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Motivo" }));
    await userEvent.click(await screen.findByRole("option", { name: "Peso errado (refeito em outro ticket)" }));
    const picker = within(dialog).getByLabelText("Novo ticket (opcional)");
    expect(picker).toHaveTextContent("Escolha o novo ticket");
    await userEvent.click(picker);
    expect((await screen.findAllByRole("option")).map((option) => option.textContent)).toEqual(["Sem novo ticket"]);
    expect(screen.getByText("Digite o código do ticket para buscar.")).toBeInTheDocument();
    await userEvent.type(screen.getByRole("combobox", { name: "Buscar ticket pelo código" }), "48215");
    await userEvent.click(await screen.findByRole("option", { name: /^48215/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar motivo" }));

    await waitFor(() => expect(bodies).toEqual([{ reason: "wrong_weight_redone", redo_ticket_id: byHand }]));
  });

  it("shows scale_redo_in_use under Novo ticket", async () => {
    serveSummary();
    serveScales([aScale()]);
    serveTickets(() => [deleted()]);
    server.use(
      b3Http.put("/tickets/{id}/scale-removal/reason", ({ response }) =>
        response(409).json(errorBody("scale_redo_in_use", "Este ticket já está ligado a outro ticket excluído na balança.")),
      ),
    );
    renderPage(<ScaleReviewPage />);

    const item = await screen.findByRole("region", { name: "Ticket 48213" });
    await userEvent.click(within(item).getByRole("button", { name: "Confirmar: ticket 48214" }));
    const dialog = await screen.findByRole("dialog", { name: "Motivo da exclusão" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar motivo" }));

    expect(
      await within(dialog).findByText("Este ticket já está ligado a outro ticket excluído na balança."),
    ).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Novo ticket (opcional)")).toHaveAttribute("aria-invalid", "true");
  });

  it("shows the confirmed pair, and the links that stay with the old ticket", async () => {
    serveSummary();
    serveScales([aScale()]);
    serveTickets(() => [
      aB3Ticket({
        scale_removal: aScaleRemoval({
          reasons: ["linked"],
          links: [{ kind: "freight", reference: null, record_id: "f1", detail: null }],
        }),
        scale_redos: [aScaleRedo({ status: "confirmed" })],
      }),
    ]);
    renderPage(<ScaleReviewPage />);

    const item = await screen.findByRole("region", { name: "Ticket 48213" });
    expect(within(item).getByText(/Substituído pelo ticket/)).toBeInTheDocument();
    expect(
      within(item).getByText(
        "Os vínculos do ticket 48213 não passam sozinhos para o novo ticket. Refaça-os no registro de cada um.",
      ),
    ).toBeInTheDocument();
    expect(within(item).queryByRole("button", { name: /Não é este/ })).not.toBeInTheDocument();
  });
});
