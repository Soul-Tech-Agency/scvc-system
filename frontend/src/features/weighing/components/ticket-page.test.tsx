import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aHarvest, errorBody, aPartnerListItem } from "@/test/factories";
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
import { confirmUndo, renderPage, serveLinks, serveTicket } from "../test/helpers";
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
    expect(screen.getByRole("link", { name: "Ver correções" })).toHaveAttribute("href", "#historico");
    const block = await findStatus("No estoque");
    expect(block).toHaveTextContent(
      "O estoque registrou a entrada de 17.460 kg de Milho para João da Silva.",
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
    expect(
      screen.getByText(
        "O estoque usa o peso final: o líquido menos os descontos.",
      ),
    ).toBeInTheDocument();

    const discounts = screen.getByRole("table", { name: "Descontos do ticket" });
    expect(discounts).toHaveTextContent("Umidade18,53%−540 kg");

    const codes = screen.getByRole("table", { name: "Produto e participantes do ticket" });
    expect(within(codes).getByRole("link", { name: "Milho" })).toHaveAttribute(
      "href",
      "/estoque/produtos/01960000-0000-7000-8000-0000000000d1",
    );
    expect(codes).toHaveTextContent("MILHO EM GRAO cód. 3");
    const transport = screen.getByRole("heading", { level: 2, name: "Transporte" }).closest("section") as HTMLElement;
    expect(within(transport).getByText("Sem vínculo")).toBeInTheDocument();
    expect(within(transport).getByRole("button", { name: "Vincular: Motorista" })).toBeInTheDocument();

    const history = screen.getByRole("heading", { level: 2, name: "Histórico (1)" }).closest("section") as HTMLElement;
    expect(history).toHaveTextContent("Corrigido por Ana Souza em 14/10/2026 14:40");
    expect(history).toHaveTextContent("Campos alterados: Placa do cavalo, unknown_field.");
    expect(history).toHaveTextContent("Motivo: Placa digitada errada");
    expect(screen.getByRole("link", { name: "Ver o histórico deste ticket" })).toHaveAttribute(
      "href",
      `/auditoria/alteracoes?entidade=ticket&registro=${TICKET_ID}`,
    );
  });

  it("shows a correction without a user as the scale's, with no 'undefined' and no 'Ex-membro'", async () => {
    serveTicket(
      aTicket({
        corrected: true,
        corrections: [
          {
            corrected_at: "2026-10-14T17:40:00Z",
            user_id: null,
            user_name: null,
            reason: "Corrigido pela balança",
            fields: ["tractor_plate"],
          },
        ],
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    const heading = await screen.findByRole("heading", { level: 2, name: "Histórico (1)" });
    const corrections = heading.closest("section") as HTMLElement;
    expect(corrections).toHaveTextContent("Alterado na balança em 14/10/2026 14:40");
    expect(corrections).not.toHaveTextContent("Ex-membro");
    expect(document.body).not.toHaveTextContent("undefined");
    expect(await screen.findByText(/Corrigido pela balança em/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver correções" })).toHaveAttribute("href", "#historico");
  });

  it("marks the final weight as the weight of the stock, and the net weight for a ticket sent before the rule", async () => {
    serveTicket(aTicket());
    const first = renderPage(<TicketPage id={TICKET_ID} />);
    let weights = await screen.findByRole("table", { name: "Pesos do ticket" });
    expect(within(weights).getByRole("rowheader", { name: /Peso final/ })).toHaveTextContent("Peso do estoque");
    expect(within(weights).getByRole("rowheader", { name: /Peso líquido/ })).not.toHaveTextContent("Peso do estoque");
    expect(screen.queryByText("Lançado pelo peso líquido (regra anterior).")).not.toBeInTheDocument();
    expect(screen.queryByText("Sacas arredondadas na tela.")).not.toBeInTheDocument();
    first.unmount();

    serveTicket(aTicket({ stock_weight_kg: null }));
    renderPage(<TicketPage id={TICKET_ID} />);
    weights = await screen.findByRole("table", { name: "Pesos do ticket" });
    expect(within(weights).getByRole("rowheader", { name: /Peso líquido/ })).toHaveTextContent("Peso do estoque");
    expect(within(weights).getByRole("rowheader", { name: /Peso final/ })).not.toHaveTextContent("Peso do estoque");
    expect(screen.getAllByText("Lançado pelo peso líquido (regra anterior).").length).toBeGreaterThan(0);
    expect(screen.getByText(/Para o estoque usar o peso final \(17\.460/)).toBeInTheDocument();
  });

  it("writes the weights with their fraction, never rounded to the kilogram", async () => {
    serveTicket(
      aTicket({
        gross_weight_kg: 48_800,
        tare_weight_kg: 14_500,
        net_weight_kg: 34_300,
        discounts: [aTicketDiscount({ weight_kg: "857.5" })],
        discount_weight_kg: "857.5",
        final_weight_kg: "33442.5",
        stock_weight_kg: "33442.5",
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    const weights = await screen.findByRole("table", { name: "Pesos do ticket" });
    expect(within(weights).getByRole("rowheader", { name: /Peso final/ }).closest("tr")).toHaveTextContent(/33\.442,5\skg/);
    expect(within(weights).getByRole("rowheader", { name: /Descontos/ }).closest("tr")).toHaveTextContent(/857,5\skg/);
    expect(statusBlock()).toHaveTextContent(/registrou a entrada de 33\.442,5\skg/);
    expect(statusBlock()).toHaveTextContent(/Peso lançado: 33\.442,5\skg \(peso final\)/);
    expect(screen.getByText("Sacas arredondadas na tela.")).toBeInTheDocument();
  });

  it("says a weight is too large instead of showing 0 kg", async () => {
    serveTicket(aTicket({ final_weight_kg: "99999999999999999", stock_weight_kg: "99999999999999999" }));
    renderPage(<TicketPage id={TICKET_ID} />);

    const weights = await screen.findByRole("table", { name: "Pesos do ticket" });
    const final = within(weights).getByRole("rowheader", { name: /Peso final/ }).closest("tr");
    expect(final).toHaveTextContent("Valor muito grande");
    expect(final).not.toHaveTextContent(/\b0\skg/);
  });

  it("marks no weight as the stock's on a ticket that never goes to the stock", async () => {
    serveTicket(aTicket({ third_party: true, stock_status: "skipped", stock_weight_kg: null, stock_movement_id: null }));
    renderPage(<TicketPage id={TICKET_ID} />);

    const weights = await screen.findByRole("table", { name: "Pesos do ticket" });
    expect(within(weights).queryByText("Peso do estoque")).not.toBeInTheDocument();
    expect(screen.queryByText("Lançado pelo peso líquido (regra anterior).")).not.toBeInTheDocument();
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
        product: aTicketProduct({ product_id: null, product_name: null }),
        participants: [aTicketParticipant({ name: null, partner_id: null, partner_name: null })],
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    const block = await findStatus("Aguardando vínculo");
    expect(within(block).getByRole("list")).toHaveTextContent("Vincular o produto “MILHO EM GRAO” (código 3)");
    expect(within(block).getByRole("list")).toHaveTextContent("Vincular o produtor do código 15");
    expect(block).toHaveTextContent("o ticket aparece no sininho do sistema, para quem pode ver os tickets.");
    expect(block).not.toHaveTextContent("WhatsApp");
    expect(within(block).getByRole("button", { name: "Vincular produto MILHO EM GRAO" })).toBeInTheDocument();
    expect(within(block).getByRole("button", { name: "Vincular produtor código 15" })).toBeInTheDocument();
  });

  it("asks someone else to link when the member may not", async () => {
    serveTicket(
      aTicket({
        stock_status: "awaiting_links",
        participants: [aTicketParticipant({ partner_id: null, partner_name: null })],
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />, { membership: restrictedTo("ticket:read") });

    const block = await findStatus("Aguardando vínculo");
    expect(block).toHaveTextContent("Peça a quem cuida dos códigos da balança para vincular.");
    expect(within(block).queryByRole("button")).not.toBeInTheDocument();
  });

  it("explains a refusal and offers the relaunch", async () => {
    serveTicket(aTicket({ stock_status: "rejected", stock_rejection: "insufficient_stock", direction: "outbound" }));
    renderPage(<TicketPage id={TICKET_ID} />);

    const block = await findStatus("Recusado pelo estoque");
    expect(block).toHaveTextContent("O estoque recusou este ticket pela regra antiga");
    expect(within(block).queryByRole("link", { name: "Registrar a venda" })).not.toBeInTheDocument();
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
    await userEvent.click(
      within(block).getByRole("button", { name: "Desfazer lançamento" }),
    );
    const dialog = await screen.findByRole("alertdialog", {
      name: "Desfazer o lançamento do ticket 48213?",
    });
    expect(dialog).toHaveTextContent("O estoque desfaz a saída de 17.460 kg");
    expect(dialog).toHaveTextContent(
      "O valor da venda é estornado na conta a receber, que continua no histórico; a conta da retirada também continua, como Estornada.",
    );
    await confirmUndo(dialog);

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
    expect(dialog).not.toHaveTextContent("Ao relançar");
    await confirmUndo(dialog);
    expect(
      await within(dialog).findByText("Só um ticket lançado no estoque pode ter o lançamento desfeito."),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("shows what is linked and asks to agree, with a reason, before undoing", async () => {
    const bodies: unknown[] = [];
    serveTicket(aTicket({ direction: "outbound" }));
    serveLinks([
      {
        kind: "nfe",
        reference: "1234",
        record_id: "n1",
        detail: {
          contract_id: null,
          contract_number: null,
          fixation_ids: [],
          number: "1234",
          series: "1",
          status: "authorized",
          title_amount_cents: null,
          title_id: null,
          title_role: null,
          title_settled_cents: null,
        },
      },
      { kind: "freight", reference: null, record_id: "f1", detail: null },
    ]);
    server.use(
      http.post("/tickets/{id}/revert", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aTicket({ stock_status: "reversal_requested" }) });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    await userEvent.click(within(await findStatus("No estoque")).getByRole("button", { name: "Desfazer lançamento" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(await within(dialog).findByText("NF-e 1234")).toBeInTheDocument();
    expect(within(dialog).queryByText("A nota continua ligada ao ticket.")).not.toBeInTheDocument();
    const agree = await within(dialog).findByRole("button", { name: "Eu concordo, desfazer" });
    await userEvent.click(agree);
    expect(within(dialog).getByText("Escreva por que o lançamento está sendo desfeito.")).toBeInTheDocument();
    expect(bodies).toEqual([]);

    await confirmUndo(dialog, "Eu concordo, desfazer");
    await waitFor(() => expect(bodies).toEqual([{ reason: "Peso errado" }]));
  });

  it.each([
    ["only deducted", 150_000, null, /^Venda com contrato · R\$\s1\.500,00, abatido R\$\s1\.500,00$/, true],
    ["deducted and paid", 100_000, null, /, abatido R\$\s1\.000,00, baixado R\$\s500,00$/, false],
    ["paid, without the field", undefined, null, /1\.500,00, baixado R\$\s1\.500,00$/, false],
    ["only deducted, for who can't undo it", 150_000, "Só o dono pode desfazer.", /, abatido R\$\s1\.500,00$/, false],
  ])("says what goes back to the contract's advance: %s", async (_, deducted, refused, chip, returns) => {
    serveTicket(aTicket({ direction: "outbound" }));
    const bill = {
      contract_id: "c1",
      contract_number: "CT-7",
      fixation_ids: [],
      number: null,
      series: null,
      status: null,
      title_amount_cents: 150_000,
      title_id: "t1",
      title_role: null,
      title_settled_cents: 150_000,
      ...(deducted === undefined ? {} : { title_advance_cents: deducted }),
    };
    serveLinks(
      [
        { kind: "sale", reference: null, record_id: "s1", detail: bill },
        { kind: "title", reference: "77", record_id: "t1", detail: bill },
      ],
      refused,
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    await userEvent.click(within(await findStatus("No estoque")).getByRole("button", { name: "Desfazer lançamento" }));
    const dialog = await screen.findByRole("alertdialog");
    expect((await within(dialog).findAllByText(chip)).length).toBeGreaterThan(0);
    const notice = within(dialog).queryByText(/^R\$\s1\.500,00 voltam para o adiantamento do contrato\.$/);
    expect(notice !== null).toBe(returns);
  });

  it("does not undo while it can't show what is linked", async () => {
    serveTicket(aTicket());
    server.use(
      http.get("/tickets/{id}/links", ({ response }) => response(500).json(errorBody("internal", "Erro inesperado."))),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    await userEvent.click(within(await findStatus("No estoque")).getByRole("button", { name: "Desfazer lançamento" }));
    const dialog = await screen.findByRole("alertdialog");
    const retry = await within(dialog).findByRole("button", { name: "Tentar de novo" });
    expect(within(dialog).getByRole("button", { name: "Desfazer lançamento" })).toBeDisabled();
    serveLinks([]);
    await userEvent.click(retry);
    expect(await within(dialog).findByText("Nada está ligado a este ticket.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Desfazer lançamento" })).toBeEnabled();
  });

  it("tells a ticket sent before the rule with discounts that the relaunch takes the final weight", async () => {
    serveTicket(aTicket({ stock_weight_kg: null }));
    renderPage(<TicketPage id={TICKET_ID} />);

    await userEvent.click(within(await findStatus("No estoque")).getByRole("button", { name: "Desfazer lançamento" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent("O estoque desfaz a entrada de 18.000 kg");
    expect(dialog).toHaveTextContent("Ao relançar, o ticket entra pelo peso final (17.460 kg), não pelo líquido de antes.");
  });

  it("relaunches with the harvest left to the stock by default", async () => {
    let ticket: Ticket = aTicket({ stock_status: "reverted" });
    serveTicket(() => ticket);
    server.use(
      http.get("/harvests", ({ response }) =>
        response(200).json({ data: [aHarvest({ id: "h1", name: "Milho 2026" })], meta: { page: 1, per_page: 100, total: 1 } }),
      ),
    );
    const bodies: unknown[] = [];
    server.use(
      http.post("/tickets/{id}/repost", async ({ request, response }) => {
        bodies.push(await request.json());
        ticket = aTicket({ stock_status: "requested" });
        return response(200).json({ data: ticket });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    await userEvent.click(within(await findStatus("Lançamento desfeito")).getByRole("button", { name: "Relançar no estoque" }));
    const dialog = await screen.findByRole("dialog", { name: "Relançar o ticket 48213 no estoque?" });
    expect(within(dialog).getByRole("combobox", { name: "Safra (opcional)" })).toHaveTextContent(
      "Deixar o estoque escolher",
    );
    expect(dialog).not.toHaveTextContent("O estoque recusou este ticket antes");
    expect(dialog).toHaveTextContent("Vai para o estoque: a entrada de 17.460 kg (peso final).");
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
    expect(dialog).toHaveTextContent("O estoque recusou este ticket antes: o saldo do parceiro não podia ficar negativo (regra antiga).");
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
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Pesagem repetida");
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
      participants: [aTicketParticipant({ name: "Magno", partner_id: null, partner_name: null })],
    });
    serveTicket(() => ticket);
    server.use(
      http.get("/partners", ({ response }) =>
        response(200).json({ data: [aPartnerListItem({ id: "p1" })], meta: { page: 1, per_page: 20, total: 1 } }),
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
            scale_id: ticket.scale_id ?? "",
            scale_name: ticket.scale_name,
            partner_type: "producer",
            external_id: "15",
            name: "Magno",
            partner_id: null,
            partner_name: null,
            own_stock: true,
            created_at: "2026-10-14T12:13:00Z",
          },
        });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    await userEvent.click(within(await findStatus("Aguardando vínculo")).getByRole("button", { name: "Vincular produtor Magno" }));
    const dialog = await screen.findByRole("dialog", { name: /^Vincular “/ });
    expect(dialog).toHaveTextContent("Escolha “Estoque da companhia” se este produtor é a própria companhia");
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
    expect(screen.getByRole("link", { name: "Ver tickets removidos" })).toHaveAttribute(
      "href",
      "/balanca/tickets?removidos=true&periodo=todos",
    );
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
