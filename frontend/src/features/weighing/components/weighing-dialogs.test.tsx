import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { errorBody, aPartnerListItem } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { aParticipantAlias, aProductAlias, aTicket, aTicketParticipant, aTicketProduct } from "../test/factories";
import { renderPage, serveTickets } from "../test/helpers";
import { LinkAliasDialog, participantCodeOf, productCodeOf, type LinkCode } from "./link-alias-dialog";
import { ThirdPartyDialog, thirdPartyPreview } from "./third-party-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

describe("thirdPartyPreview", () => {
  it("says what marking does by situation", () => {
    expect(thirdPartyPreview(aTicket({ stock_status: "awaiting_links" }), true)).toBe(
      "Ao salvar, o ticket fica «Fora do estoque» e deixa de esperar vínculo. Não gera aviso para o responsável da balança.",
    );
    expect(thirdPartyPreview(aTicket({ stock_status: "reverted" }), true)).toBe(
      "Ao salvar, o ticket fica «Fora do estoque» e não volta para o estoque.",
    );
    expect(thirdPartyPreview(aTicket({ stock_status: "skipped", product: null }), true)).toBe(
      "Ao salvar, o ticket continua «Fora do estoque», agora como pesagem avulsa.",
    );
  });

  it("says what unmarking does by the links", () => {
    expect(
      thirdPartyPreview(
        aTicket({ stock_status: "skipped", direction: "outbound" }),
        false,
      ),
    ).toBe(
      "O produto e o produtor estão vinculados: ao salvar, o ticket vai para o estoque (saída de 17.460\u00a0kg).",
    );
    expect(
      thirdPartyPreview(
        aTicket({
          stock_status: "skipped",
          product: aTicketProduct({ product_id: null }),
          participants: [aTicketParticipant({ partner_id: null })],
        }),
        false,
      ),
    ).toBe("Falta vincular o produto e o produtor: ao salvar, o ticket fica aguardando vínculo.");
    expect(thirdPartyPreview(aTicket({ stock_status: "skipped", net_weight_kg: 0 }), false)).toBe(
      "O ticket não tem peso líquido: ao salvar, continua fora do estoque.",
    );
  });
});

describe("ThirdPartyDialog", () => {
  function open(ticket = aTicket({ stock_status: "skipped", third_party: true }), handlers = {}) {
    const props = { onOpenChange: vi.fn(), onRefresh: vi.fn(), onGone: vi.fn(), ...handlers };
    renderPage(<ThirdPartyDialog ticket={ticket} open {...props} />);
    return props;
  }

  it("unmarks with a reason and focus starts in it", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.patch("/tickets/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aTicket({ stock_status: "requested" }) });
      }),
    );
    const props = open();

    const dialog = await screen.findByRole("dialog", { name: "Desmarcar a pesagem avulsa do ticket 48213?" });
    const reason = within(dialog).getByRole("textbox", { name: "Motivo da correção" });
    await waitFor(() => expect(reason).toHaveFocus());
    expect(dialog).not.toHaveTextContent("/500");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desmarcar avulsa" }));
    expect(await within(dialog).findByText("Informe o motivo da correção.")).toBeInTheDocument();
    await userEvent.type(reason, "Era nosso");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desmarcar avulsa" }));

    await waitFor(() => expect(bodies).toEqual([{ third_party: false, reason: "Era nosso" }]));
    await waitFor(() => expect(props.onOpenChange).toHaveBeenCalledWith(false));
  });

  it("blocks the confirm when the ticket went into the stock, and refreshes", async () => {
    server.use(
      http.patch("/tickets/{id}", ({ response }) =>
        response(422).json(
          errorBody("ticket_in_stock", "Desfaça o lançamento do ticket no estoque antes de corrigir este campo."),
        ),
      ),
    );
    const props = open(aTicket({ stock_status: "rejected" }));

    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo da correção" }), "Terceiro");
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como avulsa" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Desfaça o lançamento do ticket no estoque antes de corrigir este campo.",
    );
    expect(within(dialog).getByRole("button", { name: "Marcar como avulsa" })).toBeDisabled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    expect(props.onRefresh).toHaveBeenCalled();
  });

  it("shows an unchanged answer as information and the reason error under the field", async () => {
    let attempt = 0;
    server.use(
      http.patch("/tickets/{id}", ({ response }) => {
        attempt += 1;
        return attempt === 1
          ? response(422).json(errorBody("ticket_unchanged", "A correção não altera nenhum campo do ticket."))
          : response(422).json(errorBody("invalid", "O motivo é inválido.", "reason"));
      }),
    );
    open();

    const dialog = await screen.findByRole("dialog");
    const reason = within(dialog).getByRole("textbox", { name: "Motivo da correção" });
    await userEvent.type(reason, "Motivo");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desmarcar avulsa" }));
    expect(await within(dialog).findByText("A correção não altera nenhum campo do ticket.")).toBeInTheDocument();

    await userEvent.type(reason, "!");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desmarcar avulsa" }));
    expect(await within(dialog).findByText("O motivo é inválido.")).toBeInTheDocument();
    expect(reason).toHaveAttribute("aria-invalid", "true");
  });

  it("closes when the ticket is gone", async () => {
    server.use(
      http.patch("/tickets/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    const props = open();

    const dialog = await screen.findByRole("dialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo da correção" }), "Motivo");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desmarcar avulsa" }));
    await waitFor(() => expect(props.onGone).toHaveBeenCalled());
  });
});

