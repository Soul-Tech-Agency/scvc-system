import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { invoiceKeys } from "@/lib/records/invoices";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany, aPartnerListItem, anInvoice, errorBody, pageOf } from "@/test/factories";
import { setCoarsePointer } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { ExitTicket } from "../api/exit-tickets";
import { CHOICES_PER_PAGE } from "../api/partner-first";
import type { Sale } from "../api/operations";
import { BUYER_ID, aSale, aTicketParticipant, anExitTicket } from "../test/factories";
import { renderPage } from "../test/helpers";
import { InvoicePage } from "./invoice-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });

type Note = ReturnType<typeof anInvoice>;

const NOTE_ID = "01960000-0000-7000-8000-0000000000e1";
const BUYER_DOCUMENT = "98765432000198";
const EVERYTHING = ["invoice:read", "invoice:update", "ticket:read", "sale:read"];

const chosen = anExitTicket();
const newer = anExitTicket({
  id: "01960000-0000-7000-8000-000000000802",
  scale_code: "48310",
  second_weighing_at: "2026-10-31T13:00:00Z",
  final_weight_kg: "28500.5",
  participants: [
    aTicketParticipant({ partner_id: "01960000-0000-7000-8000-000000000502", partner_name: "Maria Exemplo" }),
  ],
});
const sale = aSale({ id: "01960000-0000-7000-8000-000000000411", ticket_id: chosen.id });

function ownNote(overrides: Partial<Note> = {}): Note {
  return anInvoice({
    id: NOTE_ID,
    direction: "received",
    company_role: "issuer",
    source: "xml",
    signature: "valid",
    number: "1203",
    issued_on: "2026-10-30",
    recipient_name: null,
    recipient_document: BUYER_DOCUMENT,
    operation: null,
    operation_id: null,
    issue: null,
    total: 3_000_000,
    files: [{ kind: "received_xml", content_type: "application/xml", size: 12_000 }],
    ...overrides,
  });
}

function serve({
  note = ownNote(),
  tickets = [newer, chosen],
  sales = [sale],
  secondPage = Promise.resolve(),
}: { note?: Note; tickets?: ExitTicket[]; sales?: Sale[]; secondPage?: Promise<void> } = {}) {
  const asked = { exits: [] as URLSearchParams[], buyers: [] as (string | null)[], links: [] as unknown[] };
  server.use(
    http.get("/invoices/{id}", ({ response }) => response(200).json({ data: note })),
    http.get("/invoices", ({ response }) => response(200).json(pageOf([]))),
    http.get("/partners", ({ request, response }) => {
      asked.buyers.push(new URL(request.url).searchParams.get("search"));
      return response(200).json(pageOf([aPartnerListItem({ id: BUYER_ID, document: BUYER_DOCUMENT })]));
    }),
    http.get("/tickets", async ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      asked.exits.push(query);
      const page = Number(query.get("page"));
      if (page === 2) await secondPage;
      const found = tickets.filter(
        (ticket) =>
          (!query.has("partner_id") ||
            ticket.participants.some(
              (item) =>
                item.partner_id === query.get("partner_id") && item.partner_type === query.get("partner_type"),
            )) &&
          ticket.scale_code.includes(query.get("search") ?? ""),
      );
      return response(200).json({
        data: found.slice((page - 1) * CHOICES_PER_PAGE, page * CHOICES_PER_PAGE),
        meta: { page, per_page: CHOICES_PER_PAGE, total: found.length },
      });
    }),
    http.get("/sales", ({ request, response }) => {
      const ticketId = new URL(request.url).searchParams.get("ticket_id");
      return response(200).json(pageOf(sales.filter((item) => item.ticket_id === ticketId)));
    }),
    http.patch("/invoices/{id}", async ({ request, response }) => {
      const body = await request.json();
      asked.links.push(body);
      return response(200).json({
        data: { ...note, operation: body.operation ?? null, operation_id: body.operation_id ?? null },
      });
    }),
  );
  return asked;
}

