import { act, configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http as rawHttp } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { aCompany, anInvoice, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { canStartPurchase, isLinkingPurchase, notePurchaseOf } from "../lib/note-purchase";
import { renderPage } from "../test/helpers";
import { InvoicePage } from "./invoice-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Note = ReturnType<typeof anInvoice>;

const ID = "01960000-0000-7000-8000-0000000000e1";
const PURCHASE_ID = "01960000-0000-7000-8000-0000000000f1";
const OTHER_ID = "01960000-0000-7000-8000-0000000000f2";

const REGISTER = "Registrar compra de grão a partir da nota";
const BILL = "Criar conta a pagar a partir das duplicatas";
const LINK = "Ligar a uma compra já registrada";
const STAYS =
  "A compra desta nota continua valendo: o grão e a conta não mudam. Se ela não vale mais, estorne a compra.";

const duplicatas = { state: "read", count: 2, total: 2_100_000 };
const fromNote = { id: PURCHASE_ID, purchased_on: "2026-10-28", status: "pending", opened_from_note: true };
const byHand = { ...fromNote, opened_from_note: false };
const canceled = { ...fromNote, status: "canceled" };

function received(extra: Record<string, unknown> = {}): Note {
  return {
    ...anInvoice({
      id: ID,
      direction: "received",
      number: "4821",
      series: null,
      issuer_name: "João Exemplo",
      issuer_document: "52998224725",
      recipient_name: null,
      recipient_document: null,
      operation: null,
      operation_id: null,
      issue: null,
      files: [{ kind: "received_xml", content_type: "application/xml", size: 12_000 }],
    }),
    ...extra,
  };
}

function linkedTo(id: string, purchase: unknown, extra: Record<string, unknown> = {}): Note {
  return received({ operation: "purchase", operation_id: id, purchase, ...extra });
}

function serve(...notes: Note[]) {
  const reads = { count: 0 };
  server.use(
    http.get("/invoices/{id}", ({ response }) => {
      const note = notes[Math.min(reads.count, notes.length - 1)];
      reads.count += 1;
      return response(200).json({ data: note });
    }),
    http.get("/invoices", ({ response }) => response(200).json(pageOf([]))),
  );
  return reads;
}

const loaded = () => screen.findByRole("heading", { level: 2, name: "A nota" });

const options = () => screen.queryByRole("region", { name: "O que fazer com esta nota" });

function offered(): (string | null)[] {
  return [...(options()?.querySelectorAll("a, button") ?? [])].map((option) => option.textContent);
}

async function openMenu() {
  await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
  return screen.findByRole("menu");
}

beforeEach(() => resetNavigation());

describe("what a free note offers (#154, AC-6 and AC-7)", () => {
  it("offers the purchase, the bill and the link, each once", async () => {
    serve(received({ purchase: null, duplicatas }));
    renderPage(<InvoicePage id={ID} />);

    await loaded();
    expect(offered()).toEqual([REGISTER, BILL, LINK]);
    expect(screen.getByRole("link", { name: REGISTER })).toHaveAttribute("href", `/comercial/compras/nova?nota=${ID}`);
    expect(screen.getByRole("link", { name: LINK })).toHaveAttribute(
      "href",
      `/fiscal/notas/${ID}/editar?operacao=purchase`,
    );
    expect(screen.getAllByRole("button", { name: BILL })).toHaveLength(1);
    expect(screen.getByRole("region", { name: "Duplicatas" })).toHaveTextContent("2 duplicatas");

    const first = within(await openMenu()).getAllByRole("menuitem")[0];
    expect(first).toHaveTextContent(REGISTER);
    expect(first).toHaveAttribute("href", `/comercial/compras/nova?nota=${ID}`);
  });

  it("opens the bill's window from there", async () => {
    server.use(rawHttp.get("*/fiscal-notes/:id/title-draft", () => new Promise<never>(() => undefined)));
    serve(received({ purchase: null, duplicatas }));
    renderPage(<InvoicePage id={ID} />);

    await userEvent.click(await screen.findByRole("button", { name: BILL }));

    expect(await screen.findByRole("dialog", { name: BILL })).toBeInTheDocument();
  });

  it("stays as it was while the server doesn't say whether the note has a purchase", async () => {
    serve(received({ duplicatas }));
    renderPage(<InvoicePage id={ID} />);

    await loaded();
    expect(options()).toBeNull();
    expect(screen.getByText("Sem operação")).toBeInTheDocument();
    expect(within(screen.getByRole("region", { name: "Duplicatas" })).getByRole("button", { name: BILL })).toBeEnabled();
    expect(within(await openMenu()).queryByRole("menuitem", { name: REGISTER })).toBeNull();
  });

  it.each<[string, Note]>([
    ["a CT-e", received({ purchase: null, kind: "cte" })],
    ["a note the company issued", received({ purchase: null, company_role: "issuer" })],
    [
      "a note that made a bill",
      received({ purchase: null, title: { id: "t1", kind: "payable", description: "NF-e 4821" } }),
    ],
    ["a note linked to a freight", received({ purchase: null, operation: "freight", operation_id: OTHER_ID })],
    ["a note just linked to a purchase", linkedTo(PURCHASE_ID, null)],
  ])("starts no purchase from %s", async (_case, note) => {
    serve(note);
    renderPage(<InvoicePage id={ID} />);

    await loaded();
    expect(options()).toBeNull();
    expect(within(await openMenu()).queryByRole("menuitem", { name: REGISTER })).toBeNull();
  });

  it("starts no purchase in a farm, which keeps the bill in the duplicatas", async () => {
    serve(received({ purchase: null, duplicatas }));
    renderPage(<InvoicePage id={ID} />, { company: aCompany({ kind: "farm" }) });

    await loaded();
    expect(options()).toBeNull();
    expect(within(screen.getByRole("region", { name: "Duplicatas" })).getByRole("button", { name: BILL })).toBeEnabled();
  });

  it.each<[string[], string[]]>([
    [["purchase:create"], [REGISTER]],
    [["title:create"], [BILL]],
    [["invoice:update", "purchase:read"], [LINK]],
    [["invoice:update"], []],
    [["purchase:read"], []],
  ])("with %s, offers %s", async (permissions, expected) => {
    serve(received({ purchase: null, duplicatas }));
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read", ...permissions) });

    await loaded();
    expect(offered()).toEqual(expected);
  });
});

describe("a note that has a purchase (AC-42 and AC-43)", () => {
  it.each([
    ["opened from it", fromNote, "Compra de 28/10/2026"],
    ["linked by hand", byHand, "Compra de 28/10/2026"],
    ["undone with a payment still on its bill", { ...fromNote, status: "reverted" }, "Compra de 28/10/2026 · Desfeita"],
  ])("shows the purchase %s and starts nothing else", async (_case, purchase, text) => {
    serve(linkedTo(PURCHASE_ID, purchase, { duplicatas }));
    renderPage(<InvoicePage id={ID} />);

    await loaded();
    expect(screen.getByText(text)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a compra" })).toHaveAttribute(
      "href",
      `/comercial/compras/${PURCHASE_ID}`,
    );
    expect(screen.queryByText("Ligando a nota…")).toBeNull();
    expect(options()).toBeNull();
    expect(screen.getByRole("region", { name: "Duplicatas" })).toHaveTextContent("2 duplicatas");
    expect(screen.queryByRole("button", { name: BILL })).toBeNull();
    const menu = await openMenu();
    expect(within(menu).queryByRole("menuitem", { name: BILL })).toBeNull();
    expect(within(menu).queryByRole("menuitem", { name: REGISTER })).toBeNull();
  });

  it("says only that there is one to who can't read the purchases", async () => {
    serve(linkedTo(PURCHASE_ID, { hidden: true }));
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read", "purchase:create") });

    await loaded();
    expect(screen.getByText("Esta nota já tem uma compra.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver a compra" })).toBeNull();
    expect(options()).toBeNull();
  });

  it("offers everything again once the purchase is canceled", async () => {
    serve(linkedTo(PURCHASE_ID, canceled, { duplicatas }));
    renderPage(<InvoicePage id={ID} />);

    await loaded();
    expect(screen.getByText("Compra de 28/10/2026 · Cancelada")).toBeInTheDocument();
    expect(offered()).toEqual([REGISTER, BILL, LINK]);
  });

  it("offers it again also to who can't read the purchases, and only hears that none is in force", async () => {
    serve(linkedTo(PURCHASE_ID, null));
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read", "purchase:create") });

    await loaded();
    expect(offered()).toEqual([REGISTER]);
    expect(screen.getByText("Sem operação")).toBeInTheDocument();
    expect(screen.queryByText("Compra de grão")).toBeNull();
  });
});

