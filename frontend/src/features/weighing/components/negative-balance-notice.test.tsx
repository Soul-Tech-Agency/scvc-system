import { configure, screen, waitFor, within } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aCompany, aStockBalance, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Ticket } from "../api/tickets";
import { TICKET_ID, aTicket, aTicketParticipant, aTicketProduct } from "../test/factories";
import { renderPage, serveTicket } from "../test/helpers";
import { TicketPage } from "./ticket-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 8_000 });

const HARVEST_ID = "01960000-0000-7000-8000-0000000000f7";
const PRODUCER_TITLE = "O saldo do produtor ficou negativo";
const COMPANY_TITLE = "O estoque da companhia ficou negativo";
const own = aTicketParticipant({ partner_id: null, partner_name: null, own_stock: true });
const negative = { harvest_id: HARVEST_ID, harvest_name: "Milho 2026", quantity_kg: "-2540.5" };
const moved = {
  own_stock: false,
  partner_id: "01960000-0000-7000-8000-000000000a91",
  partner_name: "João da Silva",
  product_id: "01960000-0000-7000-8000-0000000000d1",
  product_name: "Milho",
  product_category: "grain",
};
const linkedToday = {
  participants: [
    aTicketParticipant({ partner_id: "01960000-0000-7000-8000-000000000a92", partner_name: "Maria de Souza" }),
  ],
  product: aTicketProduct({
    product_id: "01960000-0000-7000-8000-0000000000d2",
    product_name: "Adubo",
    product_category: "fertilizer",
  }),
};

function load(overrides: Parameters<typeof aTicket>[0] = {}) {
  return aTicket({ direction: "outbound", stock_negative_balance: negative, ...overrides });
}

function show(ticket: Ticket, options: Parameters<typeof renderPage>[1] = {}) {
  serveTicket(ticket);
  return renderPage(<TicketPage id={TICKET_ID} />, options);
}

function serveBalanceNow(quantity: number | "fails") {
  const queries: Record<string, string>[] = [];
  server.use(
    http.get("/stock-balances", ({ request, response }) => {
      queries.push(Object.fromEntries(new URL(request.url).searchParams));
      if (quantity === "fails") return response(500).json(errorBody("internal", "Erro inesperado."));
      return response(200).json(pageOf(quantity < 0 ? [aStockBalance({ quantity, negative: true })] : [], 1));
    }),
  );
  return queries;
}

async function findNotice(title: string) {
  const notice = (await screen.findByText(title)).closest("[data-slot='alert']");
  if (!(notice instanceof HTMLElement)) throw new Error("No notice");
  return notice;
}

beforeEach(() => {
  resetNavigation();
});

