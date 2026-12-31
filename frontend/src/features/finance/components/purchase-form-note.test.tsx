import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { invoiceKeys } from "@/lib/records/invoices";
import { seriousAxeViolations } from "@/test/axe";
import { aHarvest, aPartner, aProduct, aStockBalance, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { ALREADY_SAVED, LOST, formAlert, serveRegister } from "@/test/register-retries";
import { restrictedTo } from "@/test/render";

import type { PurchaseDraft } from "../api/purchases";
import type { Ticket } from "../api/stock";
import {
  BUYER_ID,
  CONTRACT_ID,
  CORN_ID,
  HARVEST_ID,
  PRODUCER_ID,
  PURCHASE_ID,
  SOY_ID,
  TICKET_ID,
  aBoardPrice,
  aContract,
  aPurchase,
  aTicket,
  sacks,
} from "../test/factories";
import {
  renderPage,
  serveBoardPrices,
  serveContract,
  serveContracts,
  serveHarvests,
  servePartners,
  serveProducts,
  servePurchases,
} from "../test/helpers";
import { NOTE_ID, aLoadOf, aNoteItem, aPurchaseDraft } from "../test/purchase-draft";
import { PurchaseFormPage } from "./purchase-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const FILLED = "Preenchido pela nota 4821. Confira antes de registrar: nada foi salvo ainda.";
const NOTE_PAGE = `/fiscal/notas/${NOTE_ID}`;
const OLDER_HARVEST_ID = "01960000-0000-7000-8000-0000000000f9";
const ALL_BUT_PURCHASES = [
  "purchase:create",
  "invoice:read",
  "partner:read",
  "product:read",
  "harvest:read",
  "board_price:read",
  "stock_balance:read",
];
const FORBIDDEN = "Sem permissão para ver esta página";

type Answer = PurchaseDraft | { status: 403 | 404 | 422 | 502; code: string; message: string; purchase_id?: string };

function setup(read: Answer | (() => Answer) = aPurchaseDraft()) {
  servePartners([
    aPartner({ id: PRODUCER_ID, name: "João Exemplo", types: ["producer"] }),
    aPartner({ id: BUYER_ID, name: "Maria Exemplo", types: ["producer"] }),
  ]);
  serveProducts([aProduct({ id: SOY_ID })]);
  serveHarvests([aHarvest({ id: HARVEST_ID })]);
  serveBoardPrices(() => [aBoardPrice({ effective_at: `${todayInBrasilia()}T11:00:00Z`, price_per_sack: 12_000 })]);
  const contract = aContract({
    number: "031",
    partner_name: "João Exemplo",
    price_per_sack: 11_800,
    quantity: sacks(1_000),
    missing: sacks(1_000),
  });
  serveContracts(() => [contract]);
  serveContract(() => contract);
  const world = { reads: 0, bodies: [] as Record<string, unknown>[] };
  server.use(
    http.get("/invoices/{id}/purchase-draft", ({ response }) => {
      world.reads += 1;
      const answer = typeof read === "function" ? read() : read;
      if (!("status" in answer)) return response(200).json({ data: answer });
      const { status, code, message, purchase_id } = answer;
      return response.untyped(Response.json({ error: { ...errorBody(code, message).error, purchase_id } }, { status }));
    }),
    http.get("/stock-balances", ({ response }) =>
      response(200).json({
        data: [aStockBalance({ owner_id: PRODUCER_ID, harvest_id: HARVEST_ID, quantity: sacks(900) })],
        meta: { page: 1, per_page: 100, total: 1 },
      }),
    ),
    http.post("/purchases", async ({ request, response }) => {
      world.bodies.push((await request.json()) as Record<string, unknown>);
      return response(201).json({ negative_balances: [], data: aPurchase({ stock_movement_id: null }) });
    }),
  );
  return world;
}

function openFromNote(search = "", options: Parameters<typeof renderPage>[1] = {}) {
  return renderPage(<PurchaseFormPage />, { searchParams: `?nota=${NOTE_ID}${search}`, ...options });
}

const plain = (element: Element | null) => (element?.textContent ?? "").replace(/\u00a0/g, " ");
const picker = (name: string) => screen.getByRole("combobox", { name });
const box = (name: string) => screen.getByRole("textbox", { name });
const summary = () => plain(screen.getByRole("heading", { name: "Resumo" }).closest("section"));
const register = () => screen.getByRole("button", { name: "Registrar compra" });

async function filled() {
  await screen.findByText(FILLED);
  await waitFor(() => expect(picker("Produtor")).toHaveTextContent("Exemplo"));
  await waitFor(() => expect(picker("Produto")).toHaveTextContent("Soja"));
  await waitFor(() => expect(picker("Safra")).toHaveTextContent("Soja 2025/26"));
  await screen.findByText(/^Lousa usada: R\$/);
}

async function retype(name: string, text: string) {
  await userEvent.clear(box(name));
  await userEvent.type(box(name), text);
}

async function choose(field: string, option: RegExp) {
  await userEvent.click(picker(field));
  await userEvent.click(await screen.findByRole("option", { name: option }));
}

beforeEach(() => resetNavigation());

describe("Registrar compra opened from a note", () => {
  it("fills what the note says, shows it, and registers one purchase that names the note", async () => {
    const world = setup();
    openFromNote();
    await filled();

    const notice = screen.getByText(FILLED).closest('[role="status"]');
    expect(plain(notice)).toContain("Item: SOJA EM GRAOS · 30.000 KG a R$ 2,05");
    expect(plain(notice)).toContain("Natureza: VENDA DE PRODUCAO DO ESTABELECIMENTO");
    expect(screen.queryByText("Sem XML")).not.toBeInTheDocument();
    expect(screen.queryByText("Assinatura não verificada")).not.toBeInTheDocument();
    expect(picker("Produtor")).toHaveTextContent("João Exemplo");
    expect(picker("Produto")).toHaveTextContent("Soja");
    expect(screen.getByText("Sugerida")).toBeInTheDocument();
    expect(box("Quantidade")).toHaveValue("500,00");
    expect(box("Data da compra")).toHaveValue("10/03/2026");
    expect(box("Hora da compra")).toHaveValue("09:30");
    expect(screen.getByRole("radio", { name: "Pela lousa do dia" })).toBeChecked();
    expect(box("Preço por saca")).toHaveValue("123,00");
    expect(plain(screen.getByText(/por saca acima da lousa\.$/))).toBe("R$ 3,00 por saca acima da lousa.");
    expect(screen.getByText("Sim, a nota já está aqui · Nota 4821")).toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "Não tem nota" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Registrar e adicionar outra" })).not.toBeInTheDocument();
    expect(screen.queryByText(/^Na nota:/)).not.toBeInTheDocument();
    expect(screen.queryByText(/^O total da nota é/)).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.click(register());
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith(`/comercial/compras/${PURCHASE_ID}`));
    expect(router.push).not.toHaveBeenCalled();
    expect(world.bodies).toHaveLength(1);
    expect(world.bodies[0]).toMatchObject({
      fiscal_invoice_id: NOTE_ID,
      producer_id: PRODUCER_ID,
      product_id: SOY_ID,
      harvest_id: HARVEST_ID,
      quantity: sacks(500),
      purchased_on: "2026-03-10",
      purchased_at: "2026-03-10T09:30:00-03:00",
      price_per_sack: 12_300,
      producer_note: "with_note",
    });
    expect(world.reads).toBe(1);
  });

  it("reads the notes again after registering, and never the draft, which would take the form away", async () => {
    const world = setup();
    const { queryClient } = openFromNote();
    await filled();
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");
    await userEvent.click(register());
    await waitFor(() => expect(router.replace).toHaveBeenCalled());
    expect(invalidate).toHaveBeenCalledWith({ queryKey: invoiceKeys.all });
    expect(world.reads).toBe(1);
  });

  it("wins over a ticket and a contract in the same address", async () => {
    setup();
    openFromNote(`&ticket=${TICKET_ID}&contrato=${CONTRACT_ID}`);
    await filled();
    expect(box("Quantidade")).toHaveValue("500,00");
    expect(screen.queryByText("Ticket não encontrado.")).not.toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Pela lousa do dia" })).toBeChecked();
  });

  it("opens in quilos a quantity that sacas would round", async () => {
    setup(aPurchaseDraft({ quantity: 29_710_500 }));
    openFromNote();
    await screen.findByText(FILLED);
    expect(box("Quantidade")).toHaveValue("29710,5");
    expect(picker("Unidade")).toHaveTextContent("kg");
  });

  it("says how far the purchase is from the note's total, and never blocks", async () => {
    const world = setup();
    openFromNote();
    await filled();
    await retype("Preço por saca", "12200");
    await waitFor(() => expect(summary()).toContain("O total da nota é R$ 61.500,00: R$ 500,00 a mais que esta compra."));
    expect(screen.getByText(/^O total da nota é/).querySelector("svg.text-warning")).toBeInTheDocument();
    await retype("Preço por saca", "12400");
    await waitFor(() => expect(summary()).toContain("O total da nota é R$ 61.500,00: R$ 500,00 a menos que esta compra."));
    await userEvent.click(register());
    await waitFor(() => expect(world.bodies).toHaveLength(1));
    expect(world.bodies[0]).toMatchObject({ price_per_sack: 12_400 });
  });

  it("gives the price to the contract that is chosen, and the note's one back to the lousa", async () => {
    setup();
    openFromNote();
    await filled();
    await userEvent.click(screen.getByRole("radio", { name: "Por um contrato" }));
    await waitFor(() => expect(picker("Contrato")).toHaveTextContent(/031/));
    await waitFor(() => expect(summary()).toContain("R$ 59.000,00"));
    expect(summary()).toContain("O total da nota é R$ 61.500,00: R$ 2.500,00 a mais que esta compra.");
    await userEvent.click(screen.getByRole("radio", { name: "Pela lousa do dia" }));
    await waitFor(() => expect(box("Preço por saca")).toHaveValue("123,00"));
    await userEvent.click(screen.getByRole("radio", { name: "Definir depois" }));
    await waitFor(() => expect(summary()).not.toContain("O total da nota é"));
  });

  it("brings back the price that was typed, not the note's, when the lousa is chosen again", async () => {
    setup();
    openFromNote();
    await filled();
    await retype("Preço por saca", "12200");
    await userEvent.click(screen.getByRole("radio", { name: "Definir depois" }));
    await waitFor(() => expect(screen.queryByRole("textbox", { name: "Preço por saca" })).not.toBeInTheDocument());
    await userEvent.click(screen.getByRole("radio", { name: "Pela lousa do dia" }));
    await waitFor(() => expect(box("Preço por saca")).toHaveValue("122,00"));
  });

  it("sends the note, and no price, of a purchase to be priced later", async () => {
    const world = setup();
    openFromNote();
    await filled();
    await userEvent.click(screen.getByRole("radio", { name: "Definir depois" }));
    await userEvent.click(register());
    await waitFor(() => expect(world.bodies).toHaveLength(1));
    expect(world.bodies[0]).toMatchObject({ fiscal_invoice_id: NOTE_ID, producer_note: "with_note" });
    expect(world.bodies[0]).not.toHaveProperty("price_per_sack");
    expect(world.bodies[0]).not.toHaveProperty("spot_price");
  });

  it("never offers the note's price for the sacas above a contract", async () => {
    setup();
    const contract = aContract({ number: "031", price_per_sack: 11_800, quantity: sacks(300), missing: sacks(300) });
    serveContracts(() => [contract]);
    serveContract(() => contract);
    openFromNote();
    await filled();
    await userEvent.click(screen.getByRole("radio", { name: "Por um contrato" }));
    expect(await screen.findByRole("textbox", { name: "Preço das sacas acima do contrato" })).toHaveValue("118,00");
  });

  it("dates a note of a closed month today, and says why", async () => {
    setup(aPurchaseDraft({ note: { late: true } }));
    openFromNote();
    await filled();
    expect(box("Data da compra")).toHaveValue(formatCalendarDate(todayInBrasilia()));
    expect(box("Data da compra")).toHaveAccessibleDescription(
      "A nota é de 10/03/2026, 09:30. O mês 03/2026 está fechado: a compra sai com a data de hoje.",
    );
  });

  it("asks the hour of a note without its XML, and starts there", async () => {
    setup(
      aPurchaseDraft({
        note: { issued_at: null, source: "pdf_typed", signature: null, nature: null },
        product: { id: SOY_ID, name: "Soja" },
        items_state: "none",
        items: [],
        quantity: null,
        price_per_sack: null,
      }),
    );
    openFromNote();
    const notice = (await screen.findByText(FILLED)).closest('[role="status"]');
    expect(plain(notice)).toContain("Os itens desta nota não puderam ser lidos. Total da nota: R$ 61.500,00.");
    expect(plain(notice)).not.toContain("Confira se é uma venda para você");
    expect(screen.getByText("Sem XML")).toBeInTheDocument();
    expect(plain(notice)).not.toContain("Natureza:");
    expect(box("Data da compra")).toHaveValue("10/03/2026");
    expect(box("Hora da compra")).toHaveValue("");
    await waitFor(() => expect(box("Hora da compra")).toHaveFocus());
    await screen.findByText(/^Lousa usada: R\$/);
    expect(box("Preço por saca")).toHaveValue("");
    await userEvent.click(register());
    expect(await screen.findByText("Informe a hora da compra.")).toBeInTheDocument();
    expect(screen.getByText("Informe a quantidade.")).toBeInTheDocument();
    expect(screen.getByText("Informe o preço por saca.")).toBeInTheDocument();
  });

  it("asks to check whose sale it is when the note's file can't be read", async () => {
    setup(aPurchaseDraft({ items_state: "unreadable", items: [], product: null, quantity: null, price_per_sack: null }));
    openFromNote();
    const notice = (await screen.findByText(FILLED)).closest('[role="status"]');
    expect(plain(notice)).toContain(
      "Os itens desta nota não puderam ser lidos. Total da nota: R$ 61.500,00. Confira se é uma venda para você antes de registrar.",
    );
    expect(screen.queryByText("Sem XML")).not.toBeInTheDocument();
    expect(box("Hora da compra")).toHaveValue("09:30");
  });

  it("lists every item of a note with several, and leaves the rest to the person", async () => {
    setup(
      aPurchaseDraft({
        note: { signature: "absent" },
        product: null,
        quantity: null,
        price_per_sack: null,
        items: [aNoteItem(), aNoteItem({ description: "MILHO EM GRAOS", quantity: "12000", unit_price: "1.00" })],
      }),
    );
    openFromNote();
    const notice = (await screen.findByText(FILLED)).closest('[role="status"]');
    expect(plain(notice)).toContain("SOJA EM GRAOS · 30.000 KG a R$ 2,05");
    expect(plain(notice)).toContain("MILHO EM GRAOS · 12.000 KG a R$ 1,00");
    expect(screen.getByText("Assinatura não verificada")).toBeInTheDocument();
    expect(picker("Produto")).not.toHaveTextContent("Soja");
    expect(box("Quantidade")).toHaveValue("");
    await waitFor(() => expect(picker("Produto")).toHaveFocus());
    expect(screen.queryByText(/^Na nota:/)).not.toBeInTheDocument();
  });

  it("stops the list of a very long note", async () => {
    setup(aPurchaseDraft({ product: null, quantity: null, price_per_sack: null, items: Array.from({ length: 22 }, () => aNoteItem()) }));
    openFromNote();
    await screen.findByText(FILLED);
    expect(screen.getByText("e mais 2 itens")).toBeInTheDocument();
  });

  it("shows the note's own text beside the unit and the product that it couldn't fill", async () => {
    setup(
      aPurchaseDraft({
        product: null,
        quantity: null,
        price_per_sack: null,
        items: [aNoteItem({ quantity: "25", unit: "BAG", unit_price: "1200" })],
      }),
    );
    openFromNote();
    await screen.findByText(FILLED);
    expect(picker("Produto")).toHaveAccessibleDescription("Na nota: SOJA EM GRAOS, NCM 1201.90.00.");
    expect(plain(screen.getByText(/^Na nota: 25 BAG/))).toBe("Na nota: 25 BAG a R$ 1.200,00.");
    expect(box("Quantidade")).toHaveAccessibleDescription(/^Na nota: 25 BAG a/);
  });

  it("accepts another producer, and keeps the note's one in sight", async () => {
    const world = setup();
    openFromNote();
    await filled();
    await choose("Produtor", /^Maria Exemplo/);
    expect(picker("Produtor")).toHaveAccessibleDescription("Na nota: João Exemplo.");
    expect(screen.queryByRole("link", { name: /^Cadastrar parceiro/ })).not.toBeInTheDocument();
    await userEvent.click(register());
    await waitFor(() => expect(world.bodies).toHaveLength(1));
    expect(world.bodies[0]).toMatchObject({ producer_id: BUYER_ID, fiscal_invoice_id: NOTE_ID });
  });

  it.each([
    ["invoice", /^Esta é uma nota de venda para entrega futura: a mercadoria vem depois, em outras notas\./],
    ["trip", /^Esta nota é uma entrega de uma venda para entrega futura: o valor já faz parte dessa venda\./],
  ])("warns above the fields about a note of a future delivery: %s", async (future_delivery, text) => {
    setup(aPurchaseDraft({ future_delivery }));
    openFromNote();
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(register()).toBeEnabled();
  });
});