describe("the link on its way", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "Date"] });
    vi.setSystemTime(new Date("2026-10-28T15:00:00Z"));
  });

  afterEach(() => vi.useRealTimers());

  async function tick(ms: number) {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(ms);
    });
  }

  async function settleUntil(done: () => boolean) {
    for (let step = 0; step < 100 && !done(); step += 1) await tick(50);
  }

  it("says so with the way to the purchase, and stops asking when it arrives", async () => {
    const reads = serve(received({ purchase: fromNote }), linkedTo(PURCHASE_ID, fromNote));
    renderPage(<InvoicePage id={ID} />);

    await settleUntil(() => screen.queryByText("Ligando a nota…") !== null);
    expect(screen.getByText("Ligando a nota…")).toHaveAttribute("role", "status");
    expect(screen.queryByText("Sem operação")).toBeNull();
    expect(screen.getByRole("link", { name: "Ver a compra" })).toHaveAttribute(
      "href",
      `/comercial/compras/${PURCHASE_ID}`,
    );
    expect(options()).toBeNull();
    expect(screen.queryByText("Nota ligada à compra.")).toBeNull();

    await tick(3_000);
    await settleUntil(() => screen.queryByText("Ligando a nota…") === null);
    expect(screen.queryByText("Ligando a nota…")).toBeNull();
    expect(screen.getByText("Compra de 28/10/2026")).toBeInTheDocument();
    expect(screen.getByText("Nota ligada à compra.")).toHaveAttribute("role", "status");
    expect(reads.count).toBe(2);
    await tick(30_000);
    expect(reads.count).toBe(2);
  });

  it("announces no link when the purchase is canceled before it arrives", async () => {
    serve(received({ purchase: fromNote }), received({ purchase: canceled }));
    renderPage(<InvoicePage id={ID} />);

    await settleUntil(() => screen.queryByText("Ligando a nota…") !== null);
    expect(screen.getByText("Ligando a nota…")).toBeInTheDocument();
    await tick(3_000);
    await settleUntil(() => screen.queryByText("Ligando a nota…") === null);
    expect(screen.getByText("Sem operação")).toBeInTheDocument();
    expect(screen.queryByText("Nota ligada à compra.")).toBeNull();
  });

  it("waits for the new purchase to take the place of the canceled one", async () => {
    serve(linkedTo(OTHER_ID, fromNote));
    renderPage(<InvoicePage id={ID} />);

    await settleUntil(() => screen.queryByText("Ligando a nota…") !== null);
    expect(screen.getByText("Ligando a nota…")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver a compra" })).toHaveAttribute(
      "href",
      `/comercial/compras/${PURCHASE_ID}`,
    );
  });

  it.each<[string, string[], unknown, string]>([
    [
      "who can edit",
      ["invoice:update", "purchase:read"],
      fromNote,
      "A nota ainda não está ligada à compra. Para ligar agora, use Editar.",
    ],
    ["who can edit but not see purchases", ["invoice:update"], { hidden: true }, "A nota ainda não está ligada à compra."],
    ["who can't", ["purchase:read"], fromNote, "A nota ainda não está ligada à compra."],
  ])("after 2 minutes tells %s that it didn't come, and Atualizar asks again", async (_who, permissions, purchase, late) => {
    serve(received({ purchase }));
    renderPage(<InvoicePage id={ID} />, { membership: restrictedTo("invoice:read", ...permissions) });

    await settleUntil(() => screen.queryByText("Ligando a nota…") !== null);
    expect(screen.queryByRole("button", { name: "Atualizar" })).toBeNull();
    for (let step = 0; step < 45; step += 1) await tick(3_000);
    expect(screen.getByText(late)).toHaveAttribute("role", "status");

    await act(async () => screen.getByRole("button", { name: "Atualizar" }).click());
    expect(screen.getByText("Ligando a nota…")).toBeInTheDocument();
    expect(document.getElementById("invoice-link-value")).toHaveFocus();
  });
});

