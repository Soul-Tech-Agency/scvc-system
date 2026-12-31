import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { invoiceKeys } from "@/lib/records/invoices";
import { anInvoice, anIssue, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Ticket } from "../api/tickets";
import { aTicket, aTicketParticipant } from "../test/factories";
import { renderPage, serveTicket } from "../test/helpers";
import { aManualTicket } from "../test/manual";
import type { RenderTieNote } from "./ticket-note";
import { TicketPage } from "./ticket-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });

const note = anInvoice({ id: "n1", direction: "received", number: "4821", issuer_name: "João da Silva", total: 3_000_000 });
const NOTE = /^Nota 4821 · João da Silva · R\$\s30\.000,00$/;
const NONE = "Nenhuma nota ligada a este ticket.";

function serveNotes(total: number) {
  const queries: Record<string, string>[] = [];
  server.use(
    http.get("/invoices", ({ request, response }) => {
      queries.push(Object.fromEntries(new URL(request.url).searchParams));
      return response(200).json({ data: total > 0 ? [note] : [], meta: { page: 1, per_page: 1, total } });
    }),
  );
  return queries;
}

async function openTicket(ticket: Ticket, options?: Parameters<typeof renderPage>[1]) {
  renderPage(<TicketPage id={ticket.id} />, options);
  return screen.findByRole("region", { name: "O ticket" });
}

describe("the note of an entry ticket", () => {
  beforeEach(resetNavigation);

  it.each([
    ["from the scale", aTicket()],
    ["typed by hand", aManualTicket()],
  ])("is on a ticket %s, with who issued it and its total, and leads to its page", async (_what, ticket) => {
    serveTicket(ticket);
    const queries = serveNotes(1);
    const facts = await openTicket(ticket);

    expect(await within(facts).findByRole("link", { name: NOTE })).toHaveAttribute("href", "/fiscal/notas/n1");
    expect(queries).toEqual([{ ticket_id: ticket.id, per_page: "1" }]);
  });

  it("says that the ticket has none", async () => {
    serveTicket(aTicket());
    serveNotes(0);
    expect(await within(await openTicket(aTicket())).findByText(NONE)).toBeInTheDocument();
  });

  it("shows no note that isn't the ticket's, when an older server ignores the filter and answers them all", async () => {
    serveTicket(aTicket());
    const queries = serveNotes(37);
    const facts = await openTicket(aTicket());

    await waitFor(() => expect(queries).toHaveLength(1));
    await waitFor(() => expect(within(facts).queryByText("Nota")).not.toBeInTheDocument());
    expect(within(facts).queryByRole("link", { name: NOTE })).not.toBeInTheDocument();
  });

  it("says that it couldn't be read, and reads it again when asked", async () => {
    serveTicket(aTicket());
    server.use(http.get("/invoices", ({ response }) => response(500).json(errorBody("internal", "Erro interno."))));
    const facts = await openTicket(aTicket());

    expect(await within(facts).findByText("Não foi possível carregar a nota deste ticket.")).toBeInTheDocument();
    serveNotes(1);
    await userEvent.click(within(facts).getByRole("button", { name: "Tentar de novo" }));
    expect(await within(facts).findByRole("link", { name: NOTE })).toBeInTheDocument();
  });

  it("goes away when the API refuses the notes to who lost the permission", async () => {
    serveTicket(aTicket());
    server.use(
      http.get("/invoices", ({ response }) => response(403).json(errorBody("forbidden", "Você não tem permissão."))),
    );
    const facts = await openTicket(aTicket());

    await waitFor(() => expect(within(facts).queryByText("Nota")).not.toBeInTheDocument());
  });

  it.each([
    ["for who can't see notes", aTicket(), restrictedTo("ticket:read")],
    ["on an exit that has no sale", aTicket({ direction: "outbound" }), undefined],
  ])("isn't there nor asked %s", async (_what, ticket, membership) => {
    serveTicket(ticket);
    const queries = serveNotes(1);
    const facts = await openTicket(ticket, { membership });

    expect(within(facts).queryByText("Nota")).not.toBeInTheDocument();
    expect(queries).toEqual([]);
  });
});

