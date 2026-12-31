import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { setViewportWidth } from "@/test/match-media";
import { aHarvest, aMovement, aMovementLine, aStockBalance, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { ticketKeys } from "../api/keys";
import type { Ticket } from "../api/tickets";
import { STOCK_STATUSES } from "../lib/labels";
import {
  TICKET_ID,
  aTicket,
  aTicketDiscount,
  aTicketParticipant,
  aTicketProduct,
} from "../test/factories";
import { confirmUndo, renderPage, serveMovements, serveTicket, serveTickets } from "../test/helpers";
import { TicketPage } from "./ticket-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 8_000 });

async function findStatus(word: string) {
  const heading = await screen.findByRole("heading", { level: 2, name: `Situação no estoque: ${word}` });
  const block = heading.closest("[data-slot='alert']");
  if (!(block instanceof HTMLElement)) throw new Error("No status block");
  return block;
}

function show(ticket: Ticket, options: Parameters<typeof renderPage>[1] = {}) {
  serveTicket(ticket);
  return renderPage(<TicketPage id={TICKET_ID} />, options);
}

function serveHarvest(name: string) {
  server.use(
    http.get("/harvests/{id}", ({ params, response }) =>
      response(200).json({ data: aHarvest({ id: params.id, name }) }),
    ),
  );
}

function anExit(
  id: string,
  [harvest_id, harvest_name]: readonly [string | null, string | null],
  grams: number,
  reversed_by_id: string | null = null,
) {
  return aMovement({
    id,
    kind: "exit",
    origin: "ticket",
    origin_id: TICKET_ID,
    transfer_purpose: null,
    reversed_by_id,
    lines: [aMovementLine({ harvest_id, harvest_name, quantity: -grams })],
  });
}

beforeEach(() => {
  resetNavigation();
  vi.restoreAllMocks();
});

describe("TicketPage header", () => {
  it("shows the breadcrumb, the title, the direction, the situation, and the marks as words", async () => {
    show(aTicket({ corrected: true, third_party: true, stock_status: "skipped", corrections: [] }));

    const title = await screen.findByRole("heading", { level: 1, name: "Ticket 48213" });
    expect(screen.getByRole("navigation", { name: /breadcrumb|trilha/i })).toHaveTextContent("Tickets");
    for (const link of screen.getAllByRole("link", { name: "Tickets" })) {
      expect(link).toHaveAttribute("href", "/balanca/tickets");
    }
    const header = title.closest("div[class*='justify-between']")?.parentElement as HTMLElement;
    expect(header).toHaveTextContent("Entrada");
    expect(header).toHaveTextContent("Fora do estoque");
    expect(header).toHaveTextContent("Corrigido");
    expect(header).toHaveTextContent("Avulsa");
  });

  it("names an ex-member in the corrected line", async () => {
    show(
      aTicket({
        corrected: true,
        corrections: [
          {
            corrected_at: "2026-10-14T17:40:00Z",
            user_id: "gone",
            user_name: null,
            reason: "Placa",
            fields: ["tractor_plate"],
          },
        ],
      }),
    );

    expect(await screen.findByText(/Corrigido em 14\/10\/2026 14:40 por Ex-membro\./)).toBeInTheDocument();
  });

  it("describes the last correction when there are several", async () => {
    show(
      aTicket({
        corrected: true,
        corrections: [
          { corrected_at: "2026-10-13T12:00:00Z", user_id: "u1", user_name: "Ana Souza", reason: "Primeira", fields: ["scale_code"] },
          { corrected_at: "2026-10-14T17:40:00Z", user_id: "u2", user_name: "Lauro Tavares", reason: "Segunda", fields: ["direction"] },
        ],
      }),
    );

    expect(await screen.findByText(/Corrigido em 14\/10\/2026 14:40 por Lauro Tavares\./)).toBeInTheDocument();
    const list = screen.getByRole("list", { name: "Histórico do ticket, da mais recente para a mais antiga" });
    const rows = within(list).getAllByRole("listitem");
    expect(rows[0]).toHaveTextContent("Segunda");
    expect(rows[1]).toHaveTextContent("Primeira");
  });

  it("has no corrected line, section, or mark on a ticket never corrected", async () => {
    show(aTicket());

    await screen.findByRole("heading", { level: 1, name: "Ticket 48213" });
    expect(screen.queryByText(/Corrigido em/)).not.toBeInTheDocument();
    expect(screen.queryByRole("heading", { level: 2, name: /Histórico/ })).not.toBeInTheDocument();
  });

  it("shows no 'Corrigir' button and no menu to a member with ticket:read alone", async () => {
    show(aTicket(), { membership: restrictedTo("ticket:read") });

    await screen.findByRole("heading", { level: 1, name: "Ticket 48213" });
    expect(screen.queryByRole("link", { name: "Corrigir" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Mais ações" })).not.toBeInTheDocument();
  });

  it("lists the menu in the order of the spec with the removal after a separator", async () => {
    show(aTicket({ stock_status: "skipped", product: null }));

    await screen.findByRole("heading", { level: 1, name: "Ticket 48213" });
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Marcar como avulsa",
      "Registrar frete",
      "Ver fretes do ticket",
      "Ver histórico",
      "Remover",
    ]);
    expect(within(menu).getByRole("separator")).toBeInTheDocument();
    expect(within(menu).getByRole("menuitem", { name: "Ver histórico" })).toHaveAttribute(
      "href",
      `/auditoria/alteracoes?entidade=ticket&registro=${TICKET_ID}`,
    );
    expect(within(menu).getByRole("menuitem", { name: "Remover" })).toHaveAttribute("data-variant", "destructive");
  });

  it("offers 'Desmarcar pesagem avulsa' for an avulsa ticket", async () => {
    show(aTicket({ stock_status: "skipped", third_party: true }));

    await screen.findByRole("heading", { level: 1, name: "Ticket 48213" });
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    expect(await screen.findByRole("menuitem", { name: "Desmarcar pesagem avulsa" })).toBeInTheDocument();
  });

  it("disables the removal of a ticket in the stock with the reason as visible text", async () => {
    show(aTicket());

    await screen.findByRole("heading", { level: 1, name: "Ticket 48213" });
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    const remove = await screen.findByRole("menuitem", { name: /Remover/ });
    expect(remove).toHaveAttribute("aria-disabled", "true");
    expect(remove).toHaveTextContent("Desfaça o lançamento antes.");
  });
});

describe("TicketPage 'Registrar compra'", () => {
  async function openMenu() {
    await screen.findByRole("heading", { level: 1, name: "Ticket 48213" });
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    return screen.findByRole("menu");
  }

  it("leads to the purchase form with the ticket, before the freight", async () => {
    show(aTicket());

    const menu = await openMenu();
    expect(within(menu).getByRole("menuitem", { name: "Registrar compra" })).toHaveAttribute(
      "href",
      `/comercial/compras/nova?ticket=${TICKET_ID}`,
    );
    expect(
      within(menu)
        .getAllByRole("menuitem")
        .map((item) => item.textContent)
        .slice(1, 3),
    ).toEqual(["Registrar compra", "Registrar frete"]);
  });

  it.each(STOCK_STATUSES.filter((status) => status !== "posted"))(
    "is off, with the reason, while the ticket is '%s'",
    async (stock_status) => {
      show(aTicket({ stock_status }));

      const purchase = within(await openMenu()).getByRole("menuitem", { name: /^Registrar compra/ });
      expect(purchase).toHaveAttribute("aria-disabled", "true");
      expect(purchase).toHaveTextContent("Disponível quando o ticket estiver no estoque.");
      expect(purchase).not.toHaveAttribute("href");
    },
  );

  it.each<[string, Parameters<typeof aTicket>[0]]>([
    ["an exit", { direction: "outbound" }],
    [
      "the company's own grain",
      { participants: [aTicketParticipant({ partner_id: null, partner_name: null, own_stock: true })] },
    ],
    ["a pesagem avulsa", { third_party: true, stock_status: "skipped" }],
    ["a seed", { product: aTicketProduct({ product_category: "seed" }) }],
    [
      "a product not linked yet",
      {
        stock_status: "awaiting_links",
        product: aTicketProduct({ product_id: null, product_name: null, product_category: null }),
      },
    ],
  ])("is absent on %s", async (_case, ticket) => {
    show(aTicket(ticket));

    const menu = await openMenu();
    expect(within(menu).getByRole("menuitem", { name: "Registrar frete" })).toBeInTheDocument();
    expect(within(menu).queryByRole("menuitem", { name: /^Registrar compra/ })).not.toBeInTheDocument();
  });

  it.each([
    ["purchase:create", ["Registrar compra"]],
    ["freight:create", ["Registrar frete"]],
  ])("follows the permission '%s'", async (permission, items) => {
    show(aTicket(), { membership: restrictedTo("ticket:read", permission) });

    const menu = await openMenu();
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(items);
  });
});

describe("TicketPage loading and errors", () => {
  it("keeps the breadcrumb and the title area while the ticket loads", async () => {
    server.use(
      http.get("/tickets/{id}", async ({ response }) => {
        await delay(300);
        return response(200).json({ data: aTicket() });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    expect(screen.getByRole("heading", { level: 1, name: "Ticket" })).toBeInTheDocument();
    expect(screen.getByText("Carregando…").parentElement).toHaveAttribute("aria-busy", "true");
    expect(await screen.findByRole("heading", { level: 1, name: "Ticket 48213" })).toBeInTheDocument();
  });

  it("shows the API's message with a retry when the ticket cannot be loaded", async () => {
    let attempt = 0;
    server.use(
      http.get("/tickets/{id}", ({ response }) => {
        attempt += 1;
        return attempt === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: aTicket() });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Ticket 48213" })).toBeInTheDocument();
  });

  it("shows the forbidden state when the API answers 403", async () => {
    server.use(
      http.get("/tickets/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });
});

describe("TicketPage status block by situation", () => {
  it("explains a ticket with no product, then one with a zero net weight", async () => {
    const first = show(aTicket({ stock_status: "skipped", product: null }));
    expect(await findStatus("Fora do estoque")).toHaveTextContent(
      "O ticket não tem produto, então não há o que lançar. Se o produto foi esquecido, corrija o ticket.",
    );
    first.unmount();

    show(aTicket({ stock_status: "skipped", net_weight_kg: 0 }));
    expect(await findStatus("Fora do estoque")).toHaveTextContent(
      "O peso líquido é 0 kg, então não há o que lançar. Se o peso está errado, corrija o ticket.",
    );
  });

  it("gives an avulsa ticket no 24-hour sentence and no buttons", async () => {
    show(aTicket({ stock_status: "skipped", third_party: true }));

    const block = await findStatus("Fora do estoque");
    expect(block).toHaveTextContent("É uma pesagem avulsa");
    expect(block).not.toHaveTextContent("24 horas");
    expect(within(block).queryByRole("button")).not.toBeInTheDocument();
  });

  it("says the stock is registering and shows no button while a ticket waits", async () => {
    show(aTicket({ stock_status: "requested", direction: "outbound" }));

    const block = await findStatus("Aguardando o estoque");
    expect(block).toHaveTextContent(
      "O estoque está registrando a saída de 17.460 kg. Costuma levar poucos segundos.",
    );
    expect(within(block).queryByRole("button")).not.toBeInTheDocument();
    expect(block).toHaveAttribute("role", "status");
  });

  it("says the stock is undoing and shows no button", async () => {
    show(aTicket({ stock_status: "reversal_requested" }));

    const block = await findStatus("Desfazendo no estoque");
    expect(block).toHaveTextContent("O estoque está desfazendo o lançamento. Costuma levar poucos segundos.");
    expect(within(block).queryByRole("button")).not.toBeInTheDocument();
  });

  it("tells what to do after the launch was undone, with the relaunch as the primary button", async () => {
    show(aTicket({ stock_status: "reverted", stock_rejection: "insufficient_stock" }));

    const block = await findStatus("Lançamento desfeito");
    expect(block).toHaveTextContent("O ticket não conta mais no estoque. Corrija o que for preciso e relance o ticket.");
    expect(block).not.toHaveTextContent("O produtor não tem essa quantidade");
    expect(within(block).getByRole("button", { name: "Relançar no estoque" })).toHaveAttribute("data-variant", "default");
  });

  it("hides the stock buttons from a member who may not update tickets", async () => {
    show(aTicket({ stock_status: "reverted" }), { membership: restrictedTo("ticket:read") });

    const block = await findStatus("Lançamento desfeito");
    expect(within(block).queryByRole("button")).not.toBeInTheDocument();
  });

  it("ignores a stale refusal code on situations that do not read it", async () => {
    for (const status of ["requested", "reversal_requested", "awaiting_links", "skipped"] as const) {
      const view = show(aTicket({ stock_status: status, stock_rejection: "insufficient_stock" }));
      const label = {
        requested: "Aguardando o estoque",
        reversal_requested: "Desfazendo no estoque",
        awaiting_links: "Aguardando vínculo",
        skipped: "Fora do estoque",
      }[status];
      const block = await findStatus(label);
      expect(block).not.toHaveTextContent("O produtor não tem essa quantidade");
      expect(block).not.toHaveTextContent("Não foi possível desfazer");
      view.unmount();
    }
  });

  it("names the product and the owner of a posted entry and of a posted exit", async () => {
    const entry = show(aTicket());
    expect(await findStatus("No estoque")).toHaveTextContent(
      "O estoque registrou a entrada de 17.460 kg de Milho para João da Silva.",
    );
    entry.unmount();

    const exit = show(aTicket({ direction: "outbound" }));
    expect(await findStatus("No estoque")).toHaveTextContent(
      "O estoque registrou a saída de 17.460 kg de Milho de João da Silva.",
    );
    exit.unmount();

    const participants = [aTicketParticipant({ own_stock: true, partner_id: null, partner_name: null })];
    const ownEntry = show(aTicket({ participants }));
    expect(await findStatus("No estoque")).toHaveTextContent("para o estoque da companhia.");
    ownEntry.unmount();

    show(aTicket({ direction: "outbound", participants }));
    expect(await findStatus("No estoque")).toHaveTextContent("de 17.460 kg de Milho do estoque da companhia.");
  });

  it("says how much residue the load made, or why it made none", async () => {
    const residue = {
      weight_kg: "600.5",
      product_id: "01960000-0000-7000-8000-0000000000d9",
      product_name: "Resíduo de Milho",
      movement_id: "01960000-0000-7000-8000-0000000000f9",
    };
    const recorded = show(aTicket({ residue }));
    const block = await findStatus("No estoque");
    expect(block).toHaveTextContent("Resíduo gerado: 600,5 kg de Resíduo de Milho");
    expect(within(block).getByRole("link", { name: "Ver o movimento do resíduo" })).toHaveAttribute(
      "href",
      `/estoque/movimentos/${residue.movement_id}`,
    );
    recorded.unmount();

    const reader = show(aTicket({ residue }), { membership: restrictedTo("ticket:read") });
    const withoutLink = await findStatus("No estoque");
    expect(withoutLink).toHaveTextContent("Resíduo gerado: 600,5 kg de Resíduo de Milho");
    expect(within(withoutLink).queryByRole("link", { name: "Ver o movimento do resíduo" })).not.toBeInTheDocument();
    reader.unmount();

    show(aTicket());
    expect(await findStatus("No estoque")).not.toHaveTextContent("Resíduo");
  });

  it.each([
    [
      "no_residue_product",
      "Resíduo não lançado: defina o produto do resíduo de Milho na página “Resíduo da limpeza”, em Estoque.",
    ],
    [
      "residue_product_unavailable",
      "Resíduo não lançado: o produto do resíduo de Milho foi removido ou não é medido em quilos. Escolha outro na página “Resíduo da limpeza”, em Estoque.",
    ],
  ] as const)("says where to fix %s and links the page for who can open it", async (residue_skipped, text) => {
    const reader = show(aTicket({ residue_skipped }), { membership: restrictedTo("ticket:read", "product:read") });
    const block = await findStatus("No estoque");
    expect(block).toHaveTextContent(text);
    expect(within(block).getByRole("link", { name: "Abrir Resíduo da limpeza" })).toHaveAttribute(
      "href",
      "/estoque/residuo-da-limpeza",
    );
    reader.unmount();

    show(aTicket({ residue_skipped }), { membership: restrictedTo("ticket:read") });
    const withoutLink = await findStatus("No estoque");
    expect(withoutLink).toHaveTextContent(text);
    expect(within(withoutLink).queryByRole("link", { name: "Abrir Resíduo da limpeza" })).not.toBeInTheDocument();
  });

  it("falls back to the names on the ticket when the linked product or partner was removed", async () => {
    show(
      aTicket({
        product: aTicketProduct({ product_name: null }),
        participants: [aTicketParticipant({ partner_name: null })],
      }),
    );

    expect(await findStatus("No estoque")).toHaveTextContent(
      "O estoque registrou a entrada de 17.460 kg de MILHO EM GRAO para João da Silva.",
    );
  });

  it("says which harvest the stock used", async () => {
    const chosen = show(aTicket({ harvest_id: "h1", harvest_name: "Milho 2026" }));
    expect(await findStatus("No estoque")).toHaveTextContent("Safra: Milho 2026 (escolhida)");
    chosen.unmount();

    const missing = show(aTicket({ harvest_id: "h1", harvest_name: null }));
    expect(await findStatus("No estoque")).toHaveTextContent("Safra: não encontrada (escolhida)");
    missing.unmount();

    const without = show(aTicket({ without_harvest: true }));
    expect(await findStatus("No estoque")).toHaveTextContent("Safra: sem safra (escolhida)");
    without.unmount();

    const picked = show(aTicket({ posted_without_harvest: true }));
    expect(await findStatus("No estoque")).toHaveTextContent("Safra: sem safra (escolhida pelo estoque)");
    picked.unmount();

    show(aTicket());
    expect(await findStatus("No estoque")).toHaveTextContent("Safra: escolhida pelo estoque");
  });

  it("names the harvest the stock picked, with no read of the movements", async () => {
    serveHarvest("Milho 2026");
    const movements = serveMovements([]);
    show(aTicket({ posted_harvest_id: "h1" }));

    expect(await screen.findByText("Safra: Milho 2026 (escolhida pelo estoque)")).toBeInTheDocument();
    expect(movements.queries).toHaveLength(0);
  });

  it("lists every harvest an exit left, in the order the stock took them, each with its weight and movement", async () => {
    const movements = serveMovements([
      anExit("m4", ["h2", "Milho 2026"], 9_000_000),
      anExit("m3", ["h1", "Milho 2025"], 6_000_000),
      anExit("m2", [null, null], 1_500_000),
      anExit("m1", ["h2", "Milho 2026"], 16_500_000, "r1"),
    ]);
    show(aTicket({ direction: "outbound" }));

    await screen.findByText("O estoque dividiu a saída assim:");
    const block = await findStatus("No estoque");
    const parts = within(block).getAllByRole("listitem");
    expect(parts).toHaveLength(3);
    for (const [index, harvest, weight, movement] of [
      [0, "Sem safra", "1.500 kg (25,00 sc)", "m2"],
      [1, "Safra Milho 2025", "6.000 kg (100,00 sc)", "m3"],
      [2, "Safra Milho 2026", "9.000 kg (150,00 sc)", "m4"],
    ] as const) {
      expect(parts[index]).toHaveTextContent(`${harvest}: ${weight}`);
      expect(within(parts[index]).getByRole("link", { name: `Ver o movimento: ${harvest}` })).toHaveAttribute(
        "href",
        `/estoque/movimentos/${movement}`,
      );
    }
    expect(block).not.toHaveTextContent("Safra: ");
    expect(within(block).queryByRole("link", { name: "Ver o movimento" })).not.toBeInTheDocument();
    expect(within(block).getByRole("link", { name: "Ver todos os movimentos deste ticket" })).toBeInTheDocument();
    expect(Object.fromEntries(movements.queries[0])).toEqual({ origin: "ticket", origin_id: TICKET_ID, per_page: "100" });
  });

  it.each([
    ["the harvest", ["h1", "Milho 2025"], "Safra: Milho 2025 (escolhida pelo estoque)"],
    ["a harvest removed since", ["h1", null], "Safra: não encontrada (escolhida pelo estoque)"],
    ["no harvest", [null, null], "Safra: sem safra (escolhida pelo estoque)"],
  ] as const)("reads %s from the movement when the ticket doesn't tell it", async (_name, harvest, text) => {
    serveMovements([anExit("m1", harvest, 17_460_000)]);
    show(aTicket({ direction: "outbound" }));

    expect(await screen.findByText(text)).toBeInTheDocument();
    const block = await findStatus("No estoque");
    expect(within(block).getByRole("link", { name: "Ver o movimento" })).toHaveAttribute(
      "href",
      `/estoque/movimentos/${aTicket().stock_movement_id}`,
    );
  });

  it("reads the movements again for another posting of the same ticket", async () => {
    const movements = serveMovements([anExit("m1", ["h1", "Milho 2025"], 17_460_000)]);
    const { queryClient } = show(aTicket({ direction: "outbound" }));
    await screen.findByText("Safra: Milho 2025 (escolhida pelo estoque)");
    expect(movements.queries).toHaveLength(1);

    act(() => {
      queryClient.setQueryData(ticketKeys.detail(TICKET_ID), aTicket({ direction: "outbound", stock_movement_id: "m9" }));
    });

    await waitFor(() => expect(movements.queries).toHaveLength(2));
  });

  it("reads no movement for a harvest a person chose, nor for who can't see movements", async () => {
    const movements = serveMovements([anExit("m1", ["h2", "Milho 2026"], 17_460_000)]);
    const chosen = show(aTicket({ direction: "outbound", harvest_id: "h1", harvest_name: "Milho 2025" }));
    expect(await findStatus("No estoque")).toHaveTextContent("Safra: Milho 2025 (escolhida)");
    chosen.unmount();

    show(aTicket({ direction: "outbound", posted_harvest_id: "h1" }), { membership: restrictedTo("ticket:read") });
    expect(await findStatus("No estoque")).toHaveTextContent("Safra: escolhida pelo estoque");
    expect(movements.queries).toHaveLength(0);
  });

  it("keeps the sentence and the link of before when the movements can't be read", async () => {
    let asked = 0;
    server.use(
      http.get("/movements", ({ response }) => {
        asked += 1;
        return response(500).json(errorBody("internal", "Erro interno. Tente novamente."));
      }),
    );
    show(aTicket({ direction: "outbound" }));

    const block = await findStatus("No estoque");
    await waitFor(() => expect(asked).toBe(1));
    expect(block).toHaveTextContent("Safra: escolhida pelo estoque");
    expect(within(block).getByRole("link", { name: "Ver o movimento" })).toBeInTheDocument();
  });

  it("names no harvest for a product that isn't grain, which never has one", async () => {
    show(aTicket({ product: aTicketProduct({ product_name: "Adubo", product_category: "fertilizer" }) }));

    const block = await findStatus("No estoque");
    expect(block).toHaveTextContent("de Adubo para João da Silva.");
    expect(block).not.toHaveTextContent("Safra");
  });

  it("keeps the harvest of a load of grain whose code was linked to another product since", async () => {
    serveHarvest("Milho 2026");
    const product = aTicketProduct({ product_name: "Adubo", product_category: "fertilizer" });
    show(aTicket({ product, posted_harvest_id: "h1" }));

    expect(await screen.findByText("Safra: Milho 2026 (escolhida pelo estoque)")).toBeInTheDocument();
  });

  it("hides the movement links from a member without movement:read", async () => {
    show(aTicket(), { membership: restrictedTo("ticket:read", "ticket:update") });

    const block = await findStatus("No estoque");
    expect(within(block).queryByRole("link", { name: "Ver o movimento" })).not.toBeInTheDocument();
    expect(within(block).queryByRole("link", { name: "Ver todos os movimentos deste ticket" })).not.toBeInTheDocument();
    expect(within(block).getByRole("button", { name: "Desfazer lançamento" })).toBeInTheDocument();
  });

  it("shows the cause of a refused reversal with its code when the code is unknown", async () => {
    show(aTicket({ stock_rejection: "weird" }));

    const block = await findStatus("No estoque");
    expect(block).toHaveTextContent("Não foi possível desfazer o lançamento.");
    expect(block).toHaveTextContent("O estoque recusou desfazer o lançamento.");
    expect(block).toHaveTextContent("Código: weird");
  });

  it.each([
    ["product_not_found", "O produto deste ticket não existe mais no estoque."],
    ["movement_not_found", "O estoque não achou o movimento deste ticket. Avise quem cuida do sistema."],
    ["invalid", "O estoque não conseguiu desfazer este lançamento. Avise quem cuida do sistema."],
  ])("explains a refused reversal with %s", async (code, text) => {
    show(aTicket({ stock_rejection: code }));
    expect(await findStatus("No estoque")).toHaveTextContent(text);
  });

  it("says which month keeps the undo from working, and who reopens it", async () => {
    show(aTicket({ stock_rejection: "period_closed", closed_month: "2026-10" }));
    expect(await findStatus("No estoque")).toHaveTextContent(
      "O mês 10/2026 está fechado. Um dono precisa reabrir o mês. Depois, tente de novo.",
    );
  });

  it("sends who can't post in the stock to someone who can, when the grain is gone", async () => {
    show(aTicket({ stock_rejection: "insufficient_stock" }), {
      membership: restrictedTo("ticket:read", "ticket:update"),
    });
    const block = await findStatus("No estoque");
    expect(block).toHaveTextContent("Peça a quem lança no estoque a entrada que faltou; depois tente de novo.");
    expect(block).not.toHaveTextContent("Registre o que falta");
  });

  it("names and links the bill that still has money, only to who reads the bills", async () => {
    const refused = aTicket({ stock_rejection: "title_has_settlements", stock_rejection_title_id: "bill-1" });
    let asked = 0;
    server.use(
      http.get("/titles/{id}", ({ params, response }) => {
        asked += 1;
        return response.untyped(
          Response.json({ data: { id: params.id, kind: "receivable", description: "Venda de Soja" } }),
        );
      }),
    );
    const { unmount } = show(refused);
    expect(await screen.findByRole("link", { name: "Venda de Soja" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-receber/bill-1",
    );
    expect(asked).toBe(1);
    unmount();

    show(refused, { membership: restrictedTo("ticket:read") });
    expect(await findStatus("No estoque")).toHaveTextContent("tem baixa");
    expect(screen.queryByText("Conta:")).not.toBeInTheDocument();
    expect(asked).toBe(1);
  });
});

describe("TicketPage refusals", () => {
  const cases: [string, string, string[]][] = [
    [
      "product_not_found",
      "O produto vinculado não existe mais no estoque. Vincule o código da balança a outro produto e relance o ticket.",
      ["Trocar o produto vinculado", "Relançar no estoque"],
    ],
    [
      "product_unit_not_kilogram",
      "O produto vinculado não é medido em quilos, e a balança pesa em quilos. Vincule o código a um produto em quilos e relance o ticket.",
      ["Trocar o produto vinculado", "Relançar no estoque"],
    ],
    [
      "owner_not_found",
      "O produtor vinculado não existe mais no sistema. Vincule o código do produtor a outro parceiro e relance o ticket.",
      ["Trocar o produtor vinculado", "Relançar no estoque"],
    ],
    [
      "harvest_not_found",
      "A safra escolhida para o ticket não existe mais. Relance o ticket e escolha outra safra.",
      ["Relançar no estoque"],
    ],
    [
      "invalid",
      "O estoque não aceitou a quantidade deste ticket. Confira o peso líquido, corrija o ticket e relance.",
      ["Relançar no estoque"],
    ],
  ];

  it.each(cases)("explains %s and offers what to do", async (code, text, buttons) => {
    show(aTicket({ stock_status: "rejected", stock_rejection: code }));

    const block = await findStatus("Recusado pelo estoque");
    expect(block).toHaveTextContent("O estoque não registrou este ticket.");
    expect(block).toHaveTextContent(text);
    expect(within(block).getAllByRole("button").map((button) => button.textContent)).toEqual(buttons);
  });

  it("makes the link button the primary one and the relaunch the secondary when the fix is a link", async () => {
    show(aTicket({ stock_status: "rejected", stock_rejection: "product_not_found" }));

    const block = await findStatus("Recusado pelo estoque");
    expect(within(block).getByRole("button", { name: "Trocar o produto vinculado" })).toHaveAttribute(
      "data-variant",
      "default",
    );
    expect(within(block).getByRole("button", { name: "Relançar no estoque" })).toHaveAttribute("data-variant", "outline");
  });

  it("makes the relaunch the primary button when no link fixes the refusal", async () => {
    show(aTicket({ stock_status: "rejected", stock_rejection: "harvest_not_found" }));

    const block = await findStatus("Recusado pelo estoque");
    expect(within(block).getByRole("button", { name: "Relançar no estoque" })).toHaveAttribute("data-variant", "default");
  });

  it("offers the correction when the stock did not accept the quantity", async () => {
    show(aTicket({ stock_status: "rejected", stock_rejection: "invalid" }));

    const block = await findStatus("Recusado pelo estoque");
    expect(within(block).getByRole("link", { name: "Corrigir ticket" })).toHaveAttribute(
      "href",
      `/balanca/tickets/${TICKET_ID}/corrigir`,
    );
  });

  it("opens the link dialog to change the product the refusal is about", async () => {
    serveTickets(() => []);
    show(aTicket({ stock_status: "rejected", stock_rejection: "product_not_found" }));

    const block = await findStatus("Recusado pelo estoque");
    await userEvent.click(within(block).getByRole("button", { name: "Trocar o produto vinculado" }));
    expect(await screen.findByRole("dialog", { name: "Trocar o vínculo de “MILHO EM GRAO”" })).toBeInTheDocument();
  });

  it("hides the sale link from a member without movement:create, keeping the relaunch", async () => {
    show(aTicket({ stock_status: "rejected", stock_rejection: "insufficient_stock", direction: "outbound" }), {
      membership: restrictedTo("ticket:read", "ticket:update"),
    });

    const block = await findStatus("Recusado pelo estoque");
    expect(within(block).queryByRole("link", { name: "Registrar a venda" })).not.toBeInTheDocument();
    expect(within(block).getByRole("button", { name: "Relançar no estoque" })).toBeInTheDocument();
  });
});

describe("TicketPage awaiting links", () => {
  it("makes the first button primary and the second secondary when two links are missing", async () => {
    show(
      aTicket({
        stock_status: "awaiting_links",
        product: aTicketProduct({ product_id: null, product_name: null }),
        participants: [aTicketParticipant({ partner_id: null, partner_name: null })],
      }),
    );

    const block = await findStatus("Aguardando vínculo");
    const buttons = within(block).getAllByRole("button");
    expect(buttons.map((button) => button.textContent)).toEqual(["Vincular produto", "Vincular produtor"]);
    expect(buttons[0]).toHaveAttribute("data-variant", "default");
    expect(buttons[1]).toHaveAttribute("data-variant", "outline");
    expect(block).toHaveTextContent("Depois do vínculo, o ticket entra no estoque em cerca de 1 minuto.");
    expect(block).toHaveTextContent("Falta:");
  });

  it("lists only the producer when the product is linked", async () => {
    show(
      aTicket({
        stock_status: "awaiting_links",
        participants: [aTicketParticipant({ name: "Magno", partner_id: null, partner_name: null })],
      }),
    );

    const block = await findStatus("Aguardando vínculo");
    const items = within(within(block).getByRole("list")).getAllByRole("listitem");
    expect(items.map((item) => item.textContent)).toEqual([expect.stringMatching(/^Vincular o produtor “[^”]+” \(código 15\)$/)]);
    expect(within(block).getByRole("button", { name: "Vincular produtor Magno" })).toHaveAttribute("data-variant", "default");
  });

  it("sends a ticket with no producer to the correction", async () => {
    show(aTicket({ stock_status: "awaiting_links", participants: [] }));

    const block = await findStatus("Aguardando vínculo");
    expect(block).toHaveTextContent("O ticket não tem produtor. Corrija o ticket e escolha o produtor, ou remova o ticket.");
    expect(within(block).getByRole("link", { name: "Corrigir ticket" })).toHaveAttribute(
      "href",
      `/balanca/tickets/${TICKET_ID}/corrigir`,
    );
  });

  it("says a ticket awaiting links shows in the bell, with or without a responsible", async () => {
    show(
      aTicket({
        stock_status: "awaiting_links",
        scale_responsible_name: null,
        participants: [aTicketParticipant({ partner_id: null, partner_name: null })],
      }),
    );

    const block = await findStatus("Aguardando vínculo");
    expect(block).toHaveTextContent("o ticket aparece no sininho do sistema, para quem pode ver os tickets.");
  });

  it("asks for the link in words when the member may link only one of the two", async () => {
    show(
      aTicket({
        stock_status: "awaiting_links",
        product: aTicketProduct({ product_id: null, product_name: null }),
        participants: [aTicketParticipant({ partner_id: null, partner_name: null })],
      }),
      { membership: restrictedTo("ticket:read", "product_alias:update") },
    );

    const block = await findStatus("Aguardando vínculo");
    expect(within(block).getByRole("button", { name: "Vincular produto MILHO EM GRAO" })).toBeInTheDocument();
    expect(within(block).queryByRole("button", { name: /Vincular produtor/ })).not.toBeInTheDocument();
    expect(block).toHaveTextContent("Peça a quem cuida dos códigos da balança para vincular.");
  });

  it("links the product from the block and waits for the stock", async () => {
    let ticket: Ticket = aTicket({
      stock_status: "awaiting_links",
      product: aTicketProduct({ product_id: null, product_name: null }),
    });
    serveTicket(() => ticket);
    server.use(
      http.get("/products", ({ response }) =>
        response(200).json({
          data: [{ ...(aProductRecord()) }],
          meta: { page: 1, per_page: 20, total: 1 },
        }),
      ),
      http.patch("/product-aliases/{id}", async ({ request, response }) => {
        const body = await request.json();
        ticket = { ...ticket, stock_status: "requested", product: aTicketProduct() };
        return response(200).json({
          data: {
            id: "01960000-0000-7000-8000-000000000c03",
            scale_id: ticket.scale_id ?? "",
            scale_name: ticket.scale_name,
            external_id: "3",
            name: "MILHO EM GRAO",
            product_id: body.product_id ?? null,
            product_name: "Milho",
            no_stock: false,
            product_category: "grain",
            product_subcategory: "corn",
            product_unit: "kilogram",
            created_at: "2026-10-14T12:13:00Z",
          },
        });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    const block = await findStatus("Aguardando vínculo");
    await userEvent.click(within(block).getByRole("button", { name: "Vincular produto MILHO EM GRAO" }));
    const dialog = await screen.findByRole("dialog", { name: "Vincular o produto “MILHO EM GRAO”" });
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Produto" }));
    await userEvent.click(await screen.findByRole("option", { name: /Milho/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Vincular" }));

    expect(await findStatus("Aguardando o estoque")).toBeInTheDocument();
    expect(screen.getByText("Situação do ticket: Aguardando o estoque.")).toBeInTheDocument();
  });
});

function aProductRecord() {
  return {
    id: "01960000-0000-7000-8000-0000000000d1",
    name: "Milho",
    category: "grain" as const,
    subcategory: "corn",
    unit: "kilogram" as const,
    package_grams: null,
    description: null,
    created_at: "2026-10-01T12:00:00Z",
    updated_at: "2026-10-01T12:00:00Z",
    deleted_at: null,
  };
}

describe("TicketPage waiting for the job that moves a linked ticket", () => {
  it("asks again every few seconds while the links are complete and says when the ticket moves", async () => {
    let reads = 0;
    server.use(
      http.get("/tickets/{id}", ({ response }) => {
        reads += 1;
        return response(200).json({
          data: aTicket({
            stock_status: reads >= 2 ? "requested" : "awaiting_links",
            stock_movement_id: null,
          }),
        });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    const waiting = await findStatus("Aguardando vínculo");
    expect(waiting).toHaveTextContent("Depois do vínculo, o ticket entra no estoque em cerca de 1 minuto.");
    expect(within(waiting).queryByRole("button")).not.toBeInTheDocument();

    expect(await findStatus("Aguardando o estoque")).toBeInTheDocument();
    expect(screen.getByText("Situação do ticket: Aguardando o estoque.")).toBeInTheDocument();
    expect(reads).toBeGreaterThanOrEqual(2);
  }, 30_000);
});

describe("TicketPage content", () => {
  it("shows the ticket's facts, with a dash and the hidden words for what is missing", async () => {
    show(aTicket({ tractor_plate: null, trailer_plates: [] }));

    const heading = await screen.findByRole("heading", { level: 2, name: "O ticket" });
    const facts = heading.closest("section") as HTMLElement;
    expect(facts).toHaveTextContent("Balança da matriz");
    expect(facts).toHaveTextContent("48213");
    expect(facts).toHaveTextContent("ID na balança9981234");
    expect(facts).toHaveTextContent("SentidoEntrada");
    expect(facts).toHaveTextContent("1ª pesagem14/10/2026 08:41");
    expect(facts).toHaveTextContent("2ª pesagem14/10/2026 09:12");
    expect(facts).toHaveTextContent("Pesagem avulsaNão");
    expect(facts).not.toHaveTextContent("Placa do cavalo");
    expect(facts).not.toHaveTextContent("Placas da carreta");
  });

  it("lists the plates in the order they came, separated by commas", async () => {
    show(aTicket({ trailer_plates: ["HIJ3K45", "DEF2G34"] }));

    const heading = await screen.findByRole("heading", { level: 2, name: "Transporte" });
    expect(heading.closest("section")).toHaveTextContent("Placas da carretaHIJ3K45, DEF2G34");
  });

  it("shows 'Sim' for an avulsa ticket", async () => {
    show(aTicket({ stock_status: "skipped", third_party: true }));

    const heading = await screen.findByRole("heading", { level: 2, name: "O ticket" });
    expect(heading.closest("section")).toHaveTextContent("Pesagem avulsaSim");
  });

  it("shows '0 kg' for the discounts of a ticket without them, in kilos and sacas, and no discounts section", async () => {
    show(
      aTicket({
        discounts: [],
        discount_weight_kg: "0",
        final_weight_kg: "18000",
      }),
    );

    const weights = await screen.findByRole("table", { name: "Pesos do ticket" });
    expect(weights).toHaveTextContent("Descontos0 kg0,00 sc");
    expect(weights).not.toHaveTextContent("−");
    expect(screen.queryByRole("heading", { level: 2, name: "Descontos" })).not.toBeInTheDocument();
    expect(within(weights).getByRole("columnheader", { name: "Quilos" })).toBeInTheDocument();
  });

  it("shows every weight in kilos and sacas of 60 kg, the net and the final in bold", async () => {
    show(aTicket());

    const weights = await screen.findByRole("table", { name: "Pesos do ticket" });
    const rows = within(weights)
      .getAllByRole("row")
      .map((row) => (row.textContent ?? "").replace(/\s+/g, " "));
    expect(rows).toEqual([
      "PesagemQuilosSacas",
      "Peso bruto32.500 kg541,67 sc",
      "Tara14.500 kg241,67 sc",
      "Peso líquido18.000 kg300,00 sc",
      "Descontos−540 kg−9,00 sc",
      "Peso finalPeso do estoque17.460 kg291,00 sc",
    ]);
    expect(within(weights).getByRole("rowheader", { name: "Peso líquido" }).closest("tr")).toHaveClass("font-semibold");
    expect(within(weights).getByRole("rowheader", { name: /^Peso final/ }).closest("tr")).toHaveClass("font-semibold");
  });

  it("shows a decimal measured value with a comma, never through a float, and a dash for none", async () => {
    show(
      aTicket({
        discounts: [
          aTicketDiscount({ measured_value: "18.5", discount_percentage: "3.125" }),
          aTicketDiscount({ alias_id: "d2", name: "Impureza", external_id: "2", measured_value: null, discount_percentage: null }),
        ],
      }),
    );

    const table = await screen.findByRole("table", { name: "Descontos do ticket" });
    const rows = within(table).getAllByRole("row");
    expect(rows[1]).toHaveTextContent("Umidade18,53,125%−540 kg");
    expect(rows[2]).toHaveTextContent("Impureza—não informado—não informado−540 kg");
    expect(within(rows[2]).getAllByText("não informado")).toHaveLength(2);
  });

  it("lists the product and the participants in the order of the spec, with Produtor always present", async () => {
    show(
      aTicket({
        participants: [
          aTicketParticipant({ alias_id: "m", partner_type: "grain_merchant", name: "Cerealista Sul", external_id: "9" }),
          aTicketParticipant({ alias_id: "d", partner_type: "driver", name: "Pedro", external_id: "41" }),
          aTicketParticipant({ alias_id: "t", partner_type: "carrier", name: "Transp. Alfa", external_id: "7" }),
        ],
      }),
    );

    const table = await screen.findByRole("table", { name: "Produto e participantes do ticket" });
    const roles = within(table).getAllByRole("rowheader").map((header) => header.textContent);
    expect(roles).toEqual(["Produto", "Produtor", "Cerealista"]);
    expect(within(table).getByText("Sem produtor")).toBeInTheDocument();
  });

  it("states the link of each participant: own stock, removed partner, no link, and a name that came blank", async () => {
    show(
      aTicket({
        participants: [
          aTicketParticipant({ own_stock: true, partner_id: null, partner_name: null }),
          aTicketParticipant({ alias_id: "t", partner_type: "carrier", name: "Transp. Alfa", external_id: "7", partner_id: "px", partner_name: null }),
          aTicketParticipant({ alias_id: "d", partner_type: "driver", name: null, external_id: "41", partner_id: null, partner_name: null }),
        ],
      }),
    );

    const table = await screen.findByRole("table", { name: "Produto e participantes do ticket" });
    const rowOf = (role: string) => within(table).getByRole("rowheader", { name: role }).closest("tr") as HTMLElement;
    expect(rowOf("Produtor")).toHaveTextContent("Estoque da companhia");
    expect(rowOf("Produtor")).toHaveTextContent("Trocar vínculo");
    const transport = screen.getByRole("heading", { level: 2, name: "Transporte" }).closest("section") as HTMLElement;
    expect(within(transport).getByRole("button", { name: "Trocar vínculo: Transportadora" })).toBeInTheDocument();
    expect(transport).toHaveTextContent("Código 41");
    expect(within(transport).getByText("Sem vínculo")).toBeInTheDocument();
    expect(within(transport).getByRole("button", { name: "Vincular: Motorista" })).toBeInTheDocument();
  });

  it("shows a removed product in words and offers to change it", async () => {
    show(aTicket({ product: aTicketProduct({ product_name: null }) }));

    const table = await screen.findByRole("table", { name: "Produto e participantes do ticket" });
    const row = within(table).getByRole("rowheader", { name: "Produto" }).closest("tr") as HTMLElement;
    expect(row).toHaveTextContent("Produto removido");
    expect(within(row).getByRole("button", { name: "Trocar vínculo: Produto" })).toBeInTheDocument();
  });

  it("shows plain text instead of links to a member who may not open the product or the partner", async () => {
    show(aTicket(), { membership: restrictedTo("ticket:read") });

    const table = await screen.findByRole("table", { name: "Produto e participantes do ticket" });
    expect(within(table).queryByRole("link")).not.toBeInTheDocument();
    expect(within(table).queryByRole("button")).not.toBeInTheDocument();
    expect(table).toHaveTextContent("Milho");
    expect(table).toHaveTextContent("João da Silva");
  });

  it("opens the partner's page from the participant's name for who may read partners", async () => {
    show(aTicket());

    const table = await screen.findByRole("table", { name: "Produto e participantes do ticket" });
    expect(within(table).getByRole("link", { name: "João da Silva" })).toHaveAttribute(
      "href",
      "/parceiros/01960000-0000-7000-8000-000000000a91",
    );
  });

  it("keeps the names as they came on the ticket beside the system's names", async () => {
    show(aTicket({ participants: [aTicketParticipant({ name: "JOAO SILVA", partner_name: "João da Silva" })] }));

    const table = await screen.findByRole("table", { name: "Produto e participantes do ticket" });
    const row = within(table).getByRole("rowheader", { name: "Produtor" }).closest("tr") as HTMLElement;
    expect(row).toHaveTextContent("JOAO SILVA cód. 15");
    expect(row).toHaveTextContent("João da Silva");
  });

  it("shows every section's table with a hidden caption and column scopes", async () => {
    show(aTicket({ corrected: true, corrections: [{ corrected_at: "2026-10-14T17:40:00Z", user_id: "u", user_name: "Ana", reason: "Placa", fields: ["tractor_plate"] }] }));

    await screen.findByRole("heading", { level: 1, name: "Ticket 48213" });
    for (const name of ["Pesos do ticket", "Descontos do ticket", "Produto e participantes do ticket"]) {
      const table = screen.getByRole("table", { name });
      for (const header of within(table).getAllByRole("columnheader")) {
        expect(header).toHaveAttribute("scope", "col");
      }
    }
  });

  it("links the corrections to the audit only for who may read it", async () => {
    show(
      aTicket({
        corrected: true,
        corrections: [{ corrected_at: "2026-10-14T17:40:00Z", user_id: "u", user_name: "Ana", reason: "Placa", fields: ["tractor_plate"] }],
      }),
      { membership: restrictedTo("ticket:read") },
    );

    expect(await screen.findByText("Campos alterados: Placa do cavalo.")).toBeInTheDocument();
    expect(screen.getByText("Os valores de antes e depois estão no histórico de auditoria.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver o histórico deste ticket" })).not.toBeInTheDocument();
  });
});

describe("TicketPage on a phone", () => {
  beforeEach(() => setViewportWidth(360));

  it("turns the weights into one block per weight, with the three lines", async () => {
    show(aTicket());

    const list = await screen.findByRole("list", { name: "Pesos do ticket" });
    const items = within(list).getAllByRole("listitem");
    expect(items).toHaveLength(5);
    expect(items[2]).toHaveTextContent("Peso líquido18.000 kg300,00 sc");
  });

  it("turns the participants into one block per role with the button full width", async () => {
    show(aTicket({ participants: [aTicketParticipant({ partner_id: null, partner_name: null })] }));

    const list = await screen.findByRole("list", { name: "Produto e participantes do ticket" });
    const producer = within(list).getByRole("heading", { level: 3, name: "Produtor" }).closest("li") as HTMLElement;
    expect(producer).toHaveTextContent("Na balança");
    expect(producer).toHaveTextContent("No sistema");
    expect(within(producer).getByRole("button", { name: "Vincular: Produtor" })).toHaveClass("w-full");
  });

  it("gives the status block's buttons the full width and 48 px", async () => {
    show(aTicket({ stock_status: "reverted" }));

    const block = await findStatus("Lançamento desfeito");
    const button = within(block).getByRole("button", { name: "Relançar no estoque" });
    expect(button).toHaveClass("h-12");
    expect(button).toHaveClass("max-sm:w-full");
  });
});

describe("TicketPage dialogs", () => {
  it("shows 'Desfazendo…' while the undo runs and does not close until the API answers", async () => {
    let release: () => void = () => undefined;
    const hold = new Promise<void>((resolve) => {
      release = resolve;
    });
    show(aTicket());
    server.use(
      http.post("/tickets/{id}/revert", async ({ response }) => {
        await hold;
        return response(200).json({ data: aTicket({ stock_status: "reversal_requested" }) });
      }),
    );

    await userEvent.click(within(await findStatus("No estoque")).getByRole("button", { name: "Desfazer lançamento" }));
    const dialog = await screen.findByRole("alertdialog");
    await confirmUndo(dialog);

    expect(await within(dialog).findByRole("button", { name: "Desfazendo…" })).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled();
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    release();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  it("toasts the undo and keeps the page on the waiting situation", async () => {
    const success = vi.spyOn(notify, "success");
    serveTicket(aTicket());
    server.use(
      http.post("/tickets/{id}/revert", ({ response }) =>
        response(200).json({ data: aTicket({ stock_status: "reversal_requested" }) }),
      ),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    await userEvent.click(within(await findStatus("No estoque")).getByRole("button", { name: "Desfazer lançamento" }));
    await confirmUndo(await screen.findByRole("alertdialog"));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Desfazendo o lançamento no estoque."));
  });

  it("shows a conflict inside the undo dialog with the API's message and a refresh", async () => {
    show(aTicket());
    server.use(
      http.post("/tickets/{id}/revert", ({ response }) =>
        response(409).json(errorBody("conflict", "O registro foi alterado ao mesmo tempo.")),
      ),
    );

    await userEvent.click(within(await findStatus("No estoque")).getByRole("button", { name: "Desfazer lançamento" }));
    const dialog = await screen.findByRole("alertdialog");
    await confirmUndo(dialog);

    expect(await within(dialog).findByText("O registro foi alterado ao mesmo tempo.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Desfazer lançamento" })).not.toBeInTheDocument();
  });

  it("asks for the removal, shows the API's refusal in the dialog, and keeps the page", async () => {
    show(aTicket({ stock_status: "skipped", product: null }));
    server.use(
      http.delete("/tickets/{id}", ({ response }) =>
        response(422).json(errorBody("ticket_in_stock", "Desfaça o lançamento do ticket no estoque antes de removê-lo.")),
      ),
    );

    await screen.findByRole("heading", { level: 1, name: "Ticket 48213" });
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o ticket 48213?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "Pesagem repetida");
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    expect(
      await within(dialog).findByText("Desfaça o lançamento do ticket no estoque antes de removê-lo."),
    ).toBeInTheDocument();
  });

  it("marks the ticket as avulsa from the menu, toasts, and shows the new situation", async () => {
    const success = vi.spyOn(notify, "success");
    let ticket: Ticket = aTicket({
      stock_status: "rejected",
      stock_rejection: "insufficient_stock",
      stock_movement_id: null,
    });
    serveTicket(() => ticket);
    const bodies: unknown[] = [];
    server.use(
      http.patch("/tickets/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        ticket = { ...ticket, third_party: true, stock_status: "skipped", stock_rejection: null, corrected: true };
        return response(200).json({ data: ticket });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    await findStatus("Recusado pelo estoque");
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Marcar como avulsa" }));
    const dialog = await screen.findByRole("dialog", { name: "Marcar o ticket 48213 como pesagem avulsa?" });
    expect(dialog).toHaveTextContent("Ao salvar, o ticket fica “Fora do estoque”. O motivo da recusa do estoque deixa de aparecer.");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo da correção" }), "Caminhão do vizinho");
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como avulsa" }));

    await waitFor(() => expect(bodies).toEqual([{ third_party: true, reason: "Caminhão do vizinho" }]));
    expect(await findStatus("Fora do estoque")).toHaveTextContent("É uma pesagem avulsa");
    expect(success).toHaveBeenCalledWith("Ticket corrigido.");
  });

  it("returns the focus to the status block's heading when the button that opened a dialog is gone", async () => {
    let ticket: Ticket = aTicket();
    serveTicket(() => ticket);
    server.use(
      http.post("/tickets/{id}/revert", ({ response }) => {
        ticket = { ...ticket, stock_status: "reversal_requested" };
        return response(200).json({ data: ticket });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    await userEvent.click(within(await findStatus("No estoque")).getByRole("button", { name: "Desfazer lançamento" }));
    await confirmUndo(await screen.findByRole("alertdialog"));

    const heading = await screen.findByRole("heading", { level: 2, name: "Situação no estoque: Desfazendo no estoque" });
    await waitFor(() => expect(heading).toHaveFocus());
  });
});

describe("TicketPage relaunch dialog", () => {
  const harvests = [
    aHarvest({ id: "h2", name: "Milho 2026", crop: "corn" }),
    aHarvest({ id: "h1", name: "Milho 2025", crop: "corn" }),
  ];

  function serveHarvests() {
    server.use(
      http.get("/harvests", ({ response }) =>
        response(200).json({ data: harvests, meta: { page: 1, per_page: 100, total: harvests.length } }),
      ),
    );
  }

  it("marks the newest harvest, offers the stock's own choice first, and sends the one picked", async () => {
    serveHarvests();
    show(aTicket({ stock_status: "reverted" }));
    const bodies: unknown[] = [];
    server.use(
      http.post("/tickets/{id}/repost", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aTicket({ stock_status: "requested" }) });
      }),
    );

    await userEvent.click(within(await findStatus("Lançamento desfeito")).getByRole("button", { name: "Relançar no estoque" }));
    const dialog = await screen.findByRole("dialog", { name: "Relançar o ticket 48213 no estoque?" });
    expect(dialog).toHaveTextContent("O ticket volta para o estoque com os dados de agora.");
    expect(dialog).toHaveTextContent(
      "Sem escolher: na entrada, o estoque usa a safra do período do ticket; na saída, usa primeiro o grão sem safra e depois a safra mais antiga, dividindo a carga quando uma não basta.",
    );
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Safra (opcional)" }));
    const options = within(await screen.findByRole("listbox")).getAllByRole("option");
    expect(options[0]).toHaveTextContent("Deixar o estoque escolher");
    expect(options[1]).toHaveTextContent("Milho 2026");
    expect(options[1]).toHaveTextContent("Mais recente");
    expect(options[2]).not.toHaveTextContent("Mais recente");
    await userEvent.click(options[2]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Relançar no estoque" }));

    await waitFor(() => expect(bodies).toEqual([{ harvest_id: "h1" }]));
  });

  it("shows the producer's balance on each harvest of an exit, for who may read balances", async () => {
    serveHarvests();
    server.use(
      http.get("/stock-balances", ({ response }) =>
        response(200).json({
          data: [aStockBalance({ harvest_id: "h2", quantity: 12_500_000 })],
          meta: { page: 1, per_page: 100, total: 1 },
        }),
      ),
    );
    show(aTicket({ stock_status: "reverted", direction: "outbound" }));

    await userEvent.click(within(await findStatus("Lançamento desfeito")).getByRole("button", { name: "Relançar no estoque" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Safra (opcional)" }));
    const options = within(await screen.findByRole("listbox")).getAllByRole("option");
    await waitFor(() => expect(options[1]).toHaveTextContent("Disponível: 12.500 kg"));
    expect(options[2]).toHaveTextContent("Disponível: 0 kg");
  });

  it("starts on the harvest the ticket already has, and on the stock's choice when that harvest was removed", async () => {
    serveHarvests();
    const kept = show(aTicket({ stock_status: "reverted", harvest_id: "h1", harvest_name: "Milho 2025" }));
    await userEvent.click(within(await findStatus("Lançamento desfeito")).getByRole("button", { name: "Relançar no estoque" }));
    const first = await screen.findByRole("dialog");
    await waitFor(() => expect(within(first).getByRole("combobox", { name: "Safra (opcional)" })).toHaveTextContent("Milho 2025"));
    kept.unmount();

    show(aTicket({ stock_status: "reverted", harvest_id: "h9", harvest_name: null }));
    await userEvent.click(within(await findStatus("Lançamento desfeito")).getByRole("button", { name: "Relançar no estoque" }));
    const second = await screen.findByRole("dialog");
    expect(within(second).getByRole("combobox", { name: "Safra (opcional)" })).toHaveTextContent("Deixar o estoque escolher");
  });

  it("keeps a ticket left without a harvest as it is unless the person picks another choice", async () => {
    serveHarvests();
    const bodies: unknown[] = [];
    server.use(
      http.post("/tickets/{id}/repost", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aTicket({ stock_status: "requested" }) });
      }),
    );
    const kept = show(aTicket({ stock_status: "reverted", without_harvest: true }));
    await userEvent.click(within(await findStatus("Lançamento desfeito")).getByRole("button", { name: "Relançar no estoque" }));
    const first = await screen.findByRole("dialog");
    expect(within(first).getByRole("combobox", { name: "Safra (opcional)" })).toHaveTextContent("Sem safra");
    await userEvent.click(within(first).getByRole("button", { name: "Relançar no estoque" }));
    await waitFor(() => expect(bodies).toEqual([{}]));
    kept.unmount();

    show(aTicket({ stock_status: "reverted", without_harvest: true }));
    await userEvent.click(within(await findStatus("Lançamento desfeito")).getByRole("button", { name: "Relançar no estoque" }));
    const second = await screen.findByRole("dialog");
    await userEvent.click(within(second).getByRole("combobox", { name: "Safra (opcional)" }));
    await userEvent.click(await screen.findByRole("option", { name: "Deixar o estoque escolher" }));
    await userEvent.click(within(second).getByRole("button", { name: "Relançar no estoque" }));
    await waitFor(() => expect(bodies).toEqual([{}, { harvest_id: null }]));
  });

  it("hides the harvest without harvest:read and sends an empty body", async () => {
    show(aTicket({ stock_status: "reverted" }), { membership: restrictedTo("ticket:read", "ticket:update") });
    const bodies: unknown[] = [];
    server.use(
      http.post("/tickets/{id}/repost", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aTicket({ stock_status: "skipped" }) });
      }),
    );
    const success = vi.spyOn(notify, "success");

    await userEvent.click(within(await findStatus("Lançamento desfeito")).getByRole("button", { name: "Relançar no estoque" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).queryByRole("combobox")).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Relançar no estoque" }));

    await waitFor(() => expect(bodies).toEqual([{}]));
    expect(success).toHaveBeenCalledWith("Este ticket não entra no estoque.");
  });

  it("shows 'Relançando…' while it runs", async () => {
    let release: () => void = () => undefined;
    const hold = new Promise<void>((resolve) => {
      release = resolve;
    });
    show(aTicket({ stock_status: "reverted" }), { membership: restrictedTo("ticket:read", "ticket:update") });
    server.use(
      http.post("/tickets/{id}/repost", async ({ response }) => {
        await hold;
        return response(200).json({ data: aTicket({ stock_status: "requested" }) });
      }),
    );

    await userEvent.click(within(await findStatus("Lançamento desfeito")).getByRole("button", { name: "Relançar no estoque" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Relançar no estoque" }));

    expect(await within(dialog).findByRole("button", { name: "Relançando…" })).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled();
    release();
  });

  it.each([
    ["ticket_not_repostable", "Só um ticket recusado pelo estoque ou com o lançamento desfeito pode ser relançado."],
    ["old_ticket_in_review", "Este ticket pode ser o refeito do ticket 900. Revise o ticket 900 antes de relançar."],
  ])("shows the API's refusal %s inside the dialog with a refresh, and disables the confirm", async (code, message) => {
    show(aTicket({ stock_status: "reverted" }), { membership: restrictedTo("ticket:read", "ticket:update") });
    server.use(
      http.post("/tickets/{id}/repost", ({ response }) =>
        response(422).json(errorBody(code, message)),
      ),
    );

    await userEvent.click(within(await findStatus("Lançamento desfeito")).getByRole("button", { name: "Relançar no estoque" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Relançar no estoque" }));

    expect(await within(dialog).findByText(message)).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Relançar no estoque" })).toBeDisabled();
  });

  it("closes into the not-found state when the ticket itself is gone (no harvest sent)", async () => {
    let gone = false;
    server.use(
      http.get("/tickets/{id}", ({ response }) =>
        gone
          ? response(404).json(errorBody("not_found", "Registro não encontrado."))
          : response(200).json({ data: aTicket({ stock_status: "reverted" }) }),
      ),
      http.post("/tickets/{id}/repost", ({ response }) => {
        gone = true;
        return response(404).json(errorBody("not_found", "Registro não encontrado."));
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />, { membership: restrictedTo("ticket:read", "ticket:update") });

    await userEvent.click(within(await findStatus("Lançamento desfeito")).getByRole("button", { name: "Relançar no estoque" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Relançar no estoque" }));

    expect(await screen.findByText("Registro não encontrado")).toBeInTheDocument();
  });
});
