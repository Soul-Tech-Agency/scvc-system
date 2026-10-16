import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aHarvest, aPartner, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Ticket } from "../api/tickets";
import {
  TICKET_ID,
  aTicket,
  aTicketDiscount,
  aTicketParticipant,
  aTicketProduct,
} from "../test/factories";
import { renderPage, serveTicket } from "../test/helpers";
import { TicketPage } from "./ticket-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 8_000 });

function statusBlock() {
  return screen.getByRole("heading", { level: 2, name: /^Situação no estoque:/ }).closest("[data-slot='alert']");
}

async function findStatus(word: string) {
  const heading = await screen.findByRole("heading", { level: 2, name: `Situação no estoque: ${word}` });
  const block = heading.closest("[data-slot='alert']");
  if (!(block instanceof HTMLElement)) throw new Error("No status block");
  return block;
}

describe("TicketPage", () => {
  beforeEach(() => resetNavigation());

  it("shows a posted, corrected ticket with its movement, weights in sacas, discounts, codes, and corrections", async () => {
    serveTicket(
      aTicket({
        corrected: true,
        harvest_id: "h1",
        harvest_name: "Soja 2025/26",
        corrections: [
          {
            corrected_at: "2026-10-14T17:40:00Z",
            user_id: "u1",
            user_name: "Ana Souza",
            reason: "Placa digitada errada",
            fields: ["tractor_plate", "unknown_field"],
          },
        ],
        participants: [
          aTicketParticipant(),
          aTicketParticipant({
            alias_id: "c41",
            partner_type: "driver",
            name: "Pedro",
            external_id: "41",
            partner_id: null,
            partner_name: null,
          }),
        ],
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Ticket 48213" })).toBeInTheDocument();
    expect(screen.getByText(/Corrigido em 14\/10\/2026 14:40 por Ana Souza\./)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver correções" })).toHaveAttribute("href", "#correcoes");
    const block = await findStatus("No estoque");
    expect(block).toHaveTextContent(
      "O estoque registrou a entrada de 18.000 kg de Milho para João da Silva.",
    );
    expect(block).toHaveTextContent("Safra: Soja 2025/26 (escolhida)");
    expect(within(block).getByRole("link", { name: "Ver o movimento" })).toHaveAttribute(
      "href",
      "/estoque/movimentos/01960000-0000-7000-8000-000000000f01",
    );
    expect(within(block).getByRole("link", { name: "Ver todos os movimentos deste ticket" })).toHaveAttribute(
      "href",
      `/estoque/movimentos?origem=ticket&origem_id=${TICKET_ID}`,
    );
    expect(within(block).getByRole("button", { name: "Desfazer lançamento" })).toBeInTheDocument();

    const weights = screen.getByRole("table", { name: "Pesos do ticket" });
    expect(within(weights).getByTitle("saca de 60 kg")).toHaveTextContent("Sacas");
    expect(weights).toHaveTextContent("Peso líquido18.000 kg300,00 sc");
    expect(weights).toHaveTextContent("Descontos−540 kg−9,00 sc");
    expect(screen.getByText("O estoque usa o peso líquido. Os descontos não mudam o estoque.")).toBeInTheDocument();

    const discounts = screen.getByRole("table", { name: "Descontos do ticket" });
    expect(discounts).toHaveTextContent("Umidade18,53%−540 kg");

    const codes = screen.getByRole("table", { name: "Produto e participantes do ticket" });
    expect(within(codes).getByRole("link", { name: "Milho" })).toHaveAttribute(
      "href",
      "/estoque/produtos/01960000-0000-7000-8000-0000000000d1",
    );
    expect(codes).toHaveTextContent("MILHO EM GRAO cód. 3");
    const driver = within(codes).getByRole("rowheader", { name: "Motorista" }).closest("tr");
    expect(driver).toHaveTextContent("Sem vínculo");
    expect(within(driver as HTMLElement).getByRole("button", { name: "Vincular: Motorista" })).toBeInTheDocument();

    const corrections = screen.getByRole("table", { name: "Correções do ticket" });
    expect(corrections).toHaveTextContent("Placa do cavalo, unknown_field");
    expect(corrections).toHaveTextContent("Placa digitada errada");
    expect(within(corrections).getByText("unknown_field")).toHaveClass("text-muted-foreground");
    expect(screen.getByRole("link", { name: "Ver o histórico deste ticket" })).toHaveAttribute(
      "href",
      `/auditoria/alteracoes?entidade=ticket&registro=${TICKET_ID}`,
    );
  });

  it("has no sacas when the product is not grain", async () => {
    serveTicket(aTicket({ product: aTicketProduct({ product_category: "fuel" }) }));
    renderPage(<TicketPage id={TICKET_ID} />);

    const weights = await screen.findByRole("table", { name: "Pesos do ticket" });
    expect(within(weights).queryByText("Sacas")).not.toBeInTheDocument();
  });

  it("lists what is missing for a ticket awaiting links, with a button per link", async () => {
    serveTicket(
      aTicket({
        stock_status: "awaiting_links",
        alerted_at: "2026-10-15T13:00:00Z",
        product: aTicketProduct({ product_id: null, product_name: null }),
        participants: [aTicketParticipant({ name: null, partner_id: null, partner_name: null })],
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    const block = await findStatus("Aguardando vínculo");
    expect(within(block).getByRole("list")).toHaveTextContent("Vincular o produto «MILHO EM GRAO» (código 3)");
    expect(within(block).getByRole("list")).toHaveTextContent("Vincular o produtor do código 15");
    expect(block).toHaveTextContent("para o responsável da balança, Ana Souza.");
    expect(block).toHaveTextContent("Último aviso: 15/10/2026 10:00.");
    expect(within(block).getByRole("button", { name: "Vincular produto MILHO EM GRAO" })).toBeInTheDocument();
    expect(within(block).getByRole("button", { name: "Vincular produtor código 15" })).toBeInTheDocument();
  });

  it("asks someone else to link when the member may not", async () => {
    serveTicket(
      aTicket({
        stock_status: "awaiting_links",
        scale_responsible_name: null,
        participants: [aTicketParticipant({ partner_id: null, partner_name: null })],
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />, { membership: restrictedTo("ticket:read") });

    const block = await findStatus("Aguardando vínculo");
    expect(block).toHaveTextContent("Peça a quem cuida dos códigos da balança para vincular.");
    expect(block).toHaveTextContent("geram um aviso por WhatsApp para o responsável da balança.");
    expect(within(block).queryByRole("button")).not.toBeInTheDocument();
  });

  it("explains a refusal and offers the relaunch and the sale", async () => {
    serveTicket(aTicket({ stock_status: "rejected", stock_rejection: "insufficient_stock", direction: "outbound" }));
    renderPage(<TicketPage id={TICKET_ID} />);

    const block = await findStatus("Recusado pelo estoque");
    expect(block).toHaveTextContent("O produtor não tem essa quantidade no estoque.");
    expect(within(block).getByRole("link", { name: "Registrar a venda" })).toHaveAttribute(
      "href",
      "/estoque/movimentos/novo?tipo=transfer&produto=01960000-0000-7000-8000-0000000000d1",
    );
    expect(within(block).getByRole("button", { name: "Relançar no estoque" })).toBeInTheDocument();
  });

  it("puts the link first when the refusal is fixed by a link, and shows an unknown code", async () => {
    serveTicket(aTicket({ stock_status: "rejected", stock_rejection: "owner_not_found" }));
    const { unmount } = renderPage(<TicketPage id={TICKET_ID} />);

    const block = await findStatus("Recusado pelo estoque");
    const buttons = within(block).getAllByRole("button");
    expect(buttons.map((button) => button.textContent)).toEqual(["Trocar o produtor vinculado", "Relançar no estoque"]);
    unmount();

    serveTicket(aTicket({ stock_status: "rejected", stock_rejection: "weird_code" }));
    renderPage(<TicketPage id={TICKET_ID} />);
    const other = await findStatus("Recusado pelo estoque");
    expect(other).toHaveTextContent("O estoque recusou este ticket. Tente relançar");
    expect(other).toHaveTextContent("Código: weird_code");
  });

  it("explains a skipped ticket by its cause", async () => {
    serveTicket(aTicket({ stock_status: "skipped", third_party: true }));
    renderPage(<TicketPage id={TICKET_ID} />);

    const block = await findStatus("Fora do estoque");
    expect(block).toHaveTextContent("É uma pesagem avulsa: o caminhão é de terceiros.");
  });

  it("shows the refused reversal inside a posted ticket", async () => {
    serveTicket(aTicket({ stock_rejection: "insufficient_stock" }));
    renderPage(<TicketPage id={TICKET_ID} />);

    const block = await findStatus("No estoque");
    expect(block).toHaveTextContent("Não foi possível desfazer o lançamento.");
    expect(block).toHaveTextContent("O estoque já não tem a quantidade deste ticket.");
  });

  it("undoes the launch and follows the stock until it answers", async () => {
    let ticket: Ticket = aTicket({ direction: "outbound" });
    let reads = 0;
    server.use(
      http.get("/tickets/{id}", ({ response }) => {
        reads += 1;
        if (ticket.stock_status === "reversal_requested" && reads > 2) {
          ticket = { ...ticket, stock_status: "reverted", stock_movement_id: null };
        }
        return response(200).json({ data: ticket });
      }),
      http.post("/tickets/{id}/revert", ({ response }) => {
        ticket = { ...ticket, stock_status: "reversal_requested" };
        return response(200).json({ data: ticket });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    const block = await findStatus("No estoque");
    await userEvent.click(within(block).getByRole("button", { name: "Desfazer lançamento" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Desfazer o lançamento do ticket 48213?" });
    expect(dialog).toHaveTextContent("O estoque desfaz a saída de 18.000 kg");
    expect(dialog).toHaveTextContent("O financeiro cancela a venda ou a retirada que essa saída gerou");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desfazer lançamento" }));

    expect(await findStatus("Desfazendo no estoque")).toHaveTextContent("O estoque está desfazendo o lançamento.");
    expect(await findStatus("Lançamento desfeito", )).toBeInTheDocument();
    expect(screen.getByText("Situação do ticket: Lançamento desfeito.")).toBeInTheDocument();
  }, 40_000);

  it("explains that an entry does not change finance and shows the API's refusal in the dialog", async () => {
    serveTicket(aTicket());
    server.use(
      http.post("/tickets/{id}/revert", ({ response }) =>
        response(422).json(
          errorBody("ticket_not_posted", "Só um ticket lançado no estoque pode ter o lançamento desfeito."),
        ),
      ),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    await userEvent.click(within(await findStatus("No estoque")).getByRole("button", { name: "Desfazer lançamento" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent("A entrada não gera cobrança, então o financeiro não muda.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desfazer lançamento" }));
    expect(
      await within(dialog).findByText("Só um ticket lançado no estoque pode ter o lançamento desfeito."),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("relaunches with the harvest left to the stock by default", async () => {
    serveTicket(aTicket({ stock_status: "reverted" }));
    server.use(
      http.get("/harvests", ({ response }) =>
        response(200).json({ data: [aHarvest({ id: "h1", name: "Milho 2026" })], meta: { page: 1, per_page: 100, total: 1 } }),
      ),
    );
    const bodies: unknown[] = [];
    server.use(
      http.post("/tickets/{id}/repost", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aTicket({ stock_status: "requested" }) });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    await userEvent.click(within(await findStatus("Lançamento desfeito")).getByRole("button", { name: "Relançar no estoque" }));
    const dialog = await screen.findByRole("dialog", { name: "Relançar o ticket 48213 no estoque?" });
    expect(within(dialog).getByRole("combobox", { name: "Safra (opcional)" })).toHaveTextContent(
      "Deixar o estoque escolher",
    );
    expect(dialog).not.toHaveTextContent("O estoque recusou este ticket antes");
    await userEvent.click(within(dialog).getByRole("button", { name: "Relançar no estoque" }));

    await waitFor(() => expect(bodies).toEqual([{ harvest_id: null }]));
    expect(await findStatus("Aguardando o estoque")).toBeInTheDocument();
  });

  it("relaunches without the harvest field for a product that is not grain, repeating the refusal", async () => {
    serveTicket(
      aTicket({
        stock_status: "rejected",
        stock_rejection: "insufficient_stock",
        product: aTicketProduct({ product_category: "fuel" }),
      }),
    );
    const bodies: unknown[] = [];
    server.use(
      http.post("/tickets/{id}/repost", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aTicket({ stock_status: "awaiting_links" }) });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    await userEvent.click(within(await findStatus("Recusado pelo estoque")).getByRole("button", { name: "Relançar no estoque" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog).toHaveTextContent("O estoque recusou este ticket antes: o produtor não tem essa quantidade no estoque.");
    expect(within(dialog).queryByText("Safra")).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Relançar no estoque" }));

    await waitFor(() => expect(bodies).toEqual([{}]));
  });

  it("puts an unknown harvest under the field", async () => {
    serveTicket(aTicket({ stock_status: "reverted", harvest_id: "h1", harvest_name: "Milho 2026" }));
    server.use(
      http.get("/harvests", ({ response }) =>
        response(200).json({ data: [aHarvest({ id: "h1", name: "Milho 2026" })], meta: { page: 1, per_page: 100, total: 1 } }),
      ),
      http.post("/tickets/{id}/repost", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    await userEvent.click(within(await findStatus("Lançamento desfeito")).getByRole("button", { name: "Relançar no estoque" }));
    const dialog = await screen.findByRole("dialog");
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Safra (opcional)" })).toHaveTextContent("Milho 2026"),
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Relançar no estoque" }));
    expect(await within(dialog).findByText("Safra não encontrada.")).toBeInTheDocument();
    expect(within(dialog).getByText("Escolha outra safra.")).toBeInTheDocument();
  });

  it("removes a ticket out of the stock and goes back to the list", async () => {
    serveTicket(aTicket({ stock_status: "skipped", product: null }));
    server.use(http.delete("/tickets/{id}", ({ response }) => response(200).json({ data: aTicket() })));
    renderPage(<TicketPage id={TICKET_ID} />);

    await screen.findByRole("heading", { level: 1, name: "Ticket 48213" });
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o ticket 48213?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/balanca/tickets"));
  });

  it("offers the freight and history links in the menu, and disables what needs the launch undone", async () => {
    serveTicket(aTicket());
    renderPage(<TicketPage id={TICKET_ID} />);

    await screen.findByRole("heading", { level: 1, name: "Ticket 48213" });
    expect(screen.getByRole("link", { name: "Corrigir" })).toHaveAttribute("href", `/balanca/tickets/${TICKET_ID}/corrigir`);
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: "Registrar frete" })).toHaveAttribute(
      "href",
      `/financeiro/fretes/novo?ticket=${TICKET_ID}`,
    );
    expect(within(menu).getByRole("menuitem", { name: "Ver fretes do ticket" })).toHaveAttribute(
      "href",
      `/financeiro/fretes?ticket=${TICKET_ID}`,
    );
    expect(within(menu).getByRole("menuitem", { name: /Marcar como avulsa/ })).toHaveAttribute("aria-disabled", "true");
  });

  it("links the producer to the company's own stock from the status block", async () => {
    let ticket: Ticket = aTicket({
      stock_status: "awaiting_links",
      participants: [aTicketParticipant({ name: "Marco", partner_id: null, partner_name: null })],
    });
    serveTicket(() => ticket);
    server.use(
      http.get("/partners", ({ response }) =>
        response(200).json({ data: [aPartner({ id: "p1" })], meta: { page: 1, per_page: 20, total: 1 } }),
      ),
    );
    const bodies: unknown[] = [];
    server.use(
      http.patch("/participant-aliases/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        ticket = { ...ticket, stock_status: "requested", participants: [aTicketParticipant({ own_stock: true, partner_id: null })] };
        return response(200).json({
          data: {
            id: "01960000-0000-7000-8000-000000000c15",
            scale_id: ticket.scale_id,
            scale_name: ticket.scale_name,
            partner_type: "producer",
            external_id: "15",
            name: "Marco",
            partner_id: null,
            partner_name: null,
            own_stock: true,
            created_at: "2026-10-14T12:13:00Z",
          },
        });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    await userEvent.click(within(await findStatus("Aguardando vínculo")).getByRole("button", { name: "Vincular produtor Marco" }));
    const dialog = await screen.findByRole("dialog", { name: "Vincular «Marco»" });
    expect(dialog).toHaveTextContent("Escolha «Estoque da companhia» se este produtor é a própria companhia");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Parceiro" }));
    await userEvent.click(await screen.findByRole("option", { name: "Estoque da companhia" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Vincular" }));

    await waitFor(() => expect(bodies).toEqual([{ own_stock: true }]));
    expect(await findStatus("Aguardando o estoque")).toBeInTheDocument();
  });

  it("shows the not-found state for a removed ticket", async () => {
    serveTicket(aTicket({ id: "other" }));
    renderPage(<TicketPage id={TICKET_ID} />);

    expect(await screen.findByText("Registro não encontrado")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para tickets" })).toHaveAttribute("href", "/balanca/tickets");
  });

  it("is forbidden without ticket:read", () => {
    renderPage(<TicketPage id={TICKET_ID} />, { membership: restrictedTo("scale:read") });
    expect(screen.getByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("lists a discount without a name by its code", async () => {
    serveTicket(aTicket({ discounts: [aTicketDiscount({ name: null, measured_value: null, discount_percentage: "3.125" })] }));
    renderPage(<TicketPage id={TICKET_ID} />);

    const discounts = await screen.findByRole("table", { name: "Descontos do ticket" });
    expect(discounts).toHaveTextContent("Código 1");
    expect(discounts).toHaveTextContent("3,125%");
    expect(statusBlock()).not.toBeNull();
  });
});