describe("the note tied to an entry ticket, in the windows of the ticket", () => {
  beforeEach(resetNavigation);

  it("stays tied when the posting is undone", async () => {
    serveTicket(aTicket());
    serveNotes(1);
    server.use(
      http.get("/tickets/{id}/links", ({ response }) =>
        response(200).json({ data: [{ kind: "nfe", reference: "4821", record_id: "n1", detail: null }] }),
      ),
    );
    await openTicket(aTicket());
    await userEvent.click(await screen.findByRole("button", { name: "Desfazer lançamento" }));
    const dialog = within(await screen.findByRole("alertdialog"));

    expect(await dialog.findByRole("link", { name: "NF-e 4821" })).toHaveAttribute("href", "/fiscal/notas/n1");
    expect(dialog.getByText("A nota continua ligada ao ticket.")).toBeInTheDocument();
  });

  it.each([
    ["stays tied, and the window says how to move it,", 1, 1],
    ["isn't mentioned, for there is none,", 0, 0],
  ])("%s when the ticket is removed, and nothing is read for that", async (_what, total, sentences) => {
    const ticket = aTicket({ stock_status: "skipped", product: null });
    serveTicket(ticket);
    const queries = serveNotes(total);
    const facts = await openTicket(ticket);
    await waitFor(() => expect(within(facts).queryByText("Carregando…")).not.toBeInTheDocument());
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Remover" }));
    const dialog = within(await screen.findByRole("alertdialog"));

    expect(
      dialog.queryAllByText(
        "A nota 4821 de João da Silva continua ligada a este ticket. Para ligá-la a outro, troque o ticket na página da nota.",
      ),
    ).toHaveLength(sentences);
    expect(queries).toHaveLength(1);
  });
});

const TIE = "Ligar a uma nota";
const CLOSE = "Fechar a janela";
const tieNote = vi.fn<RenderTieNote>(({ open, onOpenChange }) =>
  open ? (
    <button type="button" onClick={() => onOpenChange(false)}>
      {CLOSE}
    </button>
  ) : null,
);

async function openToTie(ticket: Ticket, options?: Parameters<typeof renderPage>[1]) {
  const { queryClient } = renderPage(<TicketPage id={ticket.id} renderTieNote={tieNote} />, options);
  const facts = await screen.findByRole("region", { name: "O ticket" });
  await waitFor(() => expect(queryClient.isFetching()).toBe(0));
  return { facts: within(facts), queryClient };
}