describe("an answer to an edit, which doesn't bring the note's purchase", () => {
  it("forgets the purchase the note was unlinked from by hand", () => {
    const unlinked = received({ purchase: byHand });

    expect(notePurchaseOf(unlinked)).toBeNull();
    expect(isLinkingPurchase(unlinked)).toBe(false);
    expect(canStartPurchase(unlinked, { purchase: true, input_purchase: true })).toBe(true);
  });

  it("doesn't take a note linked to something else for a free one", () => {
    const moved = linkedTo(OTHER_ID, canceled);

    expect(notePurchaseOf(moved)).toBeNull();
    expect(canStartPurchase(moved, { purchase: true, input_purchase: true })).toBe(false);
    const freight = received({ purchase: null, operation: "freight", operation_id: OTHER_ID });
    expect(canStartPurchase(freight, { purchase: false, input_purchase: false })).toBe(false);
  });
});

describe("removing a note that has a purchase (AC-46)", () => {
  async function askToRemove(note: Note) {
    serve(note);
    renderPage(<InvoicePage id={ID} />);
    await userEvent.click((await screen.findAllByRole("button", { name: "Remover nota" }))[0]);
    return screen.findByRole("alertdialog", { name: "Remover a nota 4821?" });
  }

  it.each([
    ["linked", linkedTo(PURCHASE_ID, fromNote)],
    ["not linked yet", received({ purchase: fromNote })],
  ])("says that the purchase stays, with the way to it, when it is %s", async (_case, note) => {
    const dialog = await askToRemove(note);

    expect(dialog).toHaveAccessibleDescription(expect.stringContaining(STAYS));
    expect(within(dialog).getByRole("link", { name: "Ver a compra" })).toHaveAttribute(
      "href",
      `/comercial/compras/${PURCHASE_ID}`,
    );
  });

  it.each([
    ["none", received({ purchase: null })],
    ["only a canceled one", linkedTo(PURCHASE_ID, canceled)],
  ])("says nothing about a purchase when it has %s", async (_case, note) => {
    const dialog = await askToRemove(note);

    expect(dialog).not.toHaveTextContent("A compra desta nota continua valendo");
  });
});