describe("A note tied to its ticket", () => {
  const BOTH = "Preenchido pela nota 4821 e pelo ticket 48213. Confira antes de registrar: nada foi salvo ainda.";
  const UNREADABLE = "Não foi possível ler o ticket.";

  function setupTied(read: () => Ticket | 404 | 500, draft: Partial<PurchaseDraft> = {}) {
    const world = setup(aPurchaseDraft({ ticket_id: TICKET_ID, ...draft }));
    const tickets = { reads: 0 };
    servePurchases(() => []);
    server.use(
      http.get("/tickets/{id}", ({ response }) => {
        tickets.reads += 1;
        const answer = read();
        if (typeof answer === "object") return response(200).json({ data: answer });
        return response.untyped(Response.json(errorBody("error", "Falhou."), { status: answer }));
      }),
    );
    return { world, tickets };
  }

  it("takes the weight and the harvest from the ticket, the price and the day from the note, and compares both", async () => {
    const { world } = setupTied(() => aLoadOf(PRODUCER_ID, "João Exemplo"));
    openFromNote();
    await screen.findByText(BOTH);
    await waitFor(() => expect(picker("Safra")).toHaveTextContent("Soja 2025/26"));
    await waitFor(() => expect(picker("Produtor")).toHaveTextContent("João Exemplo"));
    expect(screen.queryByText("Sugerida")).not.toBeInTheDocument();
    expect(box("Quantidade")).toHaveValue("495,00");
    expect(box("Quantidade")).toHaveAccessibleDescription(
      /^Peso na nota: 30\.000\skg\. Peso final do ticket 48213: 29\.700\skg, 300\skg a menos\./,
    );
    expect(box("Data da compra")).toHaveValue("10/03/2026");
    expect(box("Preço por saca")).toHaveValue("123,00");
    await waitFor(() => expect(summary()).toContain("O total da nota é R$ 61.500,00: R$ 615,00 a mais que esta compra."));
    expect(await seriousAxeViolations()).toEqual([]);
    await screen.findByText(/^Lousa usada: R\$/);
    await userEvent.click(register());
    await waitFor(() => expect(world.bodies).toHaveLength(1));
    expect(world.bodies[0]).toMatchObject({
      fiscal_invoice_id: NOTE_ID,
      harvest_id: HARVEST_ID,
      quantity: 29_700_000,
      price_per_sack: 12_300,
      purchased_on: "2026-03-10",
    });
    expect(JSON.stringify(world.bodies[0])).not.toContain(TICKET_ID);
  });

  it("leaves empty the producer and the product that the two disagree on, and shows both", async () => {
    setupTied(() =>
      aLoadOf(BUYER_ID, "Maria Exemplo", {
        product: { ...aTicket().product!, product_id: CORN_ID, product_name: "Milho" },
      }),
    );
    openFromNote();
    await screen.findByText(BOTH);
    await waitFor(() => expect(picker("Produtor")).toHaveFocus());
    expect(picker("Produtor")).toHaveAccessibleDescription("Na nota: João Exemplo. No ticket: Maria Exemplo.");
    expect(picker("Produto")).toHaveAccessibleDescription("Na nota: SOJA EM GRAOS, NCM 1201.90.00. No ticket: Milho.");
    expect(box("Quantidade")).toHaveValue("495,00");
    await choose("Produtor", /^João Exemplo/);
    expect(picker("Produtor")).toHaveAccessibleDescription("No ticket: Maria Exemplo.");
  });

  it.each([
    ["was removed", () => 404 as const],
    ["left the stock", () => aLoadOf(PRODUCER_ID, "João Exemplo", { stock_status: "reverted" })],
  ])("fills only what the note says when the ticket %s", async (_, read) => {
    setupTied(read);
    openFromNote();
    await filled();
    expect(box("Quantidade")).toHaveValue("500,00");
    expect(screen.queryByText("Ticket não encontrado.")).not.toBeInTheDocument();
    expect(screen.queryByText(/^Peso na nota/)).not.toBeInTheDocument();
  });

  it("opens by the note when the ticket can't be read, and then fills the weight without erasing what was typed", async () => {
    let down = true;
    setupTied(() => (down ? 500 : aLoadOf(PRODUCER_ID, "João Exemplo")));
    serveHarvests([aHarvest({ id: HARVEST_ID }), aHarvest({ id: OLDER_HARVEST_ID, name: "Soja 2024/25" })]);
    openFromNote();
    await filled();
    expect(screen.getByText(UNREADABLE)).toBeInTheDocument();
    expect(box("Quantidade")).toHaveValue("500,00");
    await retype("Preço por saca", "12200");
    await choose("Safra", /^Soja 2024\/25/);
    down = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    await screen.findByText(BOTH);
    await waitFor(() => expect(box("Quantidade")).toHaveValue("495,00"));
    expect(box("Preço por saca")).toHaveValue("122,00");
    expect(picker("Safra")).toHaveTextContent("Soja 2024/25");
    expect(picker("Produtor")).toHaveTextContent("João Exemplo");
    expect(screen.queryByText(UNREADABLE)).not.toBeInTheDocument();
  });

  it("empties the producer that the ticket, read later, doesn't agree on", async () => {
    let down = true;
    setupTied(() => (down ? 500 : aLoadOf(BUYER_ID, "Maria Exemplo")));
    openFromNote();
    await filled();
    down = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    await screen.findByText(BOTH);
    await waitFor(() => expect(picker("Produtor")).not.toHaveTextContent("João Exemplo"));
    expect(picker("Produtor")).toHaveAccessibleDescription("Na nota: João Exemplo. No ticket: Maria Exemplo.");
    expect(picker("Produtor")).toHaveFocus();
  });

  it("stops offering to read the ticket once a save may have happened", async () => {
    setupTied(() => 500);
    const world = serveRegister("/purchases", { negative_balances: [], data: aPurchase({ stock_movement_id: null }) });
    openFromNote();
    await filled();
    expect(screen.getByText(UNREADABLE)).toBeInTheDocument();
    world.answers = false;
    await userEvent.click(register());
    await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
    expect(screen.queryByText(UNREADABLE)).not.toBeInTheDocument();
  });

  it("doesn't ask for the ticket of who can't see tickets", async () => {
    const { tickets } = setupTied(() => aLoadOf(PRODUCER_ID, "João Exemplo"));
    openFromNote("", { membership: restrictedTo(...ALL_BUT_PURCHASES) });
    await filled();
    expect(box("Quantidade")).toHaveValue("500,00");
    expect(tickets.reads).toBe(0);
  });
});