describe("tying a note from its entry ticket", () => {
  beforeEach(() => {
    resetNavigation();
    tieNote.mockClear();
  });

  it.each([
    ["its producer", aTicket(), aTicketParticipant().partner_id],
    [
      "no producer when the grain is the company's",
      aTicket({ participants: [aTicketParticipant({ partner_id: null, own_stock: true })] }),
      null,
    ],
  ])("opens the window with the ticket, the line of the note, and %s", async (_what, ticket, producerId) => {
    serveTicket(ticket);
    serveNotes(0);
    const { facts } = await openToTie(ticket);
    expect(screen.queryByRole("button", { name: CLOSE })).not.toBeInTheDocument();

    await userEvent.click(facts.getByRole("button", { name: TIE }));

    const asked = tieNote.mock.lastCall?.[0];
    expect(asked).toMatchObject({ ticket: { id: ticket.id, code: "48213", producerId }, open: true });
    const line = document.getElementById(asked?.lineId ?? "");
    expect(line).toHaveTextContent(NONE);
    line?.focus();
    expect(line).toHaveFocus();
    await userEvent.click(screen.getByRole("button", { name: CLOSE }));
    expect(screen.queryByRole("button", { name: CLOSE })).not.toBeInTheDocument();
    expect(facts.getByRole("button", { name: TIE })).toBeInTheDocument();
  });

  it("shows the note in the same line once it is tied, and leaves the window to close itself", async () => {
    serveTicket(aTicket());
    serveNotes(0);
    const { facts, queryClient } = await openToTie(aTicket());
    await userEvent.click(facts.getByRole("button", { name: TIE }));

    serveNotes(1);
    await queryClient.invalidateQueries({ queryKey: invoiceKeys.lists() });

    const link = await facts.findByRole("link", { name: NOTE });
    expect(document.getElementById(tieNote.mock.lastCall?.[0].lineId ?? "")).toContainElement(link);
    expect(facts.queryByRole("button", { name: TIE })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: CLOSE })).toBeInTheDocument();
  });

  it("never says that there is none when the line couldn't be read again", async () => {
    serveTicket(aTicket());
    serveNotes(0);
    const { facts, queryClient } = await openToTie(aTicket());
    server.use(http.get("/invoices", ({ response }) => response(500).json(errorBody("internal", "Erro interno."))));
    await queryClient.invalidateQueries({ queryKey: invoiceKeys.lists() });

    expect(await facts.findByText("Não foi possível carregar a nota deste ticket.")).toBeInTheDocument();
    expect(facts.queryByText(NONE)).not.toBeInTheDocument();
    expect(facts.queryByRole("button", { name: TIE })).not.toBeInTheDocument();
  });

  it("is only where there is no note, and only for who may change notes", async () => {
    serveTicket(aTicket());
    serveNotes(1);
    const tied = await openToTie(aTicket());
    expect(tied.facts.getByRole("link", { name: NOTE })).toBeInTheDocument();
    expect(tied.facts.queryByRole("button", { name: TIE })).not.toBeInTheDocument();
    cleanup();

    serveNotes(0);
    tieNote.mockClear();
    const reader = await openToTie(aTicket(), { membership: restrictedTo("ticket:read", "invoice:read") });
    expect(reader.facts.getByText(NONE)).toBeInTheDocument();
    expect(reader.facts.queryByRole("button", { name: TIE })).not.toBeInTheDocument();
    expect(tieNote).not.toHaveBeenCalled();
    cleanup();

    const member = await openToTie(aTicket(), {
      membership: restrictedTo("ticket:read", "invoice:read", "invoice:update"),
    });
    expect(member.facts.getByRole("button", { name: TIE })).toBeInTheDocument();
  });

  it("isn't on an exit, whose note is the sale's", async () => {
    serveTicket(aTicket({ direction: "outbound" }));
    const { facts } = await openToTie(aTicket({ direction: "outbound" }));

    expect(facts.queryByRole("button", { name: TIE })).not.toBeInTheDocument();
    expect(tieNote).not.toHaveBeenCalled();
  });
});

type Sale = components["schemas"]["SaleData"];

const BUYER = "Comprador Exemplo";
const exit = aTicket({ direction: "outbound" });
const imported = anInvoice({
  id: "n2",
  direction: "received",
  company_role: "issuer",
  number: "1203",
  recipient_name: null,
  issue: null,
  total: 3_000_000,
});
const canceled = anInvoice({
  id: "n3",
  number: "57",
  recipient_name: BUYER,
  issue: anIssue({ status: "canceled", environment: "production" }),
  total: 1_500_000,
});

const authorized = anInvoice({
  id: "n4",
  number: "58",
  recipient_name: BUYER,
  issue: anIssue({ status: "authorized", environment: "production" }),
  total: 2_000_000,
});

function aSale(id: string, status = "priced") {
  return { id, status, buyer_name: BUYER } as Sale;
}

function serveSales(sales: Sale[], notes: Record<string, (typeof imported)[]> = {}) {
  const asked: Record<string, string>[] = [];
  server.use(
    http.get("/sales", ({ request, response }) => {
      asked.push(Object.fromEntries(new URL(request.url).searchParams));
      return response(200).json(pageOf(sales));
    }),
    http.get("/invoices", ({ request, response }) => {
      const query = Object.fromEntries(new URL(request.url).searchParams);
      asked.push(query);
      return response(200).json(pageOf(notes[query.operation_id] ?? []));
    }),
  );
  return asked;
}

