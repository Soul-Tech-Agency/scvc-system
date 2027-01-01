import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aCompany, anInvoice, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { FutureDelivery } from "../api/future-delivery";
import { notePurchaseOf } from "../lib/note-purchase";
import { renderPage } from "../test/helpers";
import { InvoicePage } from "./invoice-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Note = ReturnType<typeof anInvoice>;

const ID = "01960000-0000-7000-8000-0000000000e1";
const PURCHASE_ID = "01960000-0000-7000-8000-0000000000f1";
const OTHER_ID = "01960000-0000-7000-8000-0000000000f2";

const GRAIN = "Registrar compra de grão a partir da nota";
const SUPPLIES = "Registrar compra de insumos a partir da nota";
const BILL = "Criar conta a pagar a partir das duplicatas";
const LINK = "Ligar a uma compra já registrada";
const FORM = `/financeiro/compras-de-insumos/nova?nota=${ID}`;
const PURCHASE = `/financeiro/compras-de-insumos/${PURCHASE_ID}`;
const STAYS = "A compra desta nota continua valendo: o estoque e a conta não mudam. Se ela não vale mais, ";

const farm = { company: aCompany({ kind: "farm" }) };
const duplicatas = { state: "read", count: 2, total: 3_150_000 };
const fromNote = { id: PURCHASE_ID, purchased_on: "2026-11-12", status: "registered", opened_from_note: true };
const byHand = { ...fromNote, opened_from_note: false };
const canceled = { ...fromNote, status: "canceled" };
const reverted = { ...fromNote, status: "reverted" };
const ticket = {
  id: "01960000-0000-7000-8000-000000000801",
  code: "48250",
  day: "2026-11-12",
  weight_kg: "10000",
  inbound: true,
  removed: false,
};

function received(extra: Record<string, unknown> = {}): Note {
  return {
    ...anInvoice({
      id: ID,
      direction: "received",
      number: "5120",
      series: null,
      issuer_name: "Fornecedor Exemplo",
      issuer_document: "98765432000110",
      recipient_name: null,
      recipient_document: null,
      operation: null,
      operation_id: null,
      issue: null,
      files: [{ kind: "received_xml", content_type: "application/xml", size: 12_000 }],
    }),
    purchase: null,
    input_purchase: null,
    ...extra,
  };
}

function linked(purchase: unknown, extra: Record<string, unknown> = {}): Note {
  return received({ operation: "input_purchase", operation_id: PURCHASE_ID, input_purchase: purchase, ...extra });
}

function serve(...notes: Note[]) {
  let reads = 0;
  server.use(
    http.get("/invoices/{id}", ({ response }) => {
      const note = notes[Math.min(reads, notes.length - 1)];
      reads += 1;
      return response(200).json({ data: note });
    }),
    http.get("/invoices", ({ response }) => response(200).json(pageOf([]))),
  );
}

const loaded = () => screen.findByRole("heading", { level: 2, name: "A nota" });
const options = () => screen.queryByRole("region", { name: "O que fazer com esta nota" });

function offered(): (string | null)[] {
  return [...(options()?.querySelectorAll("a, button") ?? [])].map((option) => option.textContent);
}

async function openMenu() {
  await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
  return within(await screen.findByRole("menu"));
}

beforeEach(() => resetNavigation());