describe("LinkAliasDialog", () => {
  const code = participantCodeOf(aParticipantAlias());

  function serveOnePartner() {
    server.use(
      http.get("/partners", ({ response }) =>
        response(200).json({ data: [aPartnerListItem({ id: "p1", name: "Magno Antonio" })], meta: { page: 1, per_page: 20, total: 1 } }),
      ),
    );
  }

  it("reads a 404 as the chosen partner being gone", async () => {
    serveOnePartner();
    server.use(
      http.patch("/participant-aliases/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
      http.get("/participant-aliases/{id}", ({ response }) => response(200).json({ data: aParticipantAlias() })),
    );
    renderPage(<LinkAliasDialog code={code} open onOpenChange={vi.fn()} />);

    const dialog = await screen.findByRole("dialog", { name: "Vincular «Magno»" });
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Parceiro" }));
    await userEvent.click(await screen.findByRole("option", { name: /Magno Antonio/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Vincular" }));

    expect(await within(dialog).findByText("Este parceiro não existe mais. Escolha outro.")).toBeInTheDocument();
  });

  it("shows the own-stock refusal and a conflict inside the dialog", async () => {
    serveOnePartner();
    let attempt = 0;
    server.use(
      http.patch("/participant-aliases/{id}", ({ response }) => {
        attempt += 1;
        return attempt === 1
          ? response(422).json(
              errorBody("own_stock_not_producer", "Só um produtor pode ser vinculado ao estoque da companhia."),
            )
          : response(409).json(errorBody("conflict", "O registro foi alterado ao mesmo tempo."));
      }),
    );
    const onOpenChange = vi.fn();
    renderPage(<LinkAliasDialog code={code} open onOpenChange={onOpenChange} />);

    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Parceiro" }));
    await userEvent.click(await screen.findByRole("option", { name: "Estoque da companhia" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Vincular" }));
    expect(await within(dialog).findByText("Só um produtor pode ser vinculado ao estoque da companhia.")).toBeInTheDocument();

    await userEvent.click(within(dialog).getByRole("button", { name: "Vincular" }));
    expect(await within(dialog).findByText("O registro foi alterado ao mesmo tempo.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("explains a member who may not read the partners and keeps the confirm disabled", async () => {
    renderPage(<LinkAliasDialog code={code} open onOpenChange={vi.fn()} />, {
      membership: restrictedTo("participant_alias:update"),
    });

    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getAllByText("Você não tem permissão para ver os parceiros.")).toHaveLength(2);
    expect(within(dialog).getByRole("button", { name: "Vincular" })).toBeDisabled();
  });

  it.each<[string, LinkCode, string]>([
    ["producer", participantCodeOf(aParticipantAlias({ partner_id: "p1", partner_name: "Produtor João" })), "participant_alias_id"],
    [
      "customer",
      participantCodeOf(aParticipantAlias({ partner_type: "customer", partner_id: "p1", partner_name: "Produtor João" })),
      "participant_alias_id",
    ],
    ["product", productCodeOf(aProductAlias({ product_id: "s1", product_name: "Produtor João" })), "product_alias_id"],
  ])("lists, before saving, the posted tickets that keep the old link of a %s code", async (_kind, linked, filter) => {
    const served = serveTickets(() => [aTicket({ id: "t-1", scale_code: "48213", stock_status: "posted" })], { total: 6 });
    renderPage(<LinkAliasDialog code={linked} open onOpenChange={vi.fn()} />);

    const dialog = await screen.findByRole("dialog");
    expect(await within(dialog).findByText(/6 tickets já lançados ficam com Produtor João\./)).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: /^Ticket 48213/ })).toHaveAttribute("href", "/balanca/tickets/t-1");
    expect(within(dialog).getByRole("link", { name: /^Ver todos na lista de tickets/ })).toHaveAttribute(
      "href",
      `/balanca/tickets?${filter === "product_alias_id" ? "produto_balanca" : "participante"}=${linked.id}&situacao=posted&periodo=todos`,
    );
    expect(served.queries.map((query) => query.get(filter))).toEqual([linked.id, linked.id]);
    expect(served.queries.map((query) => query.get("stock_status")).sort()).toEqual(["posted", "requested"]);
  });

  it("counts the tickets still on their way to the stock, with none posted", async () => {
    serveTickets((query) => (query.get("stock_status") === "requested" ? [aTicket({ stock_status: "requested" })] : []));
    renderPage(
      <LinkAliasDialog
        code={participantCodeOf(aParticipantAlias({ partner_id: "p1", partner_name: "Produtor João" }))}
        open
        onOpenChange={vi.fn()}
      />,
    );

    const dialog = await screen.findByRole("dialog");
    expect(await within(dialog).findByText("1 ticket aguardando o estoque fica com Produtor João.")).toBeInTheDocument();
    expect(within(dialog).queryByText(/já lançado/)).not.toBeInTheDocument();
  });

  it("warns that a change keeps the tickets already in the stock", async () => {
    serveTickets(() => []);
    renderPage(
      <LinkAliasDialog
        code={participantCodeOf(aParticipantAlias({ partner_id: "p1", partner_name: null }))}
        open
        onOpenChange={vi.fn()}
      />,
    );

    const dialog = await screen.findByRole("dialog", { name: "Trocar o vínculo de «Magno»" });
    expect(dialog).toHaveTextContent(
      "Este código está vinculado a um parceiro removido. Os tickets que já estão no estoque continuam com um parceiro removido como dono.",
    );
    expect(within(dialog).getByRole("combobox", { name: "Novo parceiro" })).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Trocar vínculo" })).toBeInTheDocument();
  });
});
