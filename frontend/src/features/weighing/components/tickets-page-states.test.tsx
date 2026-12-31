import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay } from "msw";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { SEARCH_DEBOUNCE_MS } from "@/components/shared/search-input";
import { notify } from "@/lib/notify";
import { aProduct, aScaleReviewSummary, errorBody, aPartnerDetail, aPartnerListItem } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { ticketKeys } from "../api/keys";
import type { Ticket } from "../api/tickets";
import {
  aDoNotPost,
  aParticipantAlias,
  aProductAlias,
  aScale,
  aTicket,
  aTicketParticipant,
  anOwnExitTicket,
} from "../test/factories";
import {
  confirmUndo,
  lastQuery,
  renderPage,
  serveParticipantAliases,
  serveProductAliases,
  serveScales,
  serveTickets,
} from "../test/helpers";
import { TicketsPage } from "./tickets-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const posted = aTicket({ id: "t1", corrected: true });
const rejected = aTicket({
  id: "t2",
  scale_code: "48300",
  stock_status: "rejected",
  stock_rejection: "insufficient_stock",
  direction: "outbound",
});
const reverted = aTicket({ id: "t3", scale_code: "48301", stock_status: "reverted", stock_movement_id: null });
const skipped = aTicket({ id: "t4", scale_code: "48302", stock_status: "skipped", product: null, participants: [], tractor_plate: null });

function urlUpdates() {
  return vi.fn<OnUrlUpdateFunction>();
}

function lastUrl(spy: ReturnType<typeof urlUpdates>): URLSearchParams {
  const call = spy.mock.calls.at(-1);
  if (!call) throw new Error("The URL was not updated");
  return call[0].searchParams;
}

