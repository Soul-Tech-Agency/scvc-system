import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  TICKET_ID,
  aTicket,
  aTicketParticipant,
  aTicketProduct,
  anOwnExitTicket,
  type TicketFixture,
} from "../test/factories";
import { NOT_FOUND, renderPage } from "../test/helpers";
import { RefusedLoadsPage } from "./refused-loads-page";

type LoadData = components["schemas"]["RefusedTicketData"];
type TicketData = components["schemas"]["TicketData"];

const flag = vi.hoisted(() => ({ many: true }));
const wait = vi.hoisted(() => ({ intervalMs: 10, maxTries: 500 }));

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.mock("@/lib/wait-window", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/lib/wait-window")>()),
  SCHEDULED_JOB_WINDOW: wait,
}));
vi.mock("../lib/refused-loads", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/refused-loads")>()),
  get REPOST_MANY_ACTIVE() {
    return flag.many;
  },
}));

vi.setConfig({ testTimeout: 30_000 });

const TITLE = "Cargas recusadas pelo estoque";
const MAY_COME_BACK =
  "Uma carga recém-relançada só volta aqui se o estoque recusar de novo. As excluídas na balança não aparecem aqui.";
const REFUSED_AGAIN = { stock_status: "rejected", stock_rejection: "insufficient_stock" } as const;
const OLD_RULE = "o estoque da companhia não podia ficar negativo (regra antiga).";
const LEFT_OUT = "Confira se nenhuma foi deixada de fora no fechamento da safra.";
const soja = aTicketProduct({ product_id: "01960000-0000-7000-8000-0000000000d9", product_name: "Soja" });

function aLoad({ ticket, ...load }: Partial<Omit<LoadData, "ticket">> & { ticket?: TicketFixture } = {}): LoadData {
  return {
    ticket: anOwnExitTicket({ ...REFUSED_AGAIN, ...ticket }),
    can_repost: true,
    repost_blocker: null,
    balance_kg: "9000",
    balance_after_kg: "-8460",
    balance_harvests: [{ harvest_id: null, harvest_name: null }],
    ...load,
  };
}

function anEntry(): LoadData {
  return aLoad({
    balance_after_kg: "26460",
    ticket: { direction: "inbound", participants: [aTicketParticipant()] },
  });
}

function serveStock(loads: readonly LoadData[], { total }: { total?: number } = {}) {
  const tickets = new Map(loads.map(({ ticket }) => [ticket.id, ticket]));
  const change = (id: string, changes: Partial<TicketData>): TicketData => {
    const next = { ...aTicket({ id }), ...tickets.get(id), ...changes };
    tickets.set(id, next);
    return next;
  };
  const stock = {
    queries: [] as string[],
    sent: [] as string[],
    bodies: [] as unknown[],
    reply: { stock_status: "requested", stock_rejection: null } as Partial<TicketData>,
    change,
  };
  server.use(
    http.get("/tickets/refused", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      stock.queries.push(query.toString());
      const data = loads.flatMap((load) => {
        const ticket = tickets.get(load.ticket.id);
        return ticket?.stock_status === "rejected" ? [{ ...load, ticket }] : [];
      });
      return response(200).json({
        data,
        meta: { page: Number(query.get("page")), per_page: Number(query.get("per_page")), total: total ?? data.length },
      });
    }),
    http.get("/tickets/{id}", ({ params, response }) => {
      const ticket = tickets.get(params.id);
      return ticket ? response(200).json({ data: ticket }) : response(404).json(NOT_FOUND);
    }),
    http.post("/tickets/{id}/repost", async ({ params, request, response }) => {
      stock.bodies.push(await request.json());
      const data = change(params.id, stock.reply);
      stock.sent.push(params.id);
      return response(200).json({ data });
    }),
  );
  return stock;
}

async function askToRepost(code: string) {
  await userEvent.click(await screen.findByRole("button", { name: `Relançar o ticket ${code}` }));
  return screen.findByRole("alertdialog", { name: `Relançar o ticket ${code} no estoque?` });
}