async function openWindow() {
  await userEvent.click(await screen.findByRole("button", { name: "Ligar a um ticket" }));
  return screen.findByRole("dialog", { name: "Ligar a um ticket" });
}

async function loadMore(secondPage: Promise<void>) {
  const others = Array.from({ length: 24 }, (_, index) =>
    anExitTicket({ id: `other-${index}`, scale_code: `90${10 + index}`, participants: [] }),
  );
  const buyers = Array.from({ length: 24 }, (_, index) =>
    anExitTicket({ id: `buyer-${index}`, scale_code: `${index < 15 ? 90 : 41}${40 + index}` }),
  );
  serve({ tickets: [...others, ...buyers], secondPage });
  renderPage(<InvoicePage id={NOTE_ID} />);
  const dialog = await openWindow();
  await waitFor(() => expect(within(dialog).getAllByRole("radio")).toHaveLength(CHOICES_PER_PAGE));
  await userEvent.click(within(dialog).getByRole("button", { name: "Carregar mais" }));
  return { dialog, search: within(dialog).getByRole("textbox", { name: "Buscar por placa ou código" }) };
}

async function choose(dialog: HTMLElement, ticket: RegExp) {
  await userEvent.click(await within(dialog).findByRole("radio", { name: ticket }));
}

async function pressLink(dialog: HTMLElement) {
  const button = within(dialog).getByRole("button", { name: "Ligar a nota" });
  await waitFor(() => expect(button).toBeEnabled());
  await userEvent.click(button);
}

beforeEach(() => resetNavigation());