describe("TicketsPage states", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-15T15:00:00Z"));
    vi.restoreAllMocks();
    serveScales([aScale(), aScale({ id: "s2", name: "Balança da filial" })]);
  });

  afterEach(() => vi.useRealTimers());

  describe("the attention strip", () => {
    it("says one possible duplicate in the singular", async () => {
      serveTickets(() => [posted], { duplicates: 1 });
      renderPage(<TicketsPage />);

      expect(await screen.findByText("1 ticket pode ser duplicado. Confira antes de lançar.")).toBeInTheDocument();
    });

    it("is not drawn when no ticket waits as a possible duplicate", async () => {
      serveTickets(() => [posted]);
      renderPage(<TicketsPage />);

      await screen.findByRole("table");
      expect(screen.queryByText("Tickets que precisam de você")).not.toBeInTheDocument();
    });

    it("sets the situation and every period with its button, and hides once filtered to it", async () => {
      const served = serveTickets(() => [posted], { duplicates: 3 });
      const spy = urlUpdates();
      renderPage(<TicketsPage />, { onUrlUpdate: spy });

      const line = (await screen.findByText("3 tickets podem ser duplicados. Confira antes de lançar.")).closest("li");
      await userEvent.click(within(line as HTMLElement).getByRole("button", { name: "Ver tickets" }));

      await waitFor(() => expect(lastQuery(served).get("possible_duplicate")).toBe("true"));
      expect(lastQuery(served).get("from")).toBeNull();
      expect(lastUrl(spy).get("situacao")).toBe("conferir_duplicado");
      expect(lastUrl(spy).get("periodo")).toBe("todos");
      expect(screen.queryByText("Tickets que precisam de você")).not.toBeInTheDocument();
    });

    it("counts the whole company, and only the possible duplicates: the bell has the others", async () => {
      const seen: URLSearchParams[] = [];
      server.use(
        http.get("/tickets", ({ request, response }) => {
          const query = new URL(request.url).searchParams;
          if (query.get("per_page") === "1") {
            seen.push(query);
            return response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 4 } });
          }
          return response(200).json({ data: [posted], meta: { page: 1, per_page: 20, total: 1 } });
        }),
      );
      renderPage(<TicketsPage />, { searchParams: "?sentido=outbound&busca=ABC&periodo=todos" });

      await screen.findByText("4 tickets podem ser duplicados. Confira antes de lançar.");
      expect(seen.map((query) => query.toString())).toEqual(["possible_duplicate=true&per_page=1"]);
    });

    it("keeps the table in its skeleton until the count arrives", async () => {
      server.use(
        http.get("/tickets", async ({ request, response }) => {
          const query = new URL(request.url).searchParams;
          if (query.get("per_page") === "1") {
            await delay(300);
            return response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 0 } });
          }
          return response(200).json({ data: [posted], meta: { page: 1, per_page: 20, total: 1 } });
        }),
      );
      renderPage(<TicketsPage />);

      expect(screen.getByRole("heading", { level: 1, name: "Tickets" })).toBeInTheDocument();
      expect(screen.getByRole("search", { name: "Buscar tickets" })).toBeInTheDocument();
      expect(screen.getAllByTestId("loading-row")).toHaveLength(8);
      expect(screen.queryByRole("table")).not.toBeInTheDocument();
      expect(await screen.findByRole("table")).toBeInTheDocument();
    });
  });

  describe("states", () => {
    it("shows the API's message and a retry when the list fails", async () => {
      let attempt = 0;
      server.use(
        http.get("/tickets", ({ request, response }) => {
          const query = new URL(request.url).searchParams;
          if (query.get("per_page") === "1") {
            return response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 0 } });
          }
          attempt += 1;
          return attempt === 1
            ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
            : response(200).json({ data: [posted], meta: { page: 1, per_page: 20, total: 1 } });
        }),
      );
      renderPage(<TicketsPage />);

      expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
      await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
      expect(await screen.findByRole("table", { name: "Lista de tickets da balança" })).toBeInTheDocument();
    });

    it("shows the forbidden state when the API answers 403", async () => {
      server.use(
        http.get("/tickets", ({ response }) =>
          response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
        ),
      );
      renderPage(<TicketsPage />);

      expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
    });

    it("explains an empty company without a scale in text only for who may not create one", async () => {
      serveScales([]);
      serveTickets(() => []);
      renderPage(<TicketsPage />, { membership: restrictedTo("ticket:read", "scale:read") });

      expect(await screen.findByText("Nenhum ticket ainda")).toBeInTheDocument();
      expect(
        screen.getByText("Cadastre a balança e ligue a automação a ela. Os tickets chegam sozinhos depois de cada pesagem."),
      ).toBeInTheDocument();
      expect(screen.queryByRole("link", { name: "Cadastrar balança" })).not.toBeInTheDocument();
    });

    it("uses the default empty state when the member cannot read the scales", async () => {
      serveTickets(() => []);
      renderPage(<TicketsPage />, { membership: restrictedTo("ticket:read") });

      expect(await screen.findByText("Nenhum ticket neste período")).toBeInTheDocument();
      expect(
        screen.getByText(
          "Os tickets chegam sozinhos, assim que a balança termina cada pesagem. Escolha um período maior para ver mais.",
        ),
      ).toBeInTheDocument();
    });

    it("explains a filtered empty list and clears every filter, the chip, and the period", async () => {
      const served = serveTickets(() => []);
      serveParticipantAliases([aParticipantAlias({ id: "a15" })]);
      const spy = urlUpdates();
      renderPage(<TicketsPage />, {
        searchParams: "?busca=zzz&sentido=inbound&participante=a15&periodo=todos",
        onUrlUpdate: spy,
      });

      expect(await screen.findByText("Nada encontrado")).toBeInTheDocument();
      expect(
        screen.getByText(
          "Nenhum ticket corresponde ao período, à busca e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
        ),
      ).toBeInTheDocument();
      await userEvent.click(screen.getAllByRole("button", { name: "Limpar filtros" })[0]);

      await waitFor(() => expect(lastQuery(served).get("participant_alias_id")).toBeNull());
      expect(lastQuery(served).get("search")).toBeNull();
      expect(lastQuery(served).get("direction")).toBeNull();
      expect(lastQuery(served).get("from")).toBe("2026-10-09T00:00:00.000-03:00");
      expect(screen.queryByText(/Só este participante/)).not.toBeInTheDocument();
    });

    it("sends 'Mudar o período' to the period popover", async () => {
      serveTickets(() => []);
      renderPage(<TicketsPage />);

      await userEvent.click(await screen.findByRole("button", { name: "Mudar o período" }));
      expect(await screen.findByRole("radiogroup", { name: /Período/ })).toBeInTheDocument();
      expect(screen.getByRole("radio", { name: "Todo o período" })).toBeInTheDocument();
    });
  });

  describe("filters", () => {
    it("starts the period at the last 7 days and says so in the closed control", async () => {
      serveTickets(() => [posted]);
      renderPage(<TicketsPage />);

      await screen.findByRole("table");
      expect(screen.getByRole("button", { name: /Período: Últimos 7 dias/ })).toBeInTheDocument();
      expect(screen.getByRole("combobox", { name: "Situação: Todas" })).toBeInTheDocument();
      expect(screen.getByRole("combobox", { name: "Sentido: Todos" })).toBeInTheDocument();
      await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
      expect(screen.getByRole("combobox", { name: "Balança: Todas" })).toBeInTheDocument();
      expect(screen.getByRole("combobox", { name: "Pesagem avulsa: Todas" })).toBeInTheDocument();
      expect(screen.getByRole("combobox", { name: "Correção: Todos" })).toBeInTheDocument();
    });

    it("offers the eleven situations in the words of the spec", async () => {
      serveTickets(() => [posted]);
      renderPage(<TicketsPage />);

      await userEvent.click(await screen.findByRole("combobox", { name: "Situação: Todas" }));
      const options = within(await screen.findByRole("listbox")).getAllByRole("option");
      expect(options.map((option) => option.textContent)).toEqual([
        "Todas",
        "Fora do estoque",
        "Aguardando vínculo",
        "Aguardando o estoque",
        "No estoque",
        "Recusado pelo estoque",
        "Desfazendo no estoque",
        "Lançamento desfeito",
        "Conferir duplicado",
        "Não lançado",
        "Esperando aprovação",
        "Recusado na aprovação",
      ]);
    });

    it("offers the avulsa and correction choices in the words of the spec", async () => {
      serveTickets(() => [posted]);
      renderPage(<TicketsPage />);

      await screen.findByRole("table");
      await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
      await userEvent.click(await screen.findByRole("combobox", { name: "Pesagem avulsa: Todas" }));
      expect(
        within(await screen.findByRole("listbox")).getAllByRole("option").map((option) => option.textContent),
      ).toEqual(["Todas", "Só avulsas", "Sem as avulsas"]);
      await userEvent.keyboard("{Escape}");
      await userEvent.click(screen.getByRole("combobox", { name: "Correção: Todos" }));
      expect(
        within(await screen.findByRole("listbox")).getAllByRole("option").map((option) => option.textContent),
      ).toEqual(["Todos", "Só corrigidos", "Sem correção"]);
    });

    it("sends the product and the partner chosen in the pickers, and offers the role only after a partner", async () => {
      server.use(
        http.get("/products", ({ response }) =>
          response(200).json({ data: [aProduct({ id: "p1", name: "Milho" })], meta: { page: 1, per_page: 20, total: 1 } }),
        ),
        http.get("/partners", ({ response }) =>
          response(200).json({ data: [aPartnerListItem({ id: "p7", name: "Pedro Transportes" })], meta: { page: 1, per_page: 20, total: 1 } }),
        ),
      );
      const served = serveTickets(() => [posted]);
      renderPage(<TicketsPage />);

      await screen.findByRole("table");
      await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
      await userEvent.click(screen.getByRole("combobox", { name: "Produto: Todos" }));
      await userEvent.click(await screen.findByRole("option", { name: /Milho/ }));
      await waitFor(() => expect(lastQuery(served).get("product_id")).toBe("p1"));

      expect(screen.queryByRole("combobox", { name: /Papel/ })).not.toBeInTheDocument();
      await userEvent.click(screen.getByRole("combobox", { name: "Parceiro: Todos" }));
      await userEvent.click(await screen.findByRole("option", { name: /Pedro Transportes/ }));
      await waitFor(() => expect(lastQuery(served).get("partner_id")).toBe("p7"));

      await userEvent.click(await screen.findByRole("combobox", { name: "Papel: Qualquer" }));
      expect(
        within(await screen.findByRole("listbox")).getAllByRole("option").map((option) => option.textContent),
      ).toEqual(["Qualquer", "Produtor", "Cliente", "Transportadora", "Cerealista", "Motorista"]);
      await userEvent.click(screen.getByRole("option", { name: "Motorista" }));
      await waitFor(() => expect(lastQuery(served).get("partner_type")).toBe("driver"));
    });

    it("clears the role when the partner is cleared, and never sends the role alone", async () => {
      server.use(
        http.get("/partners", ({ response }) =>
          response(200).json({ data: [aPartnerListItem({ id: "p7", name: "Pedro Transportes" })], meta: { page: 1, per_page: 20, total: 1 } }),
        ),
        http.get("/partners/{id}", ({ response }) => response(200).json({ data: aPartnerDetail({ id: "p7", name: "Pedro Transportes" }) })),
      );
      const served = serveTickets(() => [posted]);
      const spy = urlUpdates();
      renderPage(<TicketsPage />, { searchParams: "?parceiro=p7&papel=driver", onUrlUpdate: spy });

      await screen.findByRole("table");
      expect(lastQuery(served).get("partner_type")).toBe("driver");
      await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
      await userEvent.click(screen.getByRole("combobox", { name: "Parceiro: Pedro Transportes" }));
      await userEvent.click(await screen.findByRole("option", { name: "Todos os parceiros" }));

      await waitFor(() => expect(lastQuery(served).get("partner_id")).toBeNull());
      expect(lastQuery(served).get("partner_type")).toBeNull();
      expect(lastUrl(spy).get("papel")).toBeNull();
      expect(screen.queryByRole("combobox", { name: /Papel/ })).not.toBeInTheDocument();
    });

    it("chooses every period with 'Todo o período' last before 'Personalizado', and sends no dates for it", async () => {
      const served = serveTickets(() => [posted]);
      const spy = urlUpdates();
      renderPage(<TicketsPage />, { onUrlUpdate: spy });

      await userEvent.click(await screen.findByRole("button", { name: /Período: Últimos 7 dias/ }));
      const group = await screen.findByRole("radiogroup", { name: /Período/ });
      expect(within(group).getAllByRole("radio").map((radio) => radio.textContent)).toEqual([
        "Hoje",
        "Ontem",
        "Últimos 7 dias",
        "Últimos 30 dias",
        "Este mês",
        "Mês passado",
        "Todo o período",
        "Personalizado",
      ]);
      await userEvent.click(within(group).getByRole("radio", { name: "Todo o período" }));

      await waitFor(() => expect(lastQuery(served).get("from")).toBeNull());
      expect(lastQuery(served).get("to")).toBeNull();
      expect(lastUrl(spy).get("periodo")).toBe("todos");
      expect(await screen.findByRole("button", { name: /Período: Todo o período/ })).toBeInTheDocument();
    });

    it("goes back to page 1 when a filter changes", async () => {
      const served = serveTickets(() => [posted], { total: 87 });
      const spy = urlUpdates();
      renderPage(<TicketsPage />, { searchParams: "?pagina=3", onUrlUpdate: spy });

      await screen.findByRole("table");
      expect(lastQuery(served).get("page")).toBe("3");
      await userEvent.click(screen.getByRole("combobox", { name: "Sentido: Todos" }));
      await userEvent.click(await screen.findByRole("option", { name: "Saída" }));

      await waitFor(() => expect(lastQuery(served).get("direction")).toBe("outbound"));
      expect(lastQuery(served).get("page")).toBe("1");
      expect(lastUrl(spy).get("sentido")).toBe("outbound");
    });

    it("searches 300 ms after the last key and goes back to page 1", async () => {
      const served = serveTickets(() => [posted], { total: 87 });
      renderPage(<TicketsPage />, { searchParams: "?pagina=2" });

      await screen.findByRole("table");
      await userEvent.type(screen.getByRole("textbox", { name: "Buscar tickets" }), "abc1d23");
      await waitFor(() => expect(lastQuery(served).get("search")).toBe("abc1d23"), { timeout: 3_000 });
      expect(lastQuery(served).get("page")).toBe("1");
    });

    it("trims the search before sending it (tickets.md, Filters: 'Trimmed; at most 200 characters')", async () => {
      const served = serveTickets(() => [posted]);
      renderPage(<TicketsPage />);

      await screen.findByRole("table");
      await userEvent.type(screen.getByRole("textbox", { name: "Buscar tickets" }), "  abc1d23 {Enter}");
      await waitFor(() => expect(lastQuery(served).get("search")).not.toBeNull());
      expect(lastQuery(served).get("search")).toBe("abc1d23");
    });

    it("sends no search, and shows no 'Limpar filtros', for a blank search (tickets.md, Filters: 'Trimmed')", async () => {
      const served = serveTickets(() => [posted]);
      renderPage(<TicketsPage />);

      await screen.findByRole("table");
      await userEvent.type(screen.getByRole("textbox", { name: "Buscar tickets" }), "   {Enter}");
      await new Promise((resolve) => setTimeout(resolve, SEARCH_DEBOUNCE_MS + 200));
      expect(served.queries.every((query) => query.get("search") === null)).toBe(true);
      expect(screen.queryByRole("button", { name: "Limpar filtros" })).not.toBeInTheDocument();
    });

    it("never sends a search wider than 200 characters (tickets.md, Filters: 'at most 200 characters')", async () => {
      const served = serveTickets(() => [posted]);
      renderPage(<TicketsPage />);

      await screen.findByRole("table");
      const box = screen.getByRole("textbox", { name: "Buscar tickets" });
      await userEvent.click(box);
      await userEvent.paste("a".repeat(250));
      await userEvent.keyboard("{Enter}");
      await waitFor(() => expect(lastQuery(served).get("search")).not.toBeNull());
      expect((lastQuery(served).get("search") ?? "").length).toBeLessThanOrEqual(200);
    });

    it("applies the search at once with Enter", async () => {
      const served = serveTickets(() => [posted]);
      renderPage(<TicketsPage />);

      await screen.findByRole("table");
      await userEvent.type(screen.getByRole("textbox", { name: "Buscar tickets" }), "48213{Enter}");
      await waitFor(() => expect(lastQuery(served).get("search")).toBe("48213"));
    });

    it("shows the search placeholder of the spec", async () => {
      serveTickets(() => [posted]);
      renderPage(<TicketsPage />);

      expect(await screen.findByPlaceholderText("Buscar por código, placa, nome ou documento")).toBeInTheDocument();
    });

    it("announces the number of tickets found after a filter changes", async () => {
      serveTickets(() => [posted], { total: 21 });
      renderPage(<TicketsPage />, { searchParams: "?sentido=inbound" });

      await screen.findByRole("table");
      await waitFor(() => expect(screen.getByText("21 tickets encontrados")).toBeInTheDocument());
      expect(screen.getByText("21 tickets encontrados")).toHaveAttribute("aria-live", "polite");
    });

    it("shows the scale filter only with the right to read scales and two or more scales", async () => {
      serveTickets(() => [posted]);
      const first = renderPage(<TicketsPage />, { membership: restrictedTo("ticket:read") });
      await screen.findByRole("table");
      expect(screen.queryByRole("combobox", { name: /Balança/ })).not.toBeInTheDocument();
      first.unmount();

      serveScales([aScale()]);
      serveTickets(() => [posted]);
      const second = renderPage(<TicketsPage />);
      await screen.findByRole("table");
      expect(screen.queryByRole("combobox", { name: /Balança/ })).not.toBeInTheDocument();
      second.unmount();

      serveScales([aScale(), aScale({ id: "s2", name: "Balança da filial" })]);
      serveTickets(() => [posted]);
      renderPage(<TicketsPage />);
      await screen.findByRole("table");
      await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
      expect(await screen.findByRole("combobox", { name: "Balança: Todas" })).toBeInTheDocument();
    });

    it("replaces a picker the member may not read with the sentence of the spec, keeping the other filters", async () => {
      serveTickets(() => [posted]);
      renderPage(<TicketsPage />, { membership: restrictedTo("ticket:read", "scale:read") });

      await screen.findByRole("table");
      await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
      expect(screen.getByText("Você não tem permissão para ver os produtos.")).toBeInTheDocument();
      expect(screen.getByText("Você não tem permissão para ver os parceiros.")).toBeInTheDocument();
      expect(screen.getByRole("combobox", { name: "Sentido: Todos" })).toBeInTheDocument();
    });

    it("shows the product chip with the code's name and removes it, sending the focus to Mais filtros", async () => {
      const served = serveTickets(() => [posted]);
      serveProductAliases([aProductAlias({ id: "pa3" })]);
      renderPage(<TicketsPage />, { searchParams: "?produto_balanca=pa3&periodo=todos" });

      expect(await screen.findByText("Só este produto da balança: MILHO EM GRAO")).toBeInTheDocument();
      expect(lastQuery(served).get("product_alias_id")).toBe("pa3");
      await userEvent.click(screen.getByRole("button", { name: "Só este produto da balança: MILHO EM GRAO (remover filtro)" }));
      await waitFor(() => expect(lastQuery(served).get("product_alias_id")).toBeNull());
      expect(screen.getByRole("button", { name: /^Mais filtros/ })).toHaveFocus();
    });

    it("keeps the chip's words without a name while the code loads or cannot be read", async () => {
      serveTickets(() => [posted]);
      renderPage(<TicketsPage />, {
        searchParams: "?participante=a15&periodo=todos",
        membership: restrictedTo("ticket:read"),
      });

      expect(await screen.findByText("Só este participante")).toBeInTheDocument();
    });
  });

  describe("the table", () => {
    it("shows the columns of the spec on a wide screen, and the name of the actions column hidden", async () => {
      serveTickets(() => [posted]);
      renderPage(<TicketsPage />);

      const table = await screen.findByRole("table", { name: "Lista de tickets da balança" });
      const headers = within(table).getAllByRole("columnheader").map((header) => header.textContent);
      expect(headers).toEqual(["Ticket", "Quando", "Produto", "Produtor", "Placa", "Líquido", "Final, peso que vai para o estoque", "Situação", "Ações"]);
    });

    it("shows '—' for a missing plate and product, a missing producer in words, and the customer of an exit", async () => {
      const exit = aTicket({
        id: "t5",
        scale_code: "48400",
        direction: "outbound",
        tractor_plate: null,
        participants: [aTicketParticipant(), aTicketParticipant({ alias_id: "c7", partner_type: "customer", name: "Magno" })],
      });
      const entry = aTicket({
        id: "t6",
        scale_code: "48401",
        tractor_plate: null,
        participants: [aTicketParticipant({ alias_id: "c7", partner_type: "customer", name: "Magno" })],
      });
      serveTickets(() => [exit, entry, skipped]);
      renderPage(<TicketsPage />);

      const table = await screen.findByRole("table");
      const rows = within(table).getAllByRole("row");
      expect(rows[1]).toHaveTextContent("Cliente: Magno");
      expect(within(rows[1]).getByText("não informado")).toBeInTheDocument();
      expect(rows[2]).toHaveTextContent("Sem produtor");
      expect(rows[2]).not.toHaveTextContent("Cliente: Magno");
      expect(rows[3]).toHaveTextContent("—");
      expect(within(rows[3]).getAllByText("não informado").length).toBeGreaterThan(0);
    });

    it("names every row link by the ticket's code and every menu by the ticket's code", async () => {
      serveTickets(() => [posted, rejected]);
      renderPage(<TicketsPage />);

      await screen.findByRole("table");
      expect(screen.getByRole("link", { name: "48213" })).toBeInTheDocument();
      expect(screen.getByRole("link", { name: "48300" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Ações do ticket 48213" })).toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Ações do ticket 48300" })).toBeInTheDocument();
    });

    it("shows the corrected and avulsa marks beside the situation", async () => {
      serveTickets(() => [aTicket({ id: "t7", corrected: true, third_party: true, stock_status: "skipped" })]);
      renderPage(<TicketsPage />);

      const rows = within(await screen.findByRole("table")).getAllByRole("row");
      expect(rows[1]).toHaveTextContent("Fora do estoque");
      expect(rows[1]).toHaveTextContent("Corrigido");
      expect(rows[1]).toHaveTextContent("Avulsa");
    });

    it("pages with the pager of the shared table and asks for the next page", async () => {
      const served = serveTickets(() => [posted], { total: 87 });
      const spy = urlUpdates();
      renderPage(<TicketsPage />, { onUrlUpdate: spy });

      await screen.findByRole("table");
      expect(screen.getByText("1–20 de 87")).toBeInTheDocument();
      await userEvent.click(screen.getByRole("button", { name: "Ir para a próxima página" }));
      await waitFor(() => expect(lastQuery(served).get("page")).toBe("2"));
    });
  });

  describe("the row menu", () => {
    async function openMenu(code: string) {
      await userEvent.click(await screen.findByRole("button", { name: `Ações do ticket ${code}` }));
      return screen.findByRole("menu");
    }

    function texts(menu: HTMLElement) {
      return within(menu).getAllByRole("menuitem").map((item) => item.textContent);
    }

    it("offers an owner everything a refused ticket allows, with the removal last", async () => {
      serveTickets(() => [rejected]);
      renderPage(<TicketsPage />);

      const menu = await openMenu("48300");
      expect(texts(menu)).toEqual([
        "Ver ticket",
        "Corrigir",
        "Marcar como avulsa",
        "Relançar no estoque",
        "Ver histórico",
        "Remover",
      ]);
      expect(within(menu).getByRole("menuitem", { name: "Corrigir" })).toHaveAttribute(
        "href",
        "/balanca/tickets/t2/corrigir",
      );
      expect(within(menu).getByRole("menuitem", { name: "Ver histórico" })).toHaveAttribute(
        "href",
        "/auditoria/alteracoes?entidade=ticket&registro=t2",
      );
      expect(within(menu).getByRole("separator")).toBeInTheDocument();
    });

    it("offers the relaunch for a ticket whose launch was undone, and not the undo", async () => {
      serveTickets(() => [reverted]);
      renderPage(<TicketsPage />);

      const menu = await openMenu("48301");
      expect(texts(menu)).toContain("Relançar no estoque");
      expect(texts(menu)).not.toContain("Desfazer lançamento");
      expect(texts(menu)).not.toContain("Ver movimento");
    });

    it("offers 'Desmarcar pesagem avulsa' for an avulsa ticket", async () => {
      serveTickets(() => [aTicket({ id: "t8", scale_code: "48500", stock_status: "skipped", third_party: true })]);
      renderPage(<TicketsPage />);

      expect(texts(await openMenu("48500"))).toContain("Desmarcar pesagem avulsa");
    });

    it("keeps the removal enabled out of the stock and disables the one in the stock with its reason as text", async () => {
      serveTickets(() => [posted, skipped]);
      renderPage(<TicketsPage />);

      const inStock = await openMenu("48213");
      expect(within(inStock).getByRole("menuitem", { name: /Remover/ })).toHaveAttribute("aria-disabled", "true");
      expect(within(inStock).getAllByText("Desfaça o lançamento antes.")).toHaveLength(2);
      await userEvent.keyboard("{Escape}");

      const outside = await openMenu("48302");
      expect(within(outside).getByRole("menuitem", { name: "Remover" })).not.toHaveAttribute("aria-disabled", "true");
    });

    it("undoes a launch from the row, toasts, and reads the list, the count, and the summary of the bell again", async () => {
      let counts = 0;
      let lists = 0;
      let summaries = 0;
      const success = vi.spyOn(notify, "success");
      server.use(
        http.get("/scale-reviews/summary", ({ response }) => {
          summaries += 1;
          return response(200).json({ data: aScaleReviewSummary() });
        }),
        http.get("/tickets", ({ request, response }) => {
          const query = new URL(request.url).searchParams;
          if (query.get("possible_duplicate") === "true") {
            counts += 1;
            return response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 0 } });
          }
          lists += 1;
          return response(200).json({ data: [posted], meta: { page: 1, per_page: 20, total: 1 } });
        }),
        http.post("/tickets/{id}/revert", ({ response }) =>
          response(200).json({ data: { ...posted, stock_status: "reversal_requested" } satisfies Ticket }),
        ),
      );
      renderPage(<TicketsPage />);

      await userEvent.click(within(await openMenu("48213")).getByRole("menuitem", { name: "Desfazer lançamento" }));
      const dialog = await screen.findByRole("alertdialog", { name: "Desfazer o lançamento do ticket 48213?" });
      const before = { counts, lists, summaries };
      await confirmUndo(dialog);

      await waitFor(() => expect(success).toHaveBeenCalledWith("Desfazendo o lançamento no estoque."));
      await waitFor(() => expect(lists).toBeGreaterThan(before.lists));
      await waitFor(() => expect(counts).toBeGreaterThan(before.counts));
      await waitFor(() => expect(summaries).toBeGreaterThan(before.summaries));
    });

    it("relaunches from the row and toasts what the stock answered", async () => {
      const success = vi.spyOn(notify, "success");
      serveTickets(() => [reverted]);
      const bodies: unknown[] = [];
      server.use(
        http.post("/tickets/{id}/repost", async ({ request, response }) => {
          bodies.push(await request.json());
          return response(200).json({ data: { ...reverted, stock_status: "awaiting_links" } });
        }),
      );
      renderPage(<TicketsPage />);

      await userEvent.click(within(await openMenu("48301")).getByRole("menuitem", { name: "Relançar no estoque" }));
      const dialog = await screen.findByRole("dialog", { name: "Relançar o ticket 48301 no estoque?" });
      await userEvent.click(within(dialog).getByRole("button", { name: "Relançar no estoque" }));

      await waitFor(() => expect(success).toHaveBeenCalledWith("O ticket está aguardando vínculo."));
      expect(bodies).toHaveLength(1);
    });

    it("removes a ticket from the row, toasts, and sends the focus to the heading", async () => {
      const success = vi.spyOn(notify, "success");
      serveTickets(() => [skipped]);
      server.use(http.delete("/tickets/{id}", ({ response }) => response(200).json({ data: skipped })));
      renderPage(<TicketsPage />);

      await userEvent.click(within(await openMenu("48302")).getByRole("menuitem", { name: "Remover" }));
      const dialog = await screen.findByRole("alertdialog", { name: "Remover o ticket 48302?" });
      expect(dialog).toHaveTextContent(
        "Ele sai da lista de tickets e nunca entra no estoque. A balança não consegue enviá-lo de novo. Esta ação não pode ser desfeita.",
      );
      await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Pesagem repetida");
      await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

      await waitFor(() => expect(success).toHaveBeenCalledWith("Ticket removido."));
      await waitFor(() => expect(screen.getByRole("heading", { level: 1, name: "Tickets" })).toHaveFocus());
    });

    it("asks for the reason before removing and sends it", async () => {
      serveTickets(() => [skipped]);
      const bodies: unknown[] = [];
      server.use(
        http.delete("/tickets/{id}", async ({ request, response }) => {
          bodies.push(await request.json());
          return response(200).json({ data: skipped });
        }),
      );
      renderPage(<TicketsPage />);

      await userEvent.click(within(await openMenu("48302")).getByRole("menuitem", { name: "Remover" }));
      const dialog = await screen.findByRole("alertdialog", { name: "Remover o ticket 48302?" });
      await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
      expect(await within(dialog).findByText("Informe o motivo.")).toBeInTheDocument();
      expect(bodies).toEqual([]);

      await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Pesagem repetida");
      await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));
      await waitFor(() => expect(bodies).toEqual([{ reason: "Pesagem repetida" }]));
    });

    it("shows only the removed tickets with who, when and why, and only the history to open", async () => {
      const served = serveTickets(() => [
        {
          ...skipped,
          deleted_at: "2026-12-29T13:00:00Z",
          removal: { reason: "Pesagem repetida", user_id: "u1", user_name: "Ana Souza" },
        },
      ]);
      renderPage(<TicketsPage />, { searchParams: "?removidos=true" });

      expect(await screen.findByText(/^Removido por Ana Souza em .*Motivo: Pesagem repetida$/)).toBeInTheDocument();
      expect(lastQuery(served).get("removed")).toBe("true");
      expect(screen.queryByRole("link", { name: "48302" })).not.toBeInTheDocument();
      expect(texts(await openMenu("48302"))).toEqual(["Ver histórico"]);
    });

    it("shows the API's message inside the removal dialog when the ticket entered the stock", async () => {
      serveTickets(() => [skipped]);
      server.use(
        http.delete("/tickets/{id}", ({ response }) =>
          response(422).json(
            errorBody("ticket_in_stock", "Desfaça o lançamento do ticket no estoque antes de removê-lo."),
          ),
        ),
      );
      renderPage(<TicketsPage />);

      await userEvent.click(within(await openMenu("48302")).getByRole("menuitem", { name: "Remover" }));
      const dialog = await screen.findByRole("alertdialog");
      await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Pesagem repetida");
      await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

      expect(
        await within(dialog).findByText("Desfaça o lançamento do ticket no estoque antes de removê-lo."),
      ).toBeInTheDocument();
    });

    it("says the ticket is gone when marking one that was removed meanwhile", async () => {
      const error = vi.spyOn(notify, "error");
      serveTickets(() => [rejected]);
      server.use(
        http.patch("/tickets/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
      );
      renderPage(<TicketsPage />);

      await userEvent.click(within(await openMenu("48300")).getByRole("menuitem", { name: "Marcar como avulsa" }));
      const dialog = await screen.findByRole("dialog");
      await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo da correção" }), "Terceiro");
      await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como avulsa" }));

      await waitFor(() => expect(error).toHaveBeenCalledWith("Esse ticket não existe mais."));
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    });

    it("returns the focus to the row's menu button after a dialog is cancelled", async () => {
      serveTickets(() => [reverted]);
      renderPage(<TicketsPage />);

      await userEvent.click(within(await openMenu("48301")).getByRole("menuitem", { name: "Relançar no estoque" }));
      const dialog = await screen.findByRole("dialog");
      await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));

      await waitFor(() => expect(screen.getByRole("button", { name: "Ações do ticket 48301" })).toHaveFocus());
    });
  });

  describe("«Não lançar» in the list", () => {
    const waiting = anOwnExitTicket({
      id: "t91",
      scale_code: "48901",
      stock_status: "rejected",
      stock_rejection: "possible_duplicate",
    });
    const marked = anOwnExitTicket({ id: "t92", scale_code: "48902", stock_status: "skipped", do_not_post: aDoNotPost() });
    const undone = anOwnExitTicket({ id: "t93", scale_code: "48903" });
    const inStock = anOwnExitTicket({ id: "t94", scale_code: "48904", stock_status: "posted" });

    async function menuOf(code: string) {
      await userEvent.click(await screen.findByRole("button", { name: `Ações do ticket ${code}` }));
      const menu = await screen.findByRole("menu");
      const items = within(menu)
        .getAllByRole("menuitem")
        .map((item) => item.textContent);
      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());
      return items;
    }

    it("names both situations and offers the marking in the row menu, except in the stock", async () => {
      serveTickets(() => [waiting, marked, undone, inStock]);
      renderPage(<TicketsPage />);

      const rows = within(await screen.findByRole("table")).getAllByRole("row");
      expect(rows[1]).toHaveTextContent("Conferir duplicado");
      expect(rows[1]).not.toHaveTextContent("Recusado");
      expect(rows[2]).toHaveTextContent("Não lançado");
      expect(rows[2]).not.toHaveTextContent("Fora do estoque");

      expect(await menuOf("48901")).toContain("Não lançar");
      expect(await menuOf("48902")).not.toContain("Não lançar");
      expect(await menuOf("48903")).toContain("Não lançar");
      expect(await menuOf("48904")).not.toContain("Não lançar");
    });

    it.each([
      ["conferir_duplicado", { possible_duplicate: "true", awaiting_month: null, do_not_post: null, stock_status: null, manual_approval: null }],
      ["nao_lancado", { possible_duplicate: null, awaiting_month: null, do_not_post: "true", stock_status: null, manual_approval: null }],
      ["esperando_aprovacao", { possible_duplicate: null, awaiting_month: null, do_not_post: null, stock_status: null, manual_approval: "waiting" }],
      ["aprovacao_recusada", { possible_duplicate: null, awaiting_month: null, do_not_post: null, stock_status: null, manual_approval: "refused" }],
      ["rejected", { possible_duplicate: "false", awaiting_month: "false", do_not_post: null, stock_status: "rejected", manual_approval: "none" }],
      ["skipped", { possible_duplicate: null, awaiting_month: null, do_not_post: "false", stock_status: "skipped", manual_approval: null }],
    ])("sends the filter of %s", async (situacao, expected) => {
      const served = serveTickets(() => [undone]);
      renderPage(<TicketsPage />, { searchParams: `?situacao=${situacao}&periodo=todos` });

      await screen.findByRole("table");
      const query = lastQuery(served);
      expect({
        possible_duplicate: query.get("possible_duplicate"),
        awaiting_month: query.get("awaiting_month"),
        do_not_post: query.get("do_not_post"),
        stock_status: query.get("stock_status"),
        manual_approval: query.get("manual_approval"),
      }).toEqual(expected);
    });

    it("tells the removal of a ticket marked while the dialog is open that the exit stays", async () => {
      let row = undone;
      serveTickets(() => [row]);
      const { queryClient } = renderPage(<TicketsPage />);

      await userEvent.click(await screen.findByRole("button", { name: "Ações do ticket 48903" }));
      await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
      const dialog = await screen.findByRole("alertdialog", { name: "Remover o ticket 48903?" });
      expect(dialog).not.toHaveTextContent("A saída digitada continua");

      row = { ...undone, stock_status: "skipped", do_not_post: aDoNotPost() };
      await queryClient.invalidateQueries({ queryKey: ticketKeys.lists() });
      await waitFor(() =>
        expect(dialog).toHaveTextContent("A saída digitada continua e fica livre para outro ticket."),
      );
    });

    it("says there is no marked ticket", async () => {
      serveTickets(() => []);
      renderPage(<TicketsPage />, { searchParams: "?situacao=nao_lancado&periodo=todos" });
      expect(await screen.findByText("Nenhum ticket marcado «Não lançar».")).toBeInTheDocument();
    });

    it("counts the possible duplicates in the attention strip", async () => {
      serveTickets(() => [waiting], { duplicates: 1 });
      renderPage(<TicketsPage />);
      expect(await screen.findByText("1 ticket pode ser duplicado. Confira antes de lançar.")).toBeInTheDocument();
    });
  });

  describe("on a phone", () => {
    beforeEach(() => setViewportWidth(360));

    it("keeps only the search inline and the filters in a sheet counted on its button", async () => {
      serveTickets(() => [posted]);
      renderPage(<TicketsPage />, { searchParams: "?sentido=inbound&corrigido=true" });

      await screen.findByRole("list", { name: "Lista de tickets da balança" });
      expect(screen.getByRole("textbox", { name: "Buscar tickets" })).toBeInTheDocument();
      expect(screen.queryByRole("combobox", { name: "Sentido: Saída" })).not.toBeInTheDocument();
      expect(screen.getByRole("button", { name: "Filtros (2)" })).toBeInTheDocument();
    });

    it("keeps the Período in the sheet draft: closing without Aplicar sends no new request", async () => {
      const served = serveTickets(() => [posted]);
      renderPage(<TicketsPage />);

      await screen.findByRole("list", { name: "Lista de tickets da balança" });
      await userEvent.click(screen.getByRole("button", { name: "Filtros" }));
      const sheet = await screen.findByRole("dialog", { name: "Filtros" });
      const before = served.queries.length;
      const from = lastQuery(served).get("from");
      await userEvent.click(within(sheet).getByRole("button", { name: /^Período/ }));
      await userEvent.click(await screen.findByRole("radio", { name: "Hoje" }));
      await userEvent.keyboard("{Escape}");

      await waitFor(() => expect(screen.queryByRole("dialog", { name: "Filtros" })).not.toBeInTheDocument());
      expect(served.queries.length).toBe(before);
      expect(lastQuery(served).get("from")).toBe(from);
    });

    it("lists the seven filters in the sheet and applies them together", async () => {
      const served = serveTickets(() => [posted]);
      renderPage(<TicketsPage />);

      await screen.findByRole("list", { name: "Lista de tickets da balança" });
      await userEvent.click(screen.getByRole("button", { name: "Filtros" }));
      const sheet = await screen.findByRole("dialog", { name: "Filtros" });
      for (const name of [
        "Situação: Todas",
        "Sentido: Todos",
        "Balança: Todas",
        "Pesagem avulsa: Todas",
        "Correção: Todos",
      ]) {
        expect(within(sheet).getByRole("combobox", { name })).toBeInTheDocument();
      }
      expect(within(sheet).getByText(/Produto/)).toBeInTheDocument();
      expect(within(sheet).getByText(/Parceiro/)).toBeInTheDocument();

      await userEvent.click(within(sheet).getByRole("combobox", { name: "Situação: Todas" }));
      await userEvent.click(await screen.findByRole("option", { name: "Recusado pelo estoque" }));
      await userEvent.click(within(sheet).getByRole("button", { name: "Aplicar" }));

      await waitFor(() => expect(lastQuery(served).get("stock_status")).toBe("rejected"));
      expect(lastQuery(served).get("possible_duplicate")).toBe("false");
      expect(screen.getByRole("button", { name: "Filtros (1)" })).toBeInTheDocument();
    });

    it("shows the scale's name last, only when the company has more than one scale", async () => {
      serveTickets(() => [posted]);
      const first = renderPage(<TicketsPage />);
      const many = await screen.findByRole("list", { name: "Lista de tickets da balança" });
      expect(many).toHaveTextContent("Balança da matriz");
      first.unmount();

      serveScales([aScale()]);
      serveTickets(() => [posted]);
      renderPage(<TicketsPage />);
      const one = await screen.findByRole("list", { name: "Lista de tickets da balança" });
      expect(one).not.toHaveTextContent("Balança da matriz");
    });

    it("shows the situation and the marks last in the list item, with the actions button at the top", async () => {
      serveTickets(() => [posted]);
      renderPage(<TicketsPage />);

      const list = await screen.findByRole("list", { name: "Lista de tickets da balança" });
      const item = within(list).getAllByRole("listitem")[0];
      expect(within(item).getByRole("button", { name: "Ações do ticket 48213" })).toBeInTheDocument();
      expect(item).toHaveTextContent("14/10/2026 09:12 · ABC1D23");
      expect(item).toHaveTextContent("No estoque");
      expect(item).toHaveTextContent("Corrigido");
    });

    it("shows five skeleton rows on a phone while the first load runs", async () => {
      server.use(
        http.get("/tickets", async ({ request, response }) => {
          const query = new URL(request.url).searchParams;
          await delay(300);
          return response(200).json({
            data: query.get("per_page") === "1" ? [] : [posted],
            meta: { page: 1, per_page: Number(query.get("per_page")), total: 0 },
          });
        }),
      );
      renderPage(<TicketsPage />);

      const rows = screen.getAllByTestId("loading-row");
      expect(rows).toHaveLength(8);
      expect(rows.filter((row) => row.className.includes("max-md:hidden"))).toHaveLength(3);
    });
  });
});