describe("the notice of a ticket that left a balance negative", () => {
  it("says whose balance it was, how much is missing and what covers it, and opens that balance", async () => {
    const queries = serveBalanceNow(-2_540_500);
    const ticket = load();
    show(ticket);

    const notice = await findNotice(PRODUCER_TITLE);
    await waitFor(() =>
      expect(notice).toHaveTextContent(
        "Para cobrir, registre a entrada que faltou, a venda da empresa para ele ou uma transferência de outro parceiro.",
      ),
    );
    expect(notice).toHaveTextContent(
      "Este ticket deixou o saldo de João da Silva em −2.540,5 kg (−42,34 sc) de Milho, na safra Milho 2026.",
    );
    const productId = ticket.product?.product_id;
    const ownerId = ticket.participants[0]?.partner_id;
    expect(within(notice).getByRole("link", { name: "Ver saldo" })).toHaveAttribute(
      "href",
      `/estoque/saldos?produto=${productId}&dono=${ownerId}&safra=${HARVEST_ID}`,
    );
    expect(queries).toEqual([
      { negative: "true", product_id: productId, owner_id: ownerId, harvest_id: HARVEST_ID, per_page: "1" },
    ]);
  });

  it("offers the transfer that covers what is missing today, not what the ticket left", async () => {
    serveBalanceNow(-1_000_000);
    const ticket = load();
    show(ticket);

    const notice = await findNotice(PRODUCER_TITLE);
    const address = `produto=${ticket.product?.product_id}&destino=${ticket.participants[0]?.partner_id}&safra=${HARVEST_ID}`;
    await waitFor(() =>
      expect(within(notice).getByRole("link", { name: "Registrar transferência" })).toHaveAttribute(
        "href",
        `/estoque/movimentos/novo?tipo=transfer&${address}&quantidade=1000000`,
      ),
    );
  });

  it("leaves the quantity out of the transfer when today's balance isn't known, and offers it only to who may", async () => {
    const ticket = load({
      participants: [own],
      stock_negative_balance: { harvest_id: null, harvest_name: null, quantity_kg: null },
    });
    const allowed = show(ticket, { membership: restrictedTo("ticket:read", "movement:create") });
    expect(
      within(await findNotice(COMPANY_TITLE)).getByRole("link", { name: "Registrar transferência" }),
    ).toHaveAttribute(
      "href",
      `/estoque/movimentos/novo?tipo=transfer&produto=${ticket.product?.product_id}&destino=companhia&safra=sem-safra`,
    );
    allowed.unmount();

    show(ticket, { membership: restrictedTo("ticket:read", "stock_entry_exit:create") });
    expect(within(await findNotice(COMPANY_TITLE)).queryByRole("link")).not.toBeInTheDocument();
  });

  it("speaks of the company's own stock, and of a purchase only where grain is bought", async () => {
    const queries = serveBalanceNow(-2_540_500);
    const ticket = load({
      participants: [own],
      stock_negative_balance: { ...negative, harvest_id: null, harvest_name: null },
    });
    const { unmount } = show(ticket);

    const notice = await findNotice(COMPANY_TITLE);
    expect(notice).toHaveTextContent(
      "Este ticket deixou o estoque da companhia em −2.540,5 kg (−42,34 sc) de Milho, sem safra.",
    );
    expect(notice).toHaveTextContent(
      "a entrada que faltou, uma compra de grão ou uma transferência de outro saldo.",
    );
    const productId = ticket.product?.product_id;
    expect(within(notice).getByRole("link", { name: "Ver saldo" })).toHaveAttribute(
      "href",
      `/estoque/saldos?produto=${productId}&dono=companhia&safra=sem-safra`,
    );
    await waitFor(() =>
      expect(queries).toEqual([
        { negative: "true", product_id: productId, company_stock: "true", without_harvest: "true", per_page: "1" },
      ]),
    );
    unmount();

    show(ticket, { company: aCompany({ kind: "farm" }) });
    expect(await findNotice(COMPANY_TITLE)).toHaveTextContent(
      "a entrada que faltou ou uma transferência de outro saldo.",
    );
  });

  it("gives no number, no link and no reading to who can't see balances, and says whom to ask", async () => {
    const queries = serveBalanceNow(-2_540_500);
    show(load({ stock_negative_balance: { ...negative, quantity_kg: null } }), {
      membership: restrictedTo("ticket:read"),
    });

    const notice = await findNotice(PRODUCER_TITLE);
    expect(notice).toHaveTextContent(
      "Este ticket deixou negativo o saldo de João da Silva em Milho, na safra Milho 2026.",
    );
    expect(notice).toHaveTextContent(
      "Se ainda não foi coberto, peça a quem lança no estoque a entrada que faltou, a venda da empresa para ele ou uma transferência de outro parceiro.",
    );
    expect(notice).not.toHaveTextContent(/−|\bkg\b|\bsc\b/);
    expect(within(notice).queryByRole("link")).not.toBeInTheDocument();
    expect(queries).toEqual([]);
  });

  it.each([
    [load(), PRODUCER_TITLE, "Hoje o saldo de João da Silva não está negativo em Milho, na safra Milho 2026."],
    [load({ participants: [own] }), COMPANY_TITLE, "Hoje o estoque da companhia não está negativo em Milho, na safra Milho 2026."],
  ])("stays true after somebody covers the balance, and asks for nothing more (%#)", async (ticket, title, settled) => {
    serveBalanceNow(0);
    show(ticket);

    expect(await screen.findByText(settled)).toBeInTheDocument();
    const notice = await findNotice(title);
    expect(notice).not.toHaveTextContent(/registre|cobrir|Ver saldo/);
  });

  it("doesn't say the balance is still negative when today's balance can't be read", async () => {
    const queries = serveBalanceNow("fails");
    show(load());

    const notice = await findNotice(PRODUCER_TITLE);
    await waitFor(() => expect(queries.length).toBeGreaterThan(0));
    expect(notice).toHaveTextContent("Se ainda não foi coberto, registre a entrada que faltou");
    expect(notice).not.toHaveTextContent("Para cobrir");
  });

  it("names no harvest and no sacks for a partner's product that isn't grain", async () => {
    const queries = serveBalanceNow(-2_540_500);
    const ticket = load({
      product: aTicketProduct({ product_name: "Semente de milho", product_category: "seed" }),
      stock_negative_balance: { ...negative, harvest_id: null, harvest_name: null },
    });
    show(ticket);

    const notice = await findNotice(PRODUCER_TITLE);
    expect(notice).toHaveTextContent(
      "Este ticket deixou o saldo de João da Silva em −2.540,5 kg de Semente de milho.",
    );
    expect(within(notice).getByRole("link", { name: "Ver saldo" })).toHaveAttribute(
      "href",
      expect.stringMatching(/&safra=todas$/),
    );
    await waitFor(() => expect(queries).toHaveLength(1));
    expect(queries[0]).not.toHaveProperty("without_harvest");
  });

  it("speaks of the balance the ticket moved, not of whom its codes are linked to today", async () => {
    const queries = serveBalanceNow(-2_540_500);
    show(load({ ...linkedToday, stock_negative_balance: { ...negative, of: moved } }));

    const notice = await findNotice(PRODUCER_TITLE);
    expect(notice).toHaveTextContent(
      "Este ticket deixou o saldo de João da Silva em −2.540,5 kg (−42,34 sc) de Milho, na safra Milho 2026.",
    );
    expect(within(notice).getByRole("link", { name: "Ver saldo" })).toHaveAttribute(
      "href",
      `/estoque/saldos?produto=${moved.product_id}&dono=${moved.partner_id}&safra=${HARVEST_ID}`,
    );
    await waitFor(() =>
      expect(queries).toEqual([
        {
          negative: "true",
          product_id: moved.product_id,
          owner_id: moved.partner_id,
          harvest_id: HARVEST_ID,
          per_page: "1",
        },
      ]),
    );
  });

  it("speaks of the company's stock when the ticket moved it, though the code is a partner's today", async () => {
    const queries = serveBalanceNow(-2_540_500);
    const of = { ...moved, own_stock: true, partner_id: null, partner_name: null };
    show(load({ ...linkedToday, stock_negative_balance: { ...negative, of } }));

    expect(await findNotice(COMPANY_TITLE)).toHaveTextContent(
      "Este ticket deixou o estoque da companhia em −2.540,5 kg (−42,34 sc) de Milho, na safra Milho 2026.",
    );
    await waitFor(() => expect(queries).toHaveLength(1));
    expect(queries[0]).toMatchObject({ product_id: moved.product_id, company_stock: "true" });
  });

  it("says that the partner and the product were removed, never naming the ones linked today", async () => {
    serveBalanceNow(-2_540_500);
    const of = { ...moved, partner_name: null, product_name: null, product_category: null };
    show(load({ ...linkedToday, stock_negative_balance: { ...negative, of } }));

    const notice = await findNotice(PRODUCER_TITLE);
    expect(notice).toHaveTextContent(
      "Este ticket deixou o saldo de um parceiro removido em −2.540,5 kg de um produto removido, na safra Milho 2026.",
    );
    expect(within(notice).getByRole("link", { name: "Ver saldo" })).toHaveAttribute(
      "href",
      expect.stringContaining(`dono=${moved.partner_id}`),
    );
  });

  it.each([
    ["left no balance negative", load({ stock_negative_balance: null })],
    ["is leaving the stock", load({ stock_status: "reversal_requested" })],
  ])("isn't there on a ticket that %s", async (_why, ticket) => {
    show(ticket);

    await screen.findByRole("heading", { level: 2, name: /Situação no estoque/ });
    expect(screen.queryByText(PRODUCER_TITLE)).not.toBeInTheDocument();
  });
});