async function openExit(options?: Parameters<typeof renderPage>[1]) {
  const { queryClient } = renderPage(<TicketPage id={exit.id} />, options);
  const facts = await screen.findByRole("region", { name: "O ticket" });
  await waitFor(() => expect(queryClient.isFetching()).toBe(0));
  return within(facts);
}

describe("the notes of the sale of an exit ticket", () => {
  beforeEach(() => {
    resetNavigation();
    serveTicket(exit);
  });

  it("are all there, imported or issued here, of each sale that stands", async () => {
    const asked = serveSales([aSale("s1"), aSale("s2")], { s1: [imported], s2: [canceled] });
    const facts = await openExit();

    const elsewhere = facts.getByRole("link", { name: /^Nota 1203 · Comprador Exemplo · R\$\s30\.000,00$/ });
    const here = facts.getByRole("link", { name: /^Nota 57 · Comprador Exemplo · R\$\s15\.000,00$/ });
    expect(elsewhere).toHaveAttribute("href", "/fiscal/notas/n2");
    expect(here).toHaveAttribute("href", "/fiscal/notas/n3");
    expect(elsewhere.closest("li")).toHaveTextContent(/30\.000,00$/);
    expect(here.closest("li")).toHaveTextContent(/Cancelada$/);
    expect(asked).toHaveLength(3);
    expect(asked).toEqual(
      expect.arrayContaining([
        { ticket_id: exit.id, per_page: "100" },
        { operation: "sale", operation_id: "s1", per_page: "100" },
        { operation: "sale", operation_id: "s2", per_page: "100" },
      ]),
    );
  });

  it.each(["canceled", "reverted"])("stay while they still count when the load was undone (%s), and say so", async (status) => {
    serveSales([aSale("s1", status), aSale("s2")], { s1: [authorized, canceled, imported], s2: [] });
    const facts = await openExit();

    const here = facts.getByRole("link", { name: /^Nota 58 · Comprador Exemplo · R\$\s20\.000,00 · venda desfeita$/ });
    expect(here).toHaveAttribute("href", "/fiscal/notas/n4");
    expect(here.closest("li")).toHaveTextContent(/Autorizada$/);
    expect(facts.getByRole("link", { name: /^Nota 1203 .* · venda desfeita$/ })).toBeInTheDocument();
    expect(facts.queryByRole("link", { name: /^Nota 57/ })).not.toBeInTheDocument();
  });

  it("have no line when the sale has none", async () => {
    const asked = serveSales([aSale("s1")]);
    const facts = await openExit();

    expect(asked).toHaveLength(2);
    expect(facts.queryByText("Nota")).not.toBeInTheDocument();
  });

  it.each([
    ["the sales", restrictedTo("ticket:read", "invoice:read")],
    ["the notes", restrictedTo("ticket:read", "sale:read")],
  ])("aren't there nor asked for who can't see %s", async (_what, membership) => {
    const asked = serveSales([aSale("s1")], { s1: [imported] });
    const facts = await openExit({ membership });

    expect(facts.queryByText("Nota")).not.toBeInTheDocument();
    expect(asked).toEqual([]);
  });

  it("go away when the API refuses them to who lost the permission", async () => {
    serveSales([aSale("s1")]);
    server.use(
      http.get("/invoices", ({ response }) => response(403).json(errorBody("forbidden", "Você não tem permissão."))),
    );
    const facts = await openExit();

    expect(facts.queryByText("Nota")).not.toBeInTheDocument();
  });

  it("say that they couldn't be read, and are read again when asked", async () => {
    server.use(http.get("/sales", ({ response }) => response(500).json(errorBody("internal", "Erro interno."))));
    const facts = await openExit();

    expect(facts.getByText("Não foi possível carregar a nota da venda deste ticket.")).toBeInTheDocument();
    serveSales([aSale("s1")], { s1: [imported] });
    await userEvent.click(facts.getByRole("button", { name: "Tentar de novo" }));
    expect(await facts.findByRole("link", { name: /^Nota 1203/ })).toBeInTheDocument();
  });
});