describe("The producer of a note that nobody registered", () => {
  const unknown = () => aPurchaseDraft({ producer: null });

  it("says who issued it and opens the partner's form in another tab, filled by the note, on the way back here", async () => {
    setup(unknown());
    openFromNote();
    await screen.findByText(FILLED);
    await waitFor(() => expect(picker("Produtor")).toHaveFocus());
    expect(picker("Produtor")).toHaveAccessibleDescription(
      "O emitente da nota não está cadastrado: João Exemplo. Cadastrar parceiro (abre em outra aba)",
    );
    const link = screen.getByRole("link", { name: "Cadastrar parceiro (abre em outra aba)" });
    expect(link).toHaveAttribute("target", "_blank");
    const url = new URL(link.getAttribute("href") ?? "", "http://app.invalid");
    expect(url.pathname).toBe("/parceiros/novo");
    expect(Object.fromEntries(url.searchParams)).toEqual({
      nota: NOTE_ID,
      retorno: `/comercial/compras/nova?nota=${NOTE_ID}`,
    });
  });

  it("doesn't offer the registration to who can't register a partner", async () => {
    setup(unknown());
    openFromNote("", { membership: restrictedTo(...ALL_BUT_PURCHASES) });
    await screen.findByText(FILLED);
    expect(screen.getByText("O emitente da nota não está cadastrado: João Exemplo.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /^Cadastrar parceiro/ })).not.toBeInTheDocument();
  });

  it("comes back with the partner chosen, and takes the partner off the address", async () => {
    setup(unknown());
    const updates: string[] = [];
    const onUrlUpdate: OnUrlUpdateFunction = ({ queryString }) => updates.push(queryString);
    openFromNote(`&parceiro=${BUYER_ID}`, { onUrlUpdate });
    await screen.findByText(FILLED);
    await waitFor(() => expect(picker("Produtor")).toHaveTextContent("Maria Exemplo"));
    await waitFor(() => expect(updates.at(-1)).toBe(`?nota=${NOTE_ID}`));
    expect(picker("Produtor")).toHaveTextContent("Maria Exemplo");
  });
});

describe("A note that can't open a purchase", () => {
  it.each([
    ["invoice_has_title", "Esta nota já gerou uma conta. Remova a conta para ligar a nota a outra operação."],
    ["invoice_linked_to_title", "Esta nota já está ligada a uma conta."],
    ["invoice_operation_has_title", "Esta nota está ligada a um frete que já gera a conta."],
    ["period_closed", "O mês 03/2026 está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês."],
    ["invalid", "Só uma NF-e recebida de outro emitente abre uma compra."],
    [
      "fiscal_note_is_entry",
      "Esta é uma nota de entrada de outra empresa e não abre uma compra. Se ela comprou de você, registre a venda.",
    ],
  ])("says the server's reason in place of the form: %s", async (code, message) => {
    setup({ status: 422, code, message });
    openFromNote();
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para a nota" })).toHaveAttribute("href", NOTE_PAGE);
    expect(screen.queryByRole("link", { name: "Ver a compra" })).not.toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Produtor" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  const used = {
    status: 422 as const,
    code: "invoice_has_purchase",
    message: "Esta nota já tem uma compra. Para usar a nota de novo, estorne a compra.",
    purchase_id: PURCHASE_ID,
  };

  it("goes to the purchase that already has the note, for who can see it", async () => {
    setup(used);
    openFromNote();
    expect(await screen.findByText(used.message)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a compra" })).toHaveAttribute("href", `/comercial/compras/${PURCHASE_ID}`);
  });

  it("only says it to who can't see purchases", async () => {
    setup(used);
    openFromNote("", { membership: restrictedTo(...ALL_BUT_PURCHASES) });
    expect(await screen.findByText(used.message)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver a compra" })).not.toBeInTheDocument();
  });

  it("says that a removed note, or one of another company, wasn't found", async () => {
    setup({ status: 404, code: "not_found", message: "Registro não encontrado." });
    openFromNote();
    expect(await screen.findByText("Nota não encontrada.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver as notas" })).toHaveAttribute("href", "/fiscal/notas");
    expect(screen.queryByRole("combobox", { name: "Produtor" })).not.toBeInTheDocument();
  });

  it("offers to read the note again when the reading fails, and never opens an empty form", async () => {
    let down = true;
    const world = setup(() =>
      down ? { status: 502, code: "gateway_error", message: "Serviço externo indisponível. Tente novamente em instantes." } : aPurchaseDraft(),
    );
    openFromNote();
    expect(await screen.findByText("Não foi possível carregar a nota.")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Produtor" })).not.toBeInTheDocument();
    down = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    await filled();
    expect(world.reads).toBe(2);
  });

  it("is refused, without a request, to who can't read notes", async () => {
    const world = setup();
    openFromNote("", { membership: restrictedTo(...ALL_BUT_PURCHASES.filter((each) => each !== "invoice:read")) });
    expect(await screen.findByRole("heading", { level: 1, name: FORBIDDEN })).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Produtor" })).not.toBeInTheDocument();
    expect(world.reads).toBe(0);
  });

  it("is refused when the server says that the person can't read notes any more", async () => {
    setup({ status: 403, code: "forbidden", message: "Você não tem permissão para esta ação." });
    openFromNote();
    expect(await screen.findByRole("heading", { level: 1, name: FORBIDDEN })).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Produtor" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Voltar para a nota" })).not.toBeInTheDocument();
  });
});

describe("Leaving and sending a purchase opened from a note", () => {
  it("goes back to the note on Cancelar", async () => {
    setup();
    openFromNote();
    await filled();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.push).toHaveBeenCalledWith(NOTE_PAGE);
  });

  it("goes back to the note, once saved, for who can't see purchases", async () => {
    setup();
    openFromNote("", { membership: restrictedTo(...ALL_BUT_PURCHASES) });
    await filled();
    await userEvent.click(register());
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith(NOTE_PAGE));
  });

  it("keeps what was typed when somebody used the note first, shows their purchase, and reads the notes again", async () => {
    setup();
    server.use(
      http.post("/purchases", ({ response }) =>
        response.untyped(
          Response.json(
            {
              error: {
                ...errorBody("invoice_has_purchase", "Esta nota já tem uma compra. Para usar a nota de novo, estorne a compra.").error,
                purchase_id: PURCHASE_ID,
              },
            },
            { status: 422 },
          ),
        ),
      ),
    );
    const { queryClient } = openFromNote();
    await filled();
    await retype("Quantidade", "450");
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");
    await userEvent.click(register());
    await waitFor(() => expect(formAlert()).toHaveTextContent(/^Esta nota já tem uma compra\./));
    expect(screen.getByRole("link", { name: "Ver a compra (abre em outra aba)" })).toHaveAttribute(
      "href",
      `/comercial/compras/${PURCHASE_ID}`,
    );
    expect(box("Quantidade")).toHaveValue("450");
    expect(invalidate).toHaveBeenCalledWith({ queryKey: invoiceKeys.all });
    expect(router.replace).not.toHaveBeenCalled();
  });

  it("keeps what was typed when the note turns out to be another company's entry note", async () => {
    const message =
      "Esta é uma nota de entrada de outra empresa e não abre uma compra. Se ela comprou de você, registre a venda.";
    setup();
    server.use(
      http.post("/purchases", ({ response }) =>
        response.untyped(Response.json(errorBody("fiscal_note_is_entry", message), { status: 422 })),
      ),
    );
    openFromNote();
    await filled();
    await userEvent.click(register());
    await waitFor(() => expect(formAlert()).toHaveTextContent(message));
    expect(box("Quantidade")).toHaveValue("500,00");
    expect(screen.queryByRole("link", { name: /^Ver a compra/ })).not.toBeInTheDocument();
  });

  it("sends exactly the same again after a lost answer, and no longer says that nothing was saved", async () => {
    setup();
    const world = serveRegister("/purchases", { negative_balances: [], data: aPurchase({ stock_movement_id: null }) });
    const info = vi.spyOn(notify, "info");
    openFromNote();
    await filled();
    world.answers = false;
    await userEvent.click(register());
    await waitFor(() => expect(formAlert()).toHaveTextContent(LOST));
    expect(screen.queryByText(FILLED)).not.toBeInTheDocument();
    expect(screen.getByText("Preenchido pela nota 4821.")).toBeInTheDocument();
    world.answers = true;
    await userEvent.click(register());
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith(`/comercial/compras/${PURCHASE_ID}`));
    expect(world.sent[1]).toEqual(world.sent[0]);
    expect(world.sent[0].body).toMatchObject({ fiscal_invoice_id: NOTE_ID });
    expect(world.saved.size).toBe(1);
    expect(info).toHaveBeenCalledWith(ALREADY_SAVED);
  });
});