describe("Ligar a um ticket (#176, AC-9, AC-10, AC-12)", () => {
  it("lists the exits of the note's buyer first and links the sale of the chosen one", async () => {
    const success = vi.spyOn(notify, "success").mockReturnValue("t");
    const asked = serve();
    renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();

    const radios = await within(dialog).findAllByRole("radio");
    expect(radios).toHaveLength(2);
    expect(radios[0]).toHaveAccessibleName("Ticket 48301 · 30/10/2026");
    expect(radios[0]).toHaveAccessibleDescription(/^Comprador Exemplo · 30\.000\skg$/);
    expect(radios[1]).toHaveAccessibleName("Ticket 48310 · 31/10/2026");
    expect(radios[1]).toHaveAccessibleDescription(/^Maria Exemplo · 28\.500,5\skg$/);
    for (const radio of radios) expect(radio).not.toBeChecked();
    expect(asked.buyers).toEqual([BUYER_DOCUMENT]);
    expect(asked.exits.map((query) => [query.get("direction"), query.get("partner_id")])).toEqual([
      ["outbound", BUYER_ID],
      ["outbound", null],
    ]);
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);

    await choose(dialog, /48301/);
    await pressLink(dialog);

    await waitFor(() => expect(success).toHaveBeenCalledWith("Nota 1203 ligada à venda do ticket 48301."));
    expect(asked.links).toEqual([{ operation: "sale", operation_id: sale.id, expected_operation_id: null }]);
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    const link = await screen.findByRole("link", { name: "Venda" });
    await waitFor(() => expect(link).toHaveFocus());
    expect(screen.queryByRole("button", { name: "Ligar a um ticket" })).not.toBeInTheDocument();
  });

  it("asks which harvest when the ticket has two sales", async () => {
    const asked = serve({
      sales: [
        aSale({ id: "s2025", ticket_id: chosen.id, harvest_name: "Milho 2025", quantity: 18_000_000 }),
        aSale({ id: "s2026", ticket_id: chosen.id, harvest_name: "Milho 2026", quantity: 12_000_000 }),
      ],
    });
    renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();
    await choose(dialog, /48301/);

    const harvests = await within(dialog).findByRole("radiogroup", { name: "De qual safra?" });
    expect(within(harvests).getByRole("radio", { name: /^Milho 2025, 300,00\ssc$/ })).not.toBeChecked();
    await pressLink(dialog);
    expect(within(dialog).getByRole("alert")).toHaveTextContent("Escolha a safra.");
    expect(asked.links).toEqual([]);

    await userEvent.click(within(harvests).getByRole("radio", { name: /^Milho 2026, 200,00\ssc$/ }));
    expect(within(dialog).queryByRole("alert")).not.toBeInTheDocument();
    await pressLink(dialog);
    await waitFor(() =>
      expect(asked.links).toEqual([{ operation: "sale", operation_id: "s2026", expected_operation_id: null }]),
    );
  });

  it("leaves out a sale that was undone or canceled", async () => {
    const asked = serve({
      sales: [
        aSale({ id: "undone", ticket_id: chosen.id, status: "reverted" }),
        aSale({ id: "canceled", ticket_id: chosen.id, status: "canceled" }),
        sale,
      ],
    });
    renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();
    await choose(dialog, /48301/);
    await pressLink(dialog);

    await waitFor(() =>
      expect(asked.links).toEqual([{ operation: "sale", operation_id: sale.id, expected_operation_id: null }]),
    );
  });

  it.each<[string, Partial<ExitTicket>, string]>([
    [
      "the grain of a producer",
      { participants: [aTicketParticipant({ partner_type: "producer", partner_name: "João Exemplo" })] },
      "Este ticket não tem venda: a carga é de João Exemplo.",
    ],
    [
      "a load that isn't in the stock yet",
      { stock_status: "rejected" },
      "Este ticket ainda não tem venda: falta lançar o ticket no estoque.",
    ],
    [
      "a load typed by hand that waits for approval",
      { stock_status: "rejected", stock_rejection: "awaiting_approval" },
      "Este ticket ainda não tem venda: falta aprovar o ticket manual.",
    ],
    [
      "a load typed by hand whose approval was refused",
      { stock_status: "rejected", stock_rejection: "approval_refused" },
      "Este ticket ainda não tem venda: falta aprovar o ticket manual.",
    ],
    ["a loose weighing", { stock_status: "skipped" }, "Este ticket não tem venda."],
  ])("says why %s has no sale and links nothing", async (_what, ticket, text) => {
    serve({ tickets: [anExitTicket(ticket)], sales: [] });
    renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();
    await choose(dialog, /48301/);

    expect(await within(dialog).findByText(text)).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Ligar a nota" })).toBeDisabled();
  });

  it("asks for a ticket before linking", async () => {
    const asked = serve();
    renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();
    await within(dialog).findByRole("radio", { name: /48301/ });
    await pressLink(dialog);

    expect(within(dialog).getByRole("alert")).toHaveTextContent("Escolha um ticket.");
    expect(asked.links).toEqual([]);
  });

  it("shows a refusal in the window and waits for another ticket", async () => {
    const message = "O mês 10/2026 está fechado no financeiro.";
    serve({ sales: [sale, aSale({ id: "other", ticket_id: newer.id })] });
    server.use(
      http.patch("/invoices/{id}", ({ response }) => response(422).json(errorBody("period_closed", message))),
    );
    renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();
    await choose(dialog, /48301/);
    await pressLink(dialog);

    expect(await within(dialog).findByText(message)).toBeInTheDocument();
    const button = within(dialog).getByRole("button", { name: "Ligar a nota" });
    expect(button).toBeDisabled();
    expect(within(dialog).queryByRole("button", { name: "Atualizar" })).not.toBeInTheDocument();
    await choose(dialog, /48310/);
    expect(within(dialog).queryByText(message)).not.toBeInTheDocument();
    await waitFor(() => expect(button).toBeEnabled());
  });

  it.each([
    ["the note that is gone", true, "Esta nota não existe mais.", "Registro não encontrado"],
    ["something else that is gone, in the server's words", false, "Registro não encontrado.", "Nota 1203"],
  ])("says that it is %s", async (_what, noteIsGone, text, pageBehind) => {
    serve();
    renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();
    await choose(dialog, /48301/);
    const gone = errorBody("not_found", "Registro não encontrado.");
    server.use(http.patch("/invoices/{id}", ({ response }) => response(404).json(gone)));
    if (noteIsGone) server.use(http.get("/invoices/{id}", ({ response }) => response(404).json(gone)));
    await pressLink(dialog);

    expect(await within(dialog).findByText(text)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    expect(await screen.findByRole("heading", { name: pageBehind })).toBeInTheDocument();
  });

  it.each([
    ["while the page still shows it with no link", false],
    ["and the page behind the window already shows it", true],
  ])("says it saw no link, so it never replaces the one somebody made first, %s", async (_when, pageKnows) => {
    const links: unknown[] = [];
    serve();
    const { queryClient } = renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();
    await choose(dialog, /48301/);
    server.use(
      http.get("/invoices/{id}", ({ response }) =>
        response(200).json({ data: ownNote({ operation: "sale", operation_id: "s-maria" }) }),
      ),
      http.patch("/invoices/{id}", async ({ request, response }) => {
        links.push(await request.json());
        return response(409).json(errorBody("conflict", "Esta nota já foi ligada. Atualize para ver."));
      }),
    );
    if (pageKnows) await act(() => queryClient.invalidateQueries({ queryKey: invoiceKeys.detail(NOTE_ID) }));
    await pressLink(dialog);

    expect(await within(dialog).findByText("Esta nota já foi ligada. Atualize para ver.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Ligar a nota" })).toBeDisabled();
    expect(links).toEqual([{ operation: "sale", operation_id: sale.id, expected_operation_id: null }]);

    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    const link = await screen.findByRole("link", { name: "Venda" });
    expect(dialog).not.toBeInTheDocument();
    await waitFor(() => expect(link).toHaveFocus());
  });

  it("reads the note again when the server refuses because two people linked at the same moment", async () => {
    serve();
    server.use(
      http.patch("/invoices/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "O registro mudou. Atualize e tente de novo.")),
      ),
    );
    renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();
    await choose(dialog, /48301/);
    await pressLink(dialog);
    const refresh = await within(dialog).findByRole("button", { name: "Atualizar" });
    server.use(
      http.get("/invoices/{id}", ({ response }) =>
        response(200).json({ data: ownNote({ operation: "sale", operation_id: sale.id }) }),
      ),
    );
    await userEvent.click(refresh);

    const link = await screen.findByRole("link", { name: "Venda" });
    expect(dialog).not.toBeInTheDocument();
    await waitFor(() => expect(link).toHaveFocus());
  });

  it("searches, drops the choice of the list that is gone and says when nothing is found", async () => {
    const asked = serve();
    renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();
    await choose(dialog, /48301/);
    const search = within(dialog).getByRole("textbox", { name: "Buscar por placa ou código" });
    await userEvent.type(search, "48310{Enter}");

    await waitFor(() => expect(within(dialog).getAllByRole("radio")).toHaveLength(1));
    expect(within(dialog).getByRole("radio", { name: /48310/ })).not.toBeChecked();
    expect(asked.exits.at(-1)?.get("search")).toBe("48310");
    expect(asked.links).toEqual([]);

    await userEvent.type(search, "9{Enter}");
    expect(await within(dialog).findByText("Nenhum ticket de saída encontrado.")).toBeInTheDocument();

    await userEvent.click(within(dialog).getByRole("button", { name: "Limpar busca" }));
    expect(await within(dialog).findByRole("radio", { name: /48301/ })).not.toBeChecked();
  });

  it("brings the next tickets, without repeating the buyer's, and goes on from the first new one", async () => {
    const others = Array.from({ length: CHOICES_PER_PAGE + 4 }, (_, index) =>
      anExitTicket({ id: `other-${index}`, scale_code: `5${100 + index}`, participants: [] }),
    );
    const many = Array.from({ length: CHOICES_PER_PAGE }, (_, index) =>
      anExitTicket({ id: `buyer-${index}`, scale_code: `4${100 + index}` }),
    );
    serve({ tickets: [...many, ...others] });
    renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();

    await waitFor(() => expect(within(dialog).getAllByRole("radio")).toHaveLength(CHOICES_PER_PAGE));
    await userEvent.click(within(dialog).getByRole("button", { name: "Carregar mais" }));

    await waitFor(() =>
      expect(within(dialog).getAllByRole("radio").length).toBeGreaterThanOrEqual(2 * CHOICES_PER_PAGE),
    );
    const radios = within(dialog).getAllByRole("radio");
    expect(radios[CHOICES_PER_PAGE]).toHaveAccessibleName(/^Ticket 5100 · /);
    expect(radios[CHOICES_PER_PAGE]).toHaveAccessibleDescription(/^Sem comprador · /);
    expect(radios[CHOICES_PER_PAGE]).toHaveFocus();
    expect(radios[CHOICES_PER_PAGE]).not.toBeChecked();
  });

  it("keeps the focus in the search when the next tickets arrive after the person went there", async () => {
    const next = Promise.withResolvers<void>();
    const { dialog, search } = await loadMore(next.promise);
    await userEvent.click(search);
    next.resolve();

    await waitFor(() => expect(within(dialog).getAllByRole("radio")).toHaveLength(44));
    expect(search).toHaveFocus();
  });

  it("keeps the focus where it is when a search replaces the list that was still loading", async () => {
    const { dialog, search } = await loadMore(new Promise(() => undefined));
    await userEvent.type(search, "90");
    await userEvent.tab();
    const clear = within(dialog).getByRole("button", { name: "Limpar busca" });
    expect(clear).toHaveFocus();

    await waitFor(() => expect(within(dialog).getAllByRole("radio")).toHaveLength(35));
    expect(clear).toHaveFocus();
  });

  it("lists by date, without asking for the partner, for whoever can't read partners", async () => {
    const asked = serve();
    renderPage(<InvoicePage id={NOTE_ID} />, { membership: restrictedTo(...EVERYTHING) });
    const dialog = await openWindow();

    const radios = await within(dialog).findAllByRole("radio");
    expect(radios[0]).toHaveAccessibleName("Ticket 48310 · 31/10/2026");
    expect(asked.buyers).toEqual([]);
    expect(asked.exits).toHaveLength(1);
  });

  it("keeps the phone's keyboard closed and gives the focus back on Cancelar", async () => {
    setCoarsePointer(true);
    serve();
    renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();

    await waitFor(() => expect(dialog).toHaveFocus());
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Ligar a um ticket" })).toHaveFocus());
  });

  it.each<[string, Partial<Note>, Parameters<typeof renderPage>[1]]>([
    ["on a farm", {}, { company: aCompany({ kind: "farm" }) }],
    ["on a note issued here", { direction: "issued" }, {}],
    ["on a linked note", { operation: "sale", operation_id: sale.id }, {}],
    ["without invoice:update", {}, { membership: restrictedTo("invoice:read", "ticket:read", "sale:read") }],
    ["without ticket:read", {}, { membership: restrictedTo("invoice:read", "invoice:update", "sale:read") }],
    ["without sale:read", {}, { membership: restrictedTo("invoice:read", "invoice:update", "ticket:read") }],
  ])("isn't offered %s", async (_where, note, options) => {
    serve({ note: ownNote(note) });
    renderPage(<InvoicePage id={NOTE_ID} />, options);

    expect(await screen.findByText("Vínculo")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ligar a um ticket" })).not.toBeInTheDocument();
  });
});
