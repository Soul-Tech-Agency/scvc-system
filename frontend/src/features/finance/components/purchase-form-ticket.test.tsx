import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { formatCalendarDate } from "@/lib/formatters";
import { todayInBrasilia } from "@/lib/period";
import { aHarvest, aPartner, aProduct, aStockBalance, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Ticket } from "../api/stock";
import {
  BUYER_ID,
  HARVEST_ID,
  PRODUCER_ID,
  SOY_ID,
  TICKET_ID,
  aBoardPrice,
  aPurchase,
  aTicket,
  sacks,
} from "../test/factories";
import {
  answerNote,
  renderPage,
  serveBoardPrices,
  serveContracts,
  serveHarvests,
  servePartners,
  serveProducts,
  servePurchases,
  serveTickets,
} from "../test/helpers";
import { PurchaseFormPage } from "./purchase-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const OLDER_HARVEST_ID = "01960000-0000-7000-8000-0000000000f9";
const FILLED = "Preenchido pelo ticket 48213, de 14/10/2026. Confira antes de registrar: nada foi salvo ainda.";
const NOT_FOUND = "Ticket não encontrado.";
const UNREADABLE = "Não foi possível ler o ticket.";
const BUYS = ["purchase:create", "partner:read", "product:read", "harvest:read", "board_price:read"];

type Participant = Ticket["participants"][number];

function theProducer(overrides: Partial<Participant> = {}): Participant {
  return {
    alias_id: "01960000-0000-7000-8000-0000000001f4",
    external_id: "15",
    name: "JOAO",
    own_stock: false,
    partner_id: PRODUCER_ID,
    partner_name: "João da Silva",
    partner_type: "producer",
    ...overrides,
  };
}

function aLoad(overrides: Partial<Ticket> = {}): Ticket {
  return aTicket({
    direction: "inbound",
    stock_status: "posted",
    stock_weight_kg: "29700",
    harvest_id: HARVEST_ID,
    harvest_name: "Soja 2025/26",
    second_weighing_at: "2026-10-15T01:30:00Z",
    participants: [theProducer()],
    ...overrides,
  });
}

function setup(tickets: Ticket[]) {
  servePartners([
    aPartner({ id: PRODUCER_ID, name: "João da Silva", types: ["producer"] }),
    aPartner({ id: BUYER_ID, name: "Maria Souza", types: ["producer"] }),
  ]);
  serveProducts([aProduct({ id: SOY_ID })]);
  serveHarvests([aHarvest({ id: HARVEST_ID }), aHarvest({ id: OLDER_HARVEST_ID, name: "Soja 2024/25" })]);
  serveBoardPrices(() => [aBoardPrice({ effective_at: `${todayInBrasilia()}T11:00:00Z` })]);
  serveContracts(() => []);
  serveTickets(tickets);
  const purchases = servePurchases(() => []);
  const bodies: unknown[] = [];
  server.use(
    http.get("/stock-balances", ({ response }) =>
      response(200).json({
        data: [
          aStockBalance({ owner_id: PRODUCER_ID, harvest_id: HARVEST_ID, quantity: sacks(600) }),
          aStockBalance({
            owner_id: PRODUCER_ID,
            harvest_id: OLDER_HARVEST_ID,
            harvest_name: "Soja 2024/25",
            quantity: sacks(900),
          }),
        ],
        meta: { page: 1, per_page: 100, total: 2 },
      }),
    ),
    http.post("/purchases", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(201).json({ negative_balances: [], data: aPurchase({ stock_movement_id: null }) });
    }),
  );
  return { bodies, purchases };
}

function openFromTicket(options: Parameters<typeof renderPage>[1] = {}) {
  return renderPage(<PurchaseFormPage />, { searchParams: `?ticket=${TICKET_ID}`, ...options });
}

function picker(name: string) {
  return screen.getByRole("combobox", { name });
}

function quantity() {
  return screen.getByRole("textbox", { name: "Quantidade" });
}

function register() {
  return screen.getByRole("button", { name: "Registrar compra" });
}

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/\u00a0/g, " ");
}