describe("Registrar compra de insumos a partir da nota (#184, AC-1)", () => {
  it("comes right after the grain's in a grain merchant", async () => {
    serve(received({ duplicatas }));
    renderPage(<InvoicePage id={ID} />);

    await loaded();
    expect(offered()).toEqual([GRAIN, SUPPLIES, BILL, LINK]);
    expect(screen.getByRole("link", { name: SUPPLIES })).toHaveAttribute("href", FORM);
    expect(screen.getByRole("link", { name: SUPPLIES })).toHaveAttribute("data-variant", "outline");
    expect(await seriousAxeViolations()).toEqual([]);

    const items = (await openMenu()).getAllByRole("menuitem");
    expect(items[0]).toHaveTextContent(GRAIN);
    expect(items[1]).toHaveTextContent(SUPPLIES);
    expect(items[1]).toHaveAttribute("href", FORM);
  });

  it("opens the section in a farm, with the bill and nothing of grain", async () => {
    serve(received({ duplicatas }));
    renderPage(<InvoicePage id={ID} />, farm);

    await loaded();
    expect(offered()).toEqual([SUPPLIES, BILL]);
    expect(screen.getByRole("link", { name: SUPPLIES })).toHaveAttribute("data-variant", "default");
    expect(within(screen.getByRole("region", { name: "Duplicatas" })).queryByRole("button")).toBeNull();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it.each<[string[], string[]]>([
    [["input_purchase:create"], [SUPPLIES]],
    [["purchase:create"], [GRAIN]],
    [["input_purchase:read", "invoice:update"], []],
  ])("with %s, offers %s", async (permissions, expected) => {
    serve(received());
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read", ...permissions) });

    await loaded();
    expect(offered()).toEqual(expected);
  });

  it.each<[string, Note]>([
    ["a CT-e", received({ kind: "cte" })],
    ["a note the company issued", received({ company_role: "issuer" })],
    ["a note that made a bill", received({ title: { id: "t1", kind: "payable", description: "NF-e 5120" } })],
    ["a note linked to a freight", received({ operation: "freight", operation_id: OTHER_ID })],
    ["a note with a purchase of grain", received({ purchase: { ...fromNote, status: "pending" } })],
    ["a note linked by hand to one of supplies", linked(byHand)],
    ["an entry its issuer issued", received({ is_entry: true })],
    ["a note tied to a ticket", received({ ticket })],
  ])("isn't offered on %s", async (_case, note) => {
    serve(note);
    renderPage(<InvoicePage id={ID} />, farm);

    await loaded();
    expect(options()).toBeNull();
    expect((await openMenu()).queryByRole("menuitem", { name: SUPPLIES })).toBeNull();
  });

  it.each<[string, Record<string, unknown>, string[]]>([
    ["an entry its issuer issued, which opens no purchase and no bill", { is_entry: true }, [LINK]],
    ["a note tied to a ticket, which only the supplies refuse", { ticket }, [GRAIN, BILL, LINK]],
    ["an exit", { is_entry: false }, [GRAIN, SUPPLIES, BILL, LINK]],
    ["a note whose XML can't be read", { is_entry: null }, [GRAIN, SUPPLIES, BILL, LINK]],
  ])("in a grain merchant, on %s, offers what its forms accept", async (_case, extra, expected) => {
    serve(received({ duplicatas, ...extra }));
    renderPage(<InvoicePage id={ID} />);

    await loaded();
    expect(offered()).toEqual(expected);
    const menu = await openMenu();
    expect(menu.queryAllByRole("menuitem", { name: GRAIN })).toHaveLength(expected.includes(GRAIN) ? 1 : 0);
    expect(menu.queryAllByRole("menuitem", { name: SUPPLIES })).toHaveLength(expected.includes(SUPPLIES) ? 1 : 0);
    expect(menu.queryAllByRole("menuitem", { name: BILL })).toHaveLength(expected.includes(BILL) ? 1 : 0);
  });

  it("keeps the count of the duplicatas of an entry its issuer issued, without the bill", async () => {
    serve(received({ duplicatas, is_entry: true }));
    renderPage(<InvoicePage id={ID} />, farm);

    await loaded();
    expect(options()).toBeNull();
    const section = screen.getByRole("region", { name: "Duplicatas" });
    expect(section).toHaveTextContent("2 duplicatas");
    expect(within(section).queryByRole("button")).toBeNull();
  });

  it("completes the sentence of the contract on a note for future delivery", async () => {
    const sale: FutureDelivery = {
      company_role: "recipient",
      kind: "invoice",
      invoice_note: null,
      link_suggestion: null,
      another_input_purchase: false,
    };
    serve(received());
    server.use(http.get("/invoices/{id}/future-delivery", ({ response }) => response(200).json({ data: sale })));
    renderPage(<InvoicePage id={ID} />);

    expect(await screen.findByText(/^Se for grão, .* Se for insumo, registre a compra de insumos\.$/)).toBeInTheDocument();
  });
});

describe("a note that has a purchase of supplies (AC-9, AC-12 and AC-16)", () => {
  it.each([
    ["opened from it", fromNote, "Compra de insumos de 12/11/2026"],
    ["linked by hand", byHand, "Compra de insumos de 12/11/2026"],
    ["undone with a payment on its bill", reverted, "Compra de insumos de 12/11/2026 · Desfeita"],
  ])("shows the purchase %s and starts no other", async (_case, purchase, text) => {
    serve(linked(purchase, { duplicatas }));
    renderPage(<InvoicePage id={ID} />);

    await loaded();
    expect(screen.getByText(text)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a compra" })).toHaveAttribute("href", PURCHASE);
    expect(options()).toBeNull();
    expect(screen.queryByRole("button", { name: BILL })).toBeNull();
    expect((await openMenu()).getByRole("menuitem", { name: "Ver a compra" })).toHaveAttribute("href", PURCHASE);
  });

  it.each([
    ["opened from it is in force", fromNote, false],
    ["linked by hand is in force", byHand, false],
    ["can't be read", { hidden: true }, false],
    ["was undone with a payment on its bill", reverted, true],
  ])("offers a ticket only while the stock has no goods of it: the purchase %s", async (_case, purchase, offers) => {
    serve(linked(purchase));
    renderPage(<InvoicePage id={ID} />);

    await loaded();
    expect(screen.queryAllByRole("button", { name: "Ligar a um ticket" })).toHaveLength(offers ? 1 : 0);
  });

  it("says only that there is one to who can't read it", async () => {
    serve(linked({ hidden: true }));
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read", "input_purchase:create") });

    await loaded();
    expect(screen.getByText("Esta nota já tem uma compra.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver a compra" })).toBeNull();
    expect(options()).toBeNull();
  });

  it("is free again once the purchase is canceled", async () => {
    serve(linked(canceled));
    renderPage(<InvoicePage id={ID} />);

    await loaded();
    expect(screen.getByText("Compra de insumos de 12/11/2026 · Cancelada")).toBeInTheDocument();
    expect(offered()).toEqual([GRAIN, SUPPLIES, LINK]);
    expect(screen.getByRole("button", { name: "Ligar a um ticket" })).toBeInTheDocument();
  });

  it("is free again also for who can't read it, and doesn't hear of a purchase", async () => {
    serve(linked(null));
    renderPage(<InvoicePage id={ID} />, {
      ...farm,
      membership: restrictedTo("invoice:read", "input_purchase:create"),
    });

    await loaded();
    expect(offered()).toEqual([SUPPLIES]);
    expect(screen.getByText("Sem operação")).toBeInTheDocument();
    expect(screen.queryByText("Compra de insumos")).toBeNull();
  });

  it("waits for the link and says when it came", async () => {
    serve(received({ input_purchase: fromNote }), linked(fromNote));
    renderPage(<InvoicePage id={ID} />, farm);

    expect(await screen.findByText("Ligando a nota…")).toHaveAttribute("role", "status");
    expect(screen.getByRole("link", { name: "Ver a compra" })).toHaveAttribute("href", PURCHASE);
    expect(options()).toBeNull();
    expect(await screen.findByText("Nota ligada à compra.", undefined, { timeout: 10_000 })).toBeInTheDocument();
    expect(screen.queryByText("Ligando a nota…")).toBeNull();
  });

  it("follows the purchase in force when another one was canceled", () => {
    const grain = { ...canceled, id: OTHER_ID };
    const note = received({ operation: "purchase", operation_id: OTHER_ID, purchase: grain, input_purchase: fromNote });

    expect(notePurchaseOf(note)).toMatchObject({ operation: "input_purchase", id: PURCHASE_ID });
  });

  it.each([
    ["not changed while the purchase is in force", byHand, false],
    ["not changed when the purchase can't be read", { hidden: true }, false],
    ["changed once the purchase was undone with a payment on its bill", reverted, true],
  ])("lets a ticket tied before be untied, and %s", async (_case, purchase, changes) => {
    serve(linked(purchase, { ticket }));
    renderPage(<InvoicePage id={ID} />);

    await screen.findByRole("link", { name: /^Ticket 48250 · / });
    const menu = await openMenu();
    expect(menu.getByRole("menuitem", { name: "Desligar do ticket" })).toBeInTheDocument();
    expect(menu.queryAllByRole("menuitem", { name: "Trocar ticket" })).toHaveLength(changes ? 1 : 0);
  });
});

describe("removing a note that has a purchase of supplies (AC-17)", () => {
  async function askToRemove(note: Note, options?: Parameters<typeof renderPage>[1]) {
    serve(note);
    renderPage(<InvoicePage id={ID} />, options);
    await userEvent.click((await screen.findAllByRole("button", { name: "Remover nota" }))[0]);
    const dialog = await screen.findByRole("alertdialog", { name: "Remover a nota 5120?" });
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Remover" })).toBeEnabled());
    return dialog;
  }

  it.each([
    ["linked", linked(fromNote)],
    ["not linked yet", received({ input_purchase: fromNote })],
  ])("says that the purchase stays, with the way to it, when it is %s", async (_case, note) => {
    const dialog = await askToRemove(note);

    expect(dialog).toHaveAccessibleDescription(expect.stringContaining(`${STAYS}estorne a compra.`));
    expect(within(dialog).getByRole("link", { name: "Ver a compra" })).toHaveAttribute("href", PURCHASE);
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });

  it("sends who can't undo the purchase to who can", async () => {
    const dialog = await askToRemove(linked({ hidden: true }), {
      membership: restrictedTo("invoice:read", "invoice:delete", "movement:read", "movement:create"),
    });

    expect(dialog).toHaveTextContent(`${STAYS}peça a quem pode estornar a compra.`);
    expect(within(dialog).queryByRole("link", { name: "Ver a compra" })).toBeNull();
  });

  it("doesn't ask to undo again a purchase already undone with a payment on its bill", async () => {
    const dialog = await askToRemove(linked(reverted));

    expect(dialog).toHaveAccessibleDescription(
      expect.stringContaining(
        "A compra desta nota já foi desfeita, mas a conta dela ainda tem baixa. Remover a nota não muda o estoque nem a conta.",
      ),
    );
    expect(dialog).not.toHaveTextContent("continua valendo");
    expect(dialog).not.toHaveTextContent("estorne a compra");
    expect(within(dialog).getByRole("link", { name: "Ver a compra" })).toHaveAttribute("href", PURCHASE);
  });

  it("says nothing of a canceled purchase", async () => {
    expect(await askToRemove(linked(canceled))).not.toHaveTextContent("continua valendo");
  });
});