async function repost(code: string) {
  await userEvent.click(within(await askToRepost(code)).getByRole("button", { name: "Relançar" }));
  await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
}

beforeEach(() => {
  resetNavigation();
  flag.many = true;
  wait.maxTries = 500;
});

describe("RefusedLoadsPage", () => {
  it("shows each load with the reason in the past, the balance today and the balance after it", async () => {
    const stock = serveStock([aLoad()]);
    const { container } = renderPage(<RefusedLoadsPage />);

    const table = await screen.findByRole("table", { name: TITLE });
    const row = within(table).getAllByRole("row")[1];
    expect(within(row).getByRole("link", { name: "48213" })).toHaveAttribute("href", `/balanca/tickets/${TICKET_ID}`);
    expect(row).toHaveTextContent("Saída");
    expect(row).toHaveTextContent("14/10/2026 09:12");
    expect(row).toHaveTextContent("Milho");
    expect(row).toHaveTextContent("Estoque da companhia");
    expect(row).toHaveTextContent("17.460 kg");
    expect(row).toHaveTextContent(`Quando foi recusada: ${OLD_RULE}`);
    expect(row).toHaveTextContent(/Saldo hoje: ?9\.000 kg/);
    expect(row).toHaveTextContent(/Depois, só esta: ?negativo −8\.460 kg/);
    expect(row).toHaveTextContent("Sem safra");
    expect(screen.getByRole("heading", { level: 1, name: TITLE })).toBeInTheDocument();
    expect(screen.getByText("1 carga que ainda não entrou no estoque")).toBeInTheDocument();
    expect(
      screen.getByText("“Depois, só esta” não soma as outras cargas. Relance da mais antiga à mais nova."),
    ).toBeInTheDocument();
    expect(within(row).getByRole("checkbox", { name: "Marcar o ticket 48213" })).not.toBeChecked();
    expect(screen.queryByRole("heading", { name: "De mês fechado" })).not.toBeInTheDocument();
    expect(stock.queries).toEqual(["page=1&per_page=100"]);
    expect(stock.sent).toEqual([]);
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("sends to the note, not to the repost, the load whose note has a purchase, and leaves it out of the many", async () => {
    const other = "01960000-0000-7000-8000-00000000e0a1";
    const held = anEntry();
    serveStock([
      { ...held, ticket: { ...held.ticket, stock_rejection: "ticket_note_has_purchase" } },
      aLoad({ ticket: { id: other, scale_code: "48214" } }),
    ]);
    renderPage(<RefusedLoadsPage />);

    const row = (await screen.findByRole("link", { name: "48213" })).closest("tr") as HTMLElement;
    expect(row).toHaveTextContent("Quando foi recusada: a nota do ticket já tinha uma compra de insumos, que dá entrada no estoque.");
    expect(row).toHaveTextContent(
      "Desligue a nota do ticket (na página da nota, “Mais ações” e “Desligar do ticket”). Com a nota desligada, relance o ticket na página dele.",
    );
    expect(row).not.toHaveTextContent("código");
    expect(within(row).getByRole("link", { name: "Abrir ticket 48213" })).toHaveAttribute(
      "href",
      `/balanca/tickets/${TICKET_ID}`,
    );
    expect(within(row).queryByRole("button", { name: /^Relançar/ })).not.toBeInTheDocument();
    expect(within(row).queryByRole("checkbox")).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Marcar todas" }));
    expect(screen.getByRole("checkbox", { name: "Marcar o ticket 48214" })).toBeChecked();
    expect(screen.getByRole("button", { name: "Relançar 1 marcada" })).toBeEnabled();
  });

  it("sends who can't edit notes to who can, when the note has a purchase", async () => {
    const held = anEntry();
    serveStock([{ ...held, ticket: { ...held.ticket, stock_rejection: "ticket_note_has_purchase" } }]);
    renderPage(<RefusedLoadsPage />, { membership: restrictedTo("ticket:read", "ticket:update", "invoice:read") });

    expect(
      await screen.findByText(
        "Peça a quem pode editar notas para desligar a nota do ticket. Com a nota desligada, relance o ticket na página dele.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Desligar do ticket/)).not.toBeInTheDocument();
  });

  it("asks nothing without ticket:read and shows the forbidden state when the API refuses", async () => {
    const stock = serveStock([aLoad()]);
    const { unmount } = renderPage(<RefusedLoadsPage />, { membership: restrictedTo("stock_balance:read") });
    expect(screen.getByText("Sem permissão para ver esta página")).toBeInTheDocument();
    expect(stock.queries).toEqual([]);
    unmount();

    server.use(
      http.get("/tickets/refused", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<RefusedLoadsPage />);
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("says that nothing is waiting, with the way to the tickets the bell may still count", async () => {
    serveStock([]);
    renderPage(<RefusedLoadsPage />);

    expect(await screen.findByRole("heading", { name: "Nenhuma carga recusada agora" })).toBeInTheDocument();
    expect(screen.getByText(MAY_COME_BACK)).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Cargas marcadas" })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver tickets" })).toHaveAttribute(
      "href",
      "/balanca/tickets?situacao=rejected&periodo=todos",
    );
    expect(screen.queryByText(/Relance da mais antiga/)).not.toBeInTheDocument();
  });

  it("shows the API's message and tries again", async () => {
    server.use(
      http.get("/tickets/refused", ({ response }) =>
        response(500).json(errorBody("internal", "Algo deu errado. Tente novamente.")),
      ),
    );
    renderPage(<RefusedLoadsPage />);
    const retry = await screen.findByRole("button", { name: "Tentar de novo" });
    expect(screen.getByRole("status")).toHaveTextContent("Algo deu errado. Tente novamente.");

    serveStock([aLoad()]);
    await userEvent.click(retry);
    expect(await screen.findByRole("link", { name: "48213" })).toBeInTheDocument();
  });

  it("hides the balances from who can't see them and still posts", async () => {
    const stock = serveStock([aLoad({ balance_kg: null, balance_after_kg: null, balance_harvests: null })]);
    renderPage(<RefusedLoadsPage />, { membership: restrictedTo("ticket:read", "ticket:update") });

    expect(
      await screen.findByText("Você não tem permissão para ver os saldos. Relance da mais antiga à mais nova."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("columnheader", { name: "Saldo" })).not.toBeInTheDocument();
    expect(screen.queryByText("Saldo hoje:")).not.toBeInTheDocument();
    expect(await askToRepost("48213")).not.toHaveTextContent("Saldo hoje");
    await userEvent.click(screen.getByRole("button", { name: "Relançar" }));
    await waitFor(() => expect(stock.sent).toEqual([TICKET_ID]));
  });

  it("offers no button to who can't correct tickets", async () => {
    serveStock([aLoad()]);
    renderPage(<RefusedLoadsPage />, { membership: restrictedTo("ticket:read", "stock_balance:read") });

    expect(await screen.findByText(/Peça a quem pode corrigir tickets para relançar\.$/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Relançar/ })).not.toBeInTheDocument();
  });

  it("asks one page at a time and says when older loads are in the next one", async () => {
    const stock = serveStock([aLoad()], { total: 230 });
    renderPage(<RefusedLoadsPage />, { searchParams: "?pagina=2" });

    const older = /Há cargas mais antigas na próxima página\. Relance essas primeiro\.$/;
    expect(await screen.findByText(older)).toBeInTheDocument();
    expect(stock.queries).toEqual(["page=2&per_page=100"]);
    await userEvent.click(screen.getByRole("button", { name: "Ir para a próxima página" }));
    await waitFor(() => expect(stock.queries).toEqual(["page=2&per_page=100", "page=3&per_page=100"]));
    await waitFor(() => expect(screen.queryByText(older)).not.toBeInTheDocument());
  });

  it("shows the loads as cards on a phone", async () => {
    setViewportWidth(320);
    serveStock([aLoad()]);
    const { container } = renderPage(<RefusedLoadsPage />);

    const list = await screen.findByRole("list", { name: TITLE });
    expect(list).toHaveTextContent("Milho · Estoque da companhia · 17.460 kg");
    expect(list).toHaveTextContent(/Depois, só esta: ?negativo −8\.460 kg/);
    expect(within(list).getByRole("button", { name: "Relançar o ticket 48213" })).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});

describe("loads that can't be posted now", () => {
  it.each([
    [
      "insufficient_stock",
      "Hoje o estoque recusaria de novo: falta saldo. Registre no estoque a entrada que faltou e depois relance.",
    ],
    ["awaiting_links", "Confira o produto e o produtor, vincule ou corrija, e relance."],
    ["ticket_not_for_stock", "Este ticket não vai ao estoque como está: confira o produto e o peso."],
    [
      "application_required",
      "Defensivo e fertilizante da fazenda só saem por uma aplicação no talhão, ou com o comprador vinculado no ticket.",
    ],
    ["ticket_removed_at_scale", "Excluído na balança. Decida a exclusão antes de relançar."],
    [
      "harvest_not_found",
      "A safra escolhida não existe mais ou é de outra cultura. Abra o ticket e relance com outra safra.",
    ],
    [
      "product_not_found",
      "O produto vinculado não existe mais no estoque. Vincule o código da balança a outro produto e relance o ticket.",
    ],
    ["a_code_of_tomorrow", "Não dá para relançar agora. Abra o ticket para ver o motivo."],
    [null, "Não dá para relançar agora. Abra o ticket para ver o motivo."],
  ])("says what to do next: %s", async (repost_blocker, text) => {
    serveStock([aLoad({ can_repost: false, repost_blocker })]);
    renderPage(<RefusedLoadsPage />);

    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Abrir ticket 48213" })).toHaveAttribute(
      "href",
      `/balanca/tickets/${TICKET_ID}`,
    );
    expect(screen.queryByRole("button", { name: /Relançar/ })).not.toBeInTheDocument();
  });

  it("sends who can't post in the stock to someone who can", async () => {
    serveStock([aLoad({ can_repost: false, repost_blocker: "insufficient_stock" })]);
    const scale = renderPage(<RefusedLoadsPage />, { membership: restrictedTo("ticket:read", "ticket:update") });
    expect(
      await screen.findByText(
        "Hoje o estoque recusaria de novo: falta saldo. Peça a quem lança no estoque a entrada que faltou; depois relance.",
      ),
    ).toBeInTheDocument();
    scale.unmount();

    for (const permission of ["stock_entry_exit:create", "movement:create"]) {
      const page = renderPage(<RefusedLoadsPage />, {
        membership: restrictedTo("ticket:read", "ticket:update", permission),
      });
      expect(await screen.findByText(/Registre no estoque a entrada que faltou e depois relance\./)).toBeInTheDocument();
      page.unmount();
    }
  });

  it("names the ticket that may be the same load", async () => {
    serveStock([
      aLoad({
        can_repost: false,
        repost_blocker: "possible_duplicate",
        ticket: {
          possible_duplicates: [
            { ticket_id: "t9", scale_code: "48199", do_not_post: false, removed_at_scale: false },
          ],
        },
      }),
    ]);
    renderPage(<RefusedLoadsPage />);

    expect(
      await screen.findByText(
        "Possível duplicado do ticket 48199, do mesmo caminhão e dia, já no estoque. Confira antes de lançar.",
      ),
    ).toBeInTheDocument();
  });

  it("sends who sees a held ticket to the deletion that decides it", async () => {
    serveStock([
      aLoad({
        can_repost: false,
        repost_blocker: "old_ticket_in_review",
        ticket: { old_ticket_in_review: { ticket_id: "t8", scale_code: "48100" } },
      }),
    ]);
    renderPage(<RefusedLoadsPage />);

    expect(
      await screen.findByText(
        "Este ticket pode ser o refeito do ticket 48100, excluído na balança. Enquanto ninguém decidir o 48100 em “Exclusões”, este não entra no estoque.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Abrir Exclusões" })).toHaveAttribute(
      "href",
      "/balanca/revisao?aba=exclusoes",
    );
    expect(screen.queryByRole("button", { name: /Relançar/ })).not.toBeInTheDocument();
  });

  it("works with the answer of a server from before the newer fields", async () => {
    const { ticket, can_repost, balance_kg, balance_after_kg } = aLoad({ can_repost: false });
    const old = { ticket, can_repost, balance_kg, balance_after_kg } as LoadData;
    serveStock([old, { ...old, can_repost: true, ticket: { ...ticket, id: "t2", scale_code: "48212" } }]);
    renderPage(<RefusedLoadsPage />);

    expect(
      await screen.findByText("Não dá para relançar agora. Abra o ticket para ver o motivo."),
    ).toBeInTheDocument();
    expect(await askToRepost("48212")).toHaveTextContent("Saldo hoje: 9.000 kg. Depois, só com esta: −8.460 kg.");
  });
});

describe("loads of a closed month", () => {
  const closed = aLoad({
    can_repost: false,
    repost_blocker: "insufficient_stock",
    ticket: { closed_month: "2026-09" },
  });

  it("shows them apart, with the month as the reason, and still lets one be sent to wait", async () => {
    const stock = serveStock([aLoad({ ticket: { id: "t2", scale_code: "48212" } }), closed]);
    renderPage(<RefusedLoadsPage />);

    const section = await screen.findByRole("region", { name: "De mês fechado" });
    expect(section).toHaveTextContent(
      "O estoque só recebe estas cargas depois que o mês for reaberto. Reabra o mês para lançar.",
    );
    const table = within(section).getByRole("table", { name: `${TITLE}, de mês fechado` });
    expect(table).toHaveTextContent("O mês 09/2026 está fechado. Um dono precisa reabrir o mês.");
    expect(table).not.toHaveTextContent("Hoje o estoque recusaria de novo");
    expect(within(screen.getByRole("table", { name: TITLE })).getAllByRole("link", { name: /^\d+$/ })).toHaveLength(1);

    const dialog = await askToRepost("48213");
    expect(dialog).toHaveTextContent(
      "O mês 09/2026 está fechado. Se você relançar agora, o ticket espera e entra sozinho quando o mês for reaberto.",
    );
    expect(dialog).toHaveTextContent("Se ainda faltar saldo nesse dia, o estoque recusa de novo.");
    const info = vi.spyOn(notify, "info");
    await userEvent.click(within(dialog).getByRole("button", { name: "Relançar" }));
    await waitFor(() => expect(stock.sent).toEqual([TICKET_ID]));
    stock.change(TICKET_ID, { stock_status: "rejected", stock_rejection: "period_closed" });
    await waitFor(() =>
      expect(info).toHaveBeenCalledWith("Ticket 48213 espera o mês reabrir e entra sozinho."),
    );
    expect(await screen.findByText(/Quando o mês for reaberto, ele entra sozinho\.$/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Relançar o ticket 48213" })).not.toBeInTheDocument();
  });

  it("says that the rest is of a closed month, and who reopens it", async () => {
    serveStock([closed]);
    renderPage(<RefusedLoadsPage />, {
      membership: restrictedTo("ticket:read", "ticket:update", "stock_balance:read"),
    });

    expect(
      await screen.findByRole("heading", { name: "Nenhuma carga para corrigir nesta página" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "De mês fechado" })).toHaveTextContent("Só um dono pode reabrir o mês.");
  });
});

describe("posting one load again", () => {
  it("says what will happen, posts, and tells the stock's answer", async () => {
    const stock = serveStock([aLoad()]);
    const success = vi.spyOn(notify, "success");
    renderPage(<RefusedLoadsPage />);

    const dialog = await askToRepost("48213");
    expect(dialog).toHaveTextContent(
      "Vai para o estoque: a saída de 17.460 kg de Milho (Estoque da companhia).",
    );
    expect(dialog).toHaveTextContent("Saldo hoje: 9.000 kg. Depois, só com esta: −8.460 kg.");
    expect(dialog).toHaveTextContent("O estoque da companhia pode ficar negativo, e a carga vira venda.");
    expect(dialog).toHaveTextContent(
      "Já lançou esta carga à mão como saída no Estoque? Se sim, não relance: use “Não lançar” no ticket, senão ela conta duas vezes.",
    );
    expect(within(dialog).getByRole("link", { name: "Abrir ticket 48213" })).toBeInTheDocument();
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
    expect(stock.sent).toEqual([]);

    await userEvent.click(within(dialog).getByRole("button", { name: "Relançar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Ticket 48213 enviado ao estoque."));
    expect(stock.sent).toEqual([TICKET_ID]);
    expect(stock.bodies).toEqual([{}]);
    await waitFor(() => expect(screen.getByRole("heading", { level: 1, name: TITLE })).toHaveFocus());
    expect(await screen.findByText("Esperando a resposta do estoque sobre o ticket 48213.")).toBeInTheDocument();
    expect(await screen.findByRole("heading", { name: "Nenhuma outra carga recusada" })).toBeInTheDocument();

    stock.change(TICKET_ID, { stock_status: "posted" });
    await waitFor(() => expect(success).toHaveBeenLastCalledWith("Ticket 48213 foi lançado no estoque."));
    expect(await screen.findByRole("heading", { name: "Nenhuma carga recusada agora" })).toBeInTheDocument();
  });

  it("asks whether an entry was already typed by hand too", async () => {
    serveStock([anEntry()]);
    renderPage(<RefusedLoadsPage />);

    const dialog = await askToRepost("48213");
    expect(dialog).toHaveTextContent("Vai para o estoque: a entrada de 17.460 kg de Milho (João da Silva).");
    expect(dialog).not.toHaveTextContent("vira venda");
    expect(dialog).toHaveTextContent(
      "Já lançou esta carga à mão como entrada no Estoque? Se sim, não relance, senão ela conta duas vezes.",
    );
  });

  it("names the harvests an exit takes from, in order", async () => {
    serveStock([
      aLoad({
        balance_harvests: [
          { harvest_id: null, harvest_name: null },
          { harvest_id: "h1", harvest_name: "Milho 2026" },
        ],
      }),
    ]);
    renderPage(<RefusedLoadsPage />);

    expect(await screen.findByText("Várias safras")).toBeInTheDocument();
    expect(await askToRepost("48213")).toHaveTextContent("O grão sai nesta ordem: Sem safra, Safra Milho 2026.");
  });

  it("warns when an older load of the same owner and product is still there", async () => {
    serveStock([
      aLoad({ ticket: { id: "t3", scale_code: "48213" } }),
      aLoad({ ticket: { id: "t2", scale_code: "48212", product: soja } }),
      aLoad({ ticket: { id: "t1", scale_code: "48211" } }),
    ]);
    renderPage(<RefusedLoadsPage />);
    const older = "Há uma carga mais antiga deste dono e produto. Relance a mais antiga primeiro.";

    const newest = await askToRepost("48213");
    expect(newest).toHaveTextContent(older);
    await userEvent.click(within(newest).getByRole("button", { name: "Cancelar" }));
    const other = await askToRepost("48212");
    expect(other).not.toHaveTextContent(older);
    await userEvent.click(within(other).getByRole("button", { name: "Cancelar" }));
    expect(await askToRepost("48211")).not.toHaveTextContent(older);
  });

  it("holds the other loads of the same product until the stock answers", async () => {
    const stock = serveStock([
      aLoad({ ticket: { id: "t3", scale_code: "48213", product: soja } }),
      aLoad({ ticket: { id: "t2", scale_code: "48212" } }),
      aLoad({ ticket: { id: "t1", scale_code: "48211" } }),
    ]);
    const error = vi.spyOn(notify, "error");
    renderPage(<RefusedLoadsPage />);

    await repost("48211");
    expect(await screen.findByText("Esperando a resposta do estoque sobre o ticket 48211.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Relançar o ticket 48212" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Relançar o ticket 48213" })).toBeInTheDocument();

    const before = stock.queries.length;
    stock.change("t1", REFUSED_AGAIN);
    await waitFor(() =>
      expect(error).toHaveBeenCalledWith(`Ticket 48211 foi recusado de novo: ${OLD_RULE}`),
    );
    expect(stock.queries.length).toBeGreaterThan(before);
    expect(await screen.findByRole("button", { name: "Relançar o ticket 48212" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Relançar o ticket 48211" })).toBeInTheDocument();
  });

  it("says when the stock takes too long to answer", async () => {
    wait.maxTries = 2;
    serveStock([aLoad()]);
    const info = vi.spyOn(notify, "info");
    renderPage(<RefusedLoadsPage />);

    await repost("48213");
    await waitFor(() =>
      expect(info).toHaveBeenCalledWith("Ticket 48213 ainda sem resposta do estoque. Confira daqui a pouco."),
    );
    expect(await screen.findByText(MAY_COME_BACK)).toBeInTheDocument();
  });

  it("tells at once an answer that isn't the stock's", async () => {
    const stock = serveStock([aLoad()]);
    stock.reply = { stock_status: "awaiting_links", stock_rejection: null };
    const info = vi.spyOn(notify, "info");
    const success = vi.spyOn(notify, "success");
    renderPage(<RefusedLoadsPage />);

    await repost("48213");
    expect(info).toHaveBeenCalledWith("Ticket 48213: Aguardando vínculo.");
    expect(success).not.toHaveBeenCalled();
  });

  it("shows the API's sentence when it refuses and reads the list again", async () => {
    const stock = serveStock([aLoad()]);
    server.use(
      http.post("/tickets/{id}/repost", ({ response }) =>
        response(422).json(errorBody("manual_ticket_harvest_closed", "A safra Soja 2024/25 está fechada.")),
      ),
    );
    renderPage(<RefusedLoadsPage />);

    const dialog = await askToRepost("48213");
    await userEvent.click(within(dialog).getByRole("button", { name: "Relançar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("A safra Soja 2024/25 está fechada.");
    expect(within(dialog).queryByRole("button", { name: "Relançar" })).not.toBeInTheDocument();
    await waitFor(() => expect(stock.queries).toHaveLength(2));
    await userEvent.click(within(dialog).getByRole("button", { name: "Fechar" }));
    expect(await screen.findByRole("button", { name: "Relançar o ticket 48213" })).toBeInTheDocument();
  });

  it.each([
    ["the connection falls", () => Response.error()],
    ["the server takes too long", () => new Response(null, { status: 503 })],
  ])("says that the load may have been sent when %s, and reads the list again", async (_case, lost) => {
    const stock = serveStock([aLoad()]);
    server.use(
      http.post("/tickets/{id}/repost", ({ params, response }) => {
        stock.change(params.id, stock.reply);
        return response.untyped(lost());
      }),
    );
    renderPage(<RefusedLoadsPage />);

    const dialog = await askToRepost("48213");
    await userEvent.click(within(dialog).getByRole("button", { name: "Relançar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Não recebemos a resposta. O ticket pode ter sido enviado: confira na lista antes de relançar.",
    );
    expect(within(dialog).queryByRole("button", { name: "Relançar" })).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Fechar" }));
    expect(await screen.findByText(MAY_COME_BACK)).toBeInTheDocument();
    expect(stock.queries).toHaveLength(2);
  });
});

describe("posting several loads again", () => {
  const three = [
    aLoad({ ticket: { id: "t3", scale_code: "48213" } }),
    aLoad({ ticket: { id: "t2", scale_code: "48212" } }),
    aLoad({ ticket: { id: "t1", scale_code: "48211" } }),
  ];

  async function sendAll() {
    await userEvent.click(await screen.findByRole("button", { name: "Marcar todas" }));
    expect(screen.getByText("3 cargas marcadas")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Relançar 3 marcadas" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Relançar 3 cargas?" });
    expect(dialog).toHaveTextContent(
      "O estoque da companhia pode ficar negativo, e cada saída de grão dele vira venda.",
    );
    expect(dialog).toHaveTextContent(LEFT_OUT);
    expect(dialog).toHaveTextContent(
      "Alguma já foi lançada à mão no Estoque? Desmarque, senão ela conta duas vezes.",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Relançar" }));
    return dialog;
  }

  it("marks nothing while it is switched off", async () => {
    flag.many = false;
    serveStock(three);
    renderPage(<RefusedLoadsPage />);

    expect(await screen.findByRole("button", { name: "Relançar o ticket 48213" })).toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Marcar todas" })).not.toBeInTheDocument();
  });

  it("speaks of the company's stock only when some of its grain is marked", async () => {
    serveStock([
      aLoad({ ticket: { id: "t3", scale_code: "48213", participants: [aTicketParticipant()] } }),
      aLoad({ ticket: { id: "t2", scale_code: "48212", product: aTicketProduct({ product_category: "seed" }) } }),
      anEntry(),
    ]);
    renderPage(<RefusedLoadsPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Marcar todas" }));
    await userEvent.click(screen.getByRole("button", { name: "Relançar 3 marcadas" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Relançar 3 cargas?" });
    expect(dialog).not.toHaveTextContent("vira venda");
    expect(dialog).not.toHaveTextContent(LEFT_OUT);
  });

  it("goes from the oldest to the newest, one at a time, and keeps marked what was refused", async () => {
    const stock = serveStock(three);
    renderPage(<RefusedLoadsPage />);
    const dialog = await sendAll();

    await waitFor(() => expect(stock.sent).toEqual(["t1"]));
    expect(await within(dialog).findByRole("status")).toHaveTextContent("Enviando 1 de 3…");
    stock.change("t1", { stock_status: "posted" });
    await waitFor(() => expect(stock.sent).toEqual(["t1", "t2"]));
    stock.change("t2", REFUSED_AGAIN);
    await waitFor(() => expect(stock.sent).toEqual(["t1", "t2", "t3"]));
    stock.change("t3", { stock_status: "posted" });

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    const bar = screen.getByRole("region", { name: "Cargas marcadas" });
    expect(within(bar).getAllByRole("listitem").map((line) => line.textContent)).toEqual([
      "Ticket 48211 foi lançado no estoque.",
      `Ticket 48212 foi recusado de novo: ${OLD_RULE}`,
      "Ticket 48213 foi lançado no estoque.",
    ]);
    expect(within(bar).getByText("1 carga marcada")).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: "Marcar o ticket 48212" })).toBeChecked();
    await waitFor(() => expect(bar).toHaveFocus());
  });

  it("goes on after a refusal of the API and stops when the connection is lost", async () => {
    const stock = serveStock(three);
    server.use(
      http.post("/tickets/{id}/repost", ({ params, response }) => {
        stock.sent.push(params.id);
        return params.id === "t1"
          ? response(422).json(errorBody("manual_ticket_harvest_closed", "A safra Soja 2024/25 está fechada."))
          : response.untyped(Response.error());
      }),
    );
    renderPage(<RefusedLoadsPage />);
    await sendAll();

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    const bar = screen.getByRole("region", { name: "Cargas marcadas" });
    expect(within(bar).getAllByRole("listitem").map((line) => line.textContent)).toEqual([
      "Ticket 48211: A safra Soja 2024/25 está fechada.",
      "Ticket 48212: Não recebemos a resposta. O ticket pode ter sido enviado: confira na lista antes de relançar.",
      "Ticket 48213 não foi enviado.",
    ]);
    expect(stock.sent).toEqual(["t1", "t2"]);
    expect(within(bar).getByText("3 cargas marcadas")).toBeInTheDocument();
  });
});