function expectEmptyForm() {
  expect(quantity()).toHaveValue("");
  expect(picker("Produtor")).not.toHaveTextContent("João da Silva");
  expect(screen.queryByText(/^Preenchido pelo ticket/)).not.toBeInTheDocument();
}

beforeEach(() => resetNavigation());

describe("Registrar compra opened from a ticket", () => {
  it("fills who, what, the ticket's harvest and the final weight, and leaves the date and the note to the person", async () => {
    setup([aLoad()]);
    openFromTicket();
    expect(await screen.findByText(FILLED)).toBeInTheDocument();
    await waitFor(() => expect(picker("Produtor")).toHaveTextContent("João da Silva"));
    await waitFor(() => expect(picker("Produto")).toHaveTextContent("Soja"));
    await waitFor(() => expect(picker("Safra")).toHaveTextContent("Soja 2025/26"));
    expect(screen.queryByText("Sugerida")).not.toBeInTheDocument();
    expect(quantity()).toHaveValue("495,00");
    expect(picker("Unidade")).toHaveTextContent("sc");
    expect(screen.getByRole("textbox", { name: "Data da compra" })).toHaveValue(formatCalendarDate(todayInBrasilia()));
    for (const answer of ["Sim, a nota já está aqui", "Sim, a nota ainda vai chegar", "Não tem nota"]) {
      expect(screen.getByRole("radio", { name: answer })).not.toBeChecked();
    }
  });

  it("opens in quilos when sacas would round the weight, and sends the exact weight", async () => {
    const { bodies } = setup([aLoad({ stock_weight_kg: "29710.5" })]);
    openFromTicket();
    await screen.findByText(FILLED);
    expect(quantity()).toHaveValue("29710,5");
    expect(picker("Unidade")).toHaveTextContent("kg");
    await answerNote();
    await screen.findByText(/^Lousa usada: R\$/);
    await userEvent.click(register());
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ quantity: 29_710_500 });
  });

  it("takes the net weight of a ticket posted before the final weight was kept", async () => {
    setup([aLoad({ stock_weight_kg: null, net_weight_kg: 18_000 })]);
    openFromTicket();
    await screen.findByText(FILLED);
    expect(quantity()).toHaveValue("300,00");
  });

  it.each([
    ["the one the stock picked by the date", { harvest_id: null, posted_harvest_id: HARVEST_ID }, "Soja 2025/26"],
    ["Sem safra, as the stock posted it", { harvest_id: null, posted_without_harvest: true }, "Sem safra"],
    ["the one it was posted in, not the one chosen", { posted_harvest_id: OLDER_HARVEST_ID }, "Soja 2024/25"],
  ])("opens on the harvest where the grain is: %s", async (_, posted, shown) => {
    setup([aLoad(posted)]);
    openFromTicket();
    await screen.findByText(FILLED);
    await waitFor(() => expect(picker("Safra")).toHaveTextContent(shown));
    expect(screen.queryByText("Sugerida")).not.toBeInTheDocument();
  });

  it("suggests today's harvest when nobody chose one and the ticket doesn't say where the grain is", async () => {
    setup([aLoad({ harvest_id: null, harvest_name: null })]);
    openFromTicket();
    await screen.findByText(FILLED);
    await waitFor(() => expect(picker("Safra")).toHaveTextContent("Soja 2024/25"));
    expect(screen.getByText("Sugerida")).toBeInTheDocument();
  });

  it("keeps the ticket that a person left without a harvest on Sem safra", async () => {
    setup([aLoad({ harvest_id: null, harvest_name: null, without_harvest: true })]);
    openFromTicket();
    await screen.findByText(FILLED);
    await waitFor(() => expect(picker("Safra")).toHaveTextContent("Sem safra"));
    expect(screen.queryByText("Sugerida")).not.toBeInTheDocument();
  });

  it("registers what the person changed, as any purchase, and sends nothing about the ticket", async () => {
    const { bodies } = setup([aLoad()]);
    openFromTicket();
    await screen.findByText(FILLED);
    await userEvent.clear(quantity());
    await userEvent.type(quantity(), "300");
    await answerNote();
    await screen.findByText(/^Lousa usada: R\$/);
    await userEvent.click(register());
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({
      producer_id: PRODUCER_ID,
      product_id: SOY_ID,
      harvest_id: HARVEST_ID,
      quantity: sacks(300),
    });
    expect(JSON.stringify(bodies[0])).not.toContain(TICKET_ID);
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith(expect.stringMatching(/^\/comercial\/compras\//)));
    expect(router.push).not.toHaveBeenCalled();
  });

  it("stops saying that it was filled by the ticket once the form is cleared for the next purchase", async () => {
    setup([aLoad()]);
    openFromTicket();
    await screen.findByText(FILLED);
    await answerNote();
    await screen.findByText(/^Lousa usada: R\$/);
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outra" })[0]!);
    await screen.findByText("Compra registrada. Formulário limpo.");
    expectEmptyForm();
  });

  it("stops saying that nothing was saved once an answer is lost", async () => {
    setup([aLoad()]);
    server.use(http.post("/purchases", () => Response.error()));
    openFromTicket();
    await screen.findByText(FILLED);
    await answerNote();
    await screen.findByText(/^Lousa usada: R\$/);
    await userEvent.click(register());
    expect(await screen.findByText(/^Não recebemos a resposta do servidor/)).toBeInTheDocument();
    expect(screen.queryByText(FILLED)).not.toBeInTheDocument();
    expect(quantity()).toHaveValue("495,00");
  });
});

