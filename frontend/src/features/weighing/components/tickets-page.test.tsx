import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody, aPartnerDetail } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aParticipantAlias, aScale, aTicket, aTicketParticipant, aTicketProduct } from "../test/factories";
import {
  lastQuery,
  renderPage,
  serveParticipantAliases,
  serveScales,
  serveTickets,
} from "../test/helpers";
import { TicketsPage } from "./tickets-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const posted = aTicket({ id: "t1", corrected: true });
const awaiting = aTicket({
  id: "t2",
  scale_code: "48212",
  direction: "outbound",
  stock_status: "awaiting_links",
  product: aTicketProduct({ name: null, external_id: "2", product_id: null, product_name: null }),
  participants: [
    aTicketParticipant({ name: "Magno", partner_id: null, partner_name: null }),
    aTicketParticipant({ alias_id: "c7", partner_type: "customer", name: null, external_id: "7" }),
  ],
  tractor_plate: null,
});
const avulsa = aTicket({
  id: "t3",
  scale_code: "48210",
  stock_status: "skipped",
  third_party: true,
  product: null,
  participants: [],
});

describe("TicketsPage", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-15T15:00:00Z"));
    serveScales([aScale(), aScale({ id: "s2", name: "Balança da filial" })]);
  });

  afterEach(() => vi.useRealTimers());

  it("lists the tickets with their situation, marks, weights, and names as they came", async () => {
    serveTickets(() => [posted, awaiting, avulsa], { total: 87 });
    renderPage(<TicketsPage />);

    const table = await screen.findByRole("table", { name: "Lista de tickets da balança" });
    const rows = within(table).getAllByRole("row");
    expect(within(rows[1]).getByRole("link", { name: "48213" })).toHaveAttribute("href", "/balanca/tickets/t1");
    expect(rows[1]).toHaveTextContent("Entrada");
    expect(rows[1]).toHaveTextContent("Balança da matriz");
    expect(rows[1]).toHaveTextContent("MILHO EM GRAO");
    expect(rows[1]).toHaveTextContent("João da Silva");
    expect(rows[1]).toHaveTextContent("ABC1D23");
    expect(rows[1]).toHaveTextContent("18.000 kg");
    expect(rows[1]).toHaveTextContent("17.460 kg");
    expect(rows[1]).toHaveTextContent("No estoque");
    expect(rows[1]).toHaveTextContent("Corrigido");
    expect(rows[2]).toHaveTextContent("Saída");
    expect(rows[2]).toHaveTextContent("Código 2");
    expect(rows[2]).toHaveTextContent("Magno");
    expect(rows[2]).toHaveTextContent("Cliente: código 7");
    expect(rows[2]).toHaveTextContent("Aguardando vínculo");
    expect(rows[3]).toHaveTextContent("Sem produtor");
    expect(rows[3]).toHaveTextContent("Fora do estoque");
    expect(rows[3]).toHaveTextContent("Avulsa");
    expect(screen.getByText("87 tickets")).toBeInTheDocument();
  });

  it("asks for the last 7 days by default, in Brasília time", async () => {
    const served = serveTickets(() => [posted]);
    renderPage(<TicketsPage />);

    await screen.findByRole("table");
    const query = lastQuery(served);
    expect(query.get("from")).toBe("2026-10-09T00:00:00.000-03:00");
    expect(query.get("to")).toBe("2026-10-15T23:59:59.999-03:00");
    expect(query.get("page")).toBe("1");
    expect(query.get("per_page")).toBe("20");
  });

  it("sends the filters of the URL, and the role only with a partner", async () => {
    const served = serveTickets(() => [posted]);
    renderPage(<TicketsPage />, {
      searchParams:
        "?busca=ABC&situacao=posted&sentido=inbound&balanca=s2&avulsa=false&corrigido=true&papel=producer&periodo=todos",
    });

    await screen.findByRole("table");
    const query = lastQuery(served);
    expect(query.get("search")).toBe("ABC");
    expect(query.get("stock_status")).toBe("posted");
    expect(query.get("direction")).toBe("inbound");
    expect(query.get("scale_id")).toBe("s2");
    expect(query.get("third_party")).toBe("false");
    expect(query.get("corrected")).toBe("true");
    expect(query.get("partner_type")).toBeNull();
    expect(query.get("from")).toBeNull();
    expect(screen.queryByRole("combobox", { name: /Papel/ })).not.toBeInTheDocument();
  });

  it("offers the role once a partner is chosen", async () => {
    const served = serveTickets(() => [posted]);
    server.use(
      http.get("/partners/{id}", ({ response }) => response(200).json({ data: aPartnerDetail({ id: "p1" }) })),
    );
    renderPage(<TicketsPage />, { searchParams: "?parceiro=p1&papel=carrier" });

    await screen.findByRole("table");
    expect(lastQuery(served).get("partner_id")).toBe("p1");
    expect(lastQuery(served).get("partner_type")).toBe("carrier");
    await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
    expect(screen.getByRole("combobox", { name: "Papel: Transportadora" })).toBeInTheDocument();
  });

  it("shows the attention strip with the possible duplicates of the company and sets the situation", async () => {
    const served = serveTickets(() => [posted], { duplicates: 12 });
    renderPage(<TicketsPage />);

    expect(await screen.findByText("12 tickets podem ser duplicados. Confira antes de lançar.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Tickets que precisam de você" })).toBeInTheDocument();
    expect(screen.queryByText(/aguardam vínculo|recusado pelo estoque\./)).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Ver tickets" }));
    await waitFor(() => expect(lastQuery(served).get("possible_duplicate")).toBe("true"));
    expect(lastQuery(served).get("from")).toBeNull();
    await waitFor(() => expect(screen.queryByText("Tickets que precisam de você")).not.toBeInTheDocument());
  });

  it("draws no strip when the count fails", async () => {
    server.use(
      http.get("/tickets", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        if (query.get("per_page") === "1") return response(500).json(errorBody("internal", "Erro interno."));
        return response(200).json({ data: [posted], meta: { page: 1, per_page: 20, total: 1 } });
      }),
    );
    renderPage(<TicketsPage />);

    expect(await screen.findByRole("table")).toBeInTheDocument();
    expect(screen.queryByText("Tickets que precisam de você")).not.toBeInTheDocument();
  });

  it("explains an empty default view and offers a longer period", async () => {
    serveTickets(() => []);
    renderPage(<TicketsPage />);

    expect(await screen.findByText("Nenhum ticket neste período")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Mudar o período" })).toBeInTheDocument();
  });

  it("says nothing is waiting for a link as a good result", async () => {
    serveTickets(() => []);
    renderPage(<TicketsPage />, { searchParams: "?situacao=awaiting_links&periodo=todos" });

    expect(await screen.findByText("Nada encontrado")).toBeInTheDocument();
    expect(
      screen.getByText("Nenhum ticket está aguardando vínculo. Tudo o que chegou já foi para o estoque ou foi recusado."),
    ).toBeInTheDocument();
  });

  it("tells a company with no scale to register one", async () => {
    serveScales([]);
    serveTickets(() => []);
    renderPage(<TicketsPage />);

    expect(await screen.findByText("Nenhum ticket ainda")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cadastrar balança" })).toHaveAttribute("href", "/balanca/balancas/nova");
  });

  it("shows the participant chip and removes it", async () => {
    const served = serveTickets(() => [posted]);
    serveParticipantAliases([aParticipantAlias({ id: "a15" })]);
    renderPage(<TicketsPage />, { searchParams: "?participante=a15&periodo=todos" });

    expect(await screen.findByText("Só este participante: Magno")).toBeInTheDocument();
    expect(lastQuery(served).get("participant_alias_id")).toBe("a15");
    await userEvent.click(screen.getByRole("button", { name: "Só este participante: Magno (remover filtro)" }));
    await waitFor(() => expect(lastQuery(served).get("participant_alias_id")).toBeNull());
  });

  it("disables the actions that need the launch undone, with the reason", async () => {
    serveTickets(() => [posted]);
    renderPage(<TicketsPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações do ticket 48213" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getByRole("menuitem", { name: /Marcar como avulsa/ })).toHaveAttribute("aria-disabled", "true");
    expect(within(menu).getByRole("menuitem", { name: /Remover/ })).toHaveTextContent("Desfaça o lançamento antes.");
    expect(within(menu).getByRole("menuitem", { name: "Desfazer lançamento" })).toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "Ver movimento" })).toHaveAttribute(
      "href",
      `/estoque/movimentos/${posted.stock_movement_id}`,
    );
    expect(within(menu).queryByRole("menuitem", { name: "Relançar no estoque" })).not.toBeInTheDocument();
  });

  it("shows only reading for a member with ticket:read", async () => {
    serveTickets(() => [posted]);
    renderPage(<TicketsPage />, { membership: restrictedTo("ticket:read") });

    await userEvent.click(await screen.findByRole("button", { name: "Ações do ticket 48213" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Ver ticket"]);
  });

  it("marks a ticket as avulsa from the row", async () => {
    const rejected = aTicket({ id: "t9", scale_code: "48300", stock_status: "rejected", stock_rejection: "insufficient_stock" });
    serveTickets(() => [rejected]);
    const bodies: unknown[] = [];
    server.use(
      http.patch("/tickets/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: { ...rejected, third_party: true, stock_status: "skipped" } });
      }),
    );
    renderPage(<TicketsPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações do ticket 48300" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Marcar como avulsa" }));
    const dialog = await screen.findByRole("dialog", { name: "Marcar o ticket 48300 como pesagem avulsa?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo da correção" }), "Caminhão do vizinho");
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como avulsa" }));

    await waitFor(() => expect(bodies).toEqual([{ third_party: true, reason: "Caminhão do vizinho" }]));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("shows a ticket as a list item on a phone", async () => {
    setViewportWidth(360);
    serveTickets(() => [posted]);
    renderPage(<TicketsPage />);

    const list = await screen.findByRole("list", { name: "Lista de tickets da balança" });
    expect(within(list).getByRole("link", { name: "48213" })).toBeInTheDocument();
    expect(list).toHaveTextContent("MILHO EM GRAO · João da Silva");
    expect(list).toHaveTextContent("Líquido 18.000 kg");
    expect(list).toHaveTextContent("Balança da matriz");
    expect(screen.getByRole("button", { name: "Filtros" })).toBeInTheDocument();
  });

  it.each([
    { rejected: 3, months_closed: 2, shown: "(5)" },
    { rejected: 0, months_closed: 2, shown: "(2)" },
  ])("takes who sees refused tickets, also only of a closed month, to the refused loads: $shown", async ({ rejected, months_closed, shown }) => {
    serveTickets(() => [posted]);
    server.use(
      http.get("/scale-reviews/summary", ({ response }) =>
        response(200).json({
          data: {
            removals: 0,
            changes: 0,
            reasons_pending: 0,
            months_closed,
            awaiting_links: 0,
            rejected,
            possible_duplicates: 0,
            can_decide: false,
          },
        }),
      ),
    );
    renderPage(<TicketsPage />, { searchParams: "?situacao=rejected&periodo=todos" });

    expect(await screen.findByRole("link", { name: `Recusados pelo estoque ${shown}` })).toHaveAttribute(
      "href",
      "/balanca/tickets/recusados",
    );
    expect(screen.getByRole("link", { name: "cargas recusadas" })).toHaveAttribute("href", "/balanca/tickets/recusados");
  });

  it("offers no way to the refused loads while the stock refused nothing", async () => {
    serveTickets(() => [posted]);
    renderPage(<TicketsPage />);

    await screen.findByRole("table");
    expect(screen.queryByRole("link", { name: /^Recusados pelo estoque/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "cargas recusadas" })).not.toBeInTheDocument();
  });

  it("shows the forbidden state without ticket:read", () => {
    renderPage(<TicketsPage />, { membership: restrictedTo("scale:read") });
    expect(screen.getByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });
});