describe("What the producer already sold since the ticket", () => {
  const sold = [
    aPurchase({ id: "01960000-0000-7000-8000-0000000002e5", quantity: sacks(50), purchased_on: "2026-11-03", status: "canceled" }),
    aPurchase({ id: "01960000-0000-7000-8000-0000000002e6", quantity: sacks(495), purchased_on: "2026-10-30" }),
    aPurchase({ id: "01960000-0000-7000-8000-0000000002e7", quantity: sacks(100), purchased_on: "2026-10-29", status: "pending" }),
    aPurchase({ id: "01960000-0000-7000-8000-0000000002e8", quantity: sacks(20), purchased_on: "2026-10-28", status: "reverted" }),
    aPurchase({ id: "01960000-0000-7000-8000-0000000002e9", quantity: sacks(30), purchased_on: "2026-10-20" }),
    aPurchase({ id: "01960000-0000-7000-8000-0000000002ea", quantity: sacks(40), purchased_on: "2026-10-15" }),
  ];
  const INTRO = "João da Silva já vendeu Soja desde 14/10/2026:";

  it("shows the three latest that stand, with the way to each one, and never blocks", async () => {
    setup([aLoad()]);
    const purchases = servePurchases(() => sold);
    openFromTicket();
    const list = within((await screen.findByText(INTRO)).parentElement!);
    expect(list.getAllByRole("listitem").map(plain)).toEqual([
      "495,00 sc em 30/10/2026. Ver a compra (abre em outra aba)",
      "100,00 sc em 29/10/2026. Ver a compra (abre em outra aba)",
      "30,00 sc em 20/10/2026. Ver a compra (abre em outra aba)",
    ]);
    expect(list.getAllByRole("link", { name: /^Ver a compra/ }).map((link) => link.getAttribute("href"))).toEqual([
      "/comercial/compras/01960000-0000-7000-8000-0000000002e6",
      "/comercial/compras/01960000-0000-7000-8000-0000000002e7",
      "/comercial/compras/01960000-0000-7000-8000-0000000002e9",
    ]);
    expect(Object.fromEntries(purchases.queries[0]!)).toMatchObject({
      producer_id: PRODUCER_ID,
      product_id: SOY_ID,
      from: "2026-10-14",
    });
    expect(register()).toBeEnabled();
  });

  it("goes away when another producer is chosen", async () => {
    setup([aLoad()]);
    servePurchases(() => sold);
    openFromTicket();
    await screen.findByText(INTRO);
    await userEvent.click(picker("Produtor"));
    await userEvent.click(await screen.findByRole("option", { name: /^Maria Souza/ }));
    await waitFor(() => expect(screen.queryByText(INTRO)).not.toBeInTheDocument());
  });

  it("isn't asked for by who can't see the purchases", async () => {
    const { purchases } = setup([aLoad()]);
    openFromTicket({ membership: restrictedTo(...BUYS, "ticket:read") });
    expect(await screen.findByText(FILLED)).toBeInTheDocument();
    await waitFor(() => expect(picker("Produtor")).toHaveTextContent("João da Silva"));
    expect(purchases.queries).toHaveLength(0);
  });
});

describe("A ticket that can't fill the purchase", () => {
  const unusable: [string, Ticket[]][] = [
    ["a removed ticket, or one of another company", []],
    ["an exit", [aLoad({ direction: "outbound" })]],
    ["a pesagem avulsa", [aLoad({ third_party: true })]],
    ["a ticket out of the stock", [aLoad({ stock_status: "reverted" })]],
    [
      "the company's own grain",
      [aLoad({ participants: [theProducer({ own_stock: true, partner_id: null, partner_name: null })] })],
    ],
    ["a product that isn't grain", [aLoad({ product: { ...aTicket().product!, product_category: "fertilizer" } })]],
  ];

  it.each(unusable)("opens empty and says so for %s", async (_case, tickets) => {
    setup(tickets);
    openFromTicket();
    expect(await screen.findByText(NOT_FOUND)).toBeInTheDocument();
    expectEmptyForm();
  });

  it("opens empty when the ticket can't be read, keeps what was typed, and fills the rest when it can", async () => {
    setup([]);
    let reads = 0;
    let down = true;
    server.use(
      http.get("/tickets/{id}", ({ response }) => {
        reads += 1;
        return down
          ? response.untyped(Response.json(errorBody("internal", "Erro interno. Tente novamente."), { status: 500 }))
          : response(200).json({ data: aLoad() });
      }),
    );
    openFromTicket();
    expect(await screen.findByText(UNREADABLE)).toBeInTheDocument();
    expectEmptyForm();
    await userEvent.type(quantity(), "10");
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(reads).toBe(2));
    expect(await screen.findByText(UNREADABLE)).toBeInTheDocument();
    expect(quantity()).toHaveValue("10");
    down = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByText(FILLED)).toBeInTheDocument();
    expect(screen.queryByText(UNREADABLE)).not.toBeInTheDocument();
    await waitFor(() => expect(picker("Produtor")).toHaveTextContent("João da Silva"));
    await waitFor(() => expect(picker("Produto")).toHaveTextContent("Soja"));
    await waitFor(() => expect(picker("Safra")).toHaveTextContent("Soja 2025/26"));
    expect(quantity()).toHaveValue("10");
  });

  it("opens today's form, without an error or a request, for who can't see the tickets", async () => {
    setup([]);
    let reads = 0;
    server.use(
      http.get("/tickets/{id}", ({ response }) => {
        reads += 1;
        return response(200).json({ data: aLoad() });
      }),
    );
    openFromTicket({ membership: restrictedTo(...BUYS) });
    await waitFor(() => expect(picker("Produtor")).toHaveFocus());
    expectEmptyForm();
    expect(screen.queryByText(NOT_FOUND)).not.toBeInTheDocument();
    expect(screen.queryByText(UNREADABLE)).not.toBeInTheDocument();
    expect(reads).toBe(0);
  });

  it("opens today's form when the server says that the person can't see the tickets any more", async () => {
    setup([]);
    server.use(
      http.get("/tickets/{id}", ({ response }) =>
        response.untyped(Response.json(errorBody("forbidden", "Você não tem permissão para isso."), { status: 403 })),
      ),
    );
    openFromTicket();
    await waitFor(() => expect(picker("Produtor")).toHaveFocus());
    expectEmptyForm();
    expect(screen.queryByText(NOT_FOUND)).not.toBeInTheDocument();
    expect(screen.queryByText(UNREADABLE)).not.toBeInTheDocument();
  });
});
