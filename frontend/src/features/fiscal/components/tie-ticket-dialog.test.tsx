import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany, aPartnerListItem, anInvoice, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { ExitTicket } from "../api/exit-tickets";
import { aPurchase, aTicketParticipant, anExitTicket } from "../test/factories";
import { renderPage } from "../test/helpers";
import { TICKET_VALUE_ID } from "./invoice-details";
import { InvoicePage } from "./invoice-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });

type Note = ReturnType<typeof anInvoice>;
type NoteTicket = components["schemas"]["InvoiceTicketData"];

const NOTE_ID = "01960000-0000-7000-8000-0000000000e1";
const PRODUCER_ID = "01960000-0000-7000-8000-000000000301";
const PRODUCER_DOCUMENT = "52998224725";
const PURCHASE_ID = "01960000-0000-7000-8000-000000000201";
const REFUSED_TICKET = "Escolha um ticket de entrada.";

function anEntry(overrides: Partial<ExitTicket> = {}): ExitTicket {
  return anExitTicket({
    direction: "inbound",
    scale_code: "48213",
    second_weighing_at: "2026-10-28T13:00:00Z",
    final_weight_kg: "29700",
    participants: [
      aTicketParticipant({ partner_type: "producer", partner_id: PRODUCER_ID, partner_name: "João Exemplo" }),
    ],
    ...overrides,
  });
}

const chosen = anEntry();
const newer = anEntry({
  id: "01960000-0000-7000-8000-000000000802",
  scale_code: "48214",
  second_weighing_at: "2026-10-29T13:00:00Z",
  final_weight_kg: "30010.5",
  participants: [
    aTicketParticipant({
      partner_type: "producer",
      partner_id: "01960000-0000-7000-8000-000000000302",
      partner_name: "Maria Exemplo",
    }),
  ],
});

function tieOf(ticket: ExitTicket): NoteTicket {
  return {
    id: ticket.id,
    code: ticket.scale_code,
    day: ticket.second_weighing_at.slice(0, 10),
    weight_kg: ticket.final_weight_kg,
    inbound: true,
    removed: false,
  };
}

function producerNote(overrides: Partial<Note> = {}): Note {
  return anInvoice({
    id: NOTE_ID,
    direction: "received",
    company_role: "recipient",
    source: "xml",
    signature: "valid",
    number: "4821",
    issued_on: "2026-10-28",
    issuer_name: "João Exemplo",
    issuer_document: PRODUCER_DOCUMENT,
    recipient_name: null,
    recipient_document: null,
    operation: null,
    operation_id: null,
    issue: null,
    total: 3_000_000,
    files: [{ kind: "received_xml", content_type: "application/xml", size: 12_000 }],
    ...overrides,
  });
}

function serve({
  note = producerNote(),
  tickets = [newer, chosen],
}: { note?: Note; tickets?: ExitTicket[] } = {}) {
  const asked = { entries: [] as URLSearchParams[], partners: [] as (string | null)[], ties: [] as unknown[], unties: 0 };
  const state = { note, tickets };
  server.use(
    http.get("/invoices/{id}", ({ response }) => response(200).json({ data: state.note })),
    http.get("/invoices", ({ response }) => response(200).json(pageOf([]))),
    http.get("/partners", ({ request, response }) => {
      asked.partners.push(new URL(request.url).searchParams.get("search"));
      return response(200).json(pageOf([aPartnerListItem({ id: PRODUCER_ID, document: PRODUCER_DOCUMENT })]));
    }),
    http.get("/tickets", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      asked.entries.push(query);
      return response(200).json(
        pageOf(
          state.tickets.filter(
            (ticket) =>
              !query.has("partner_id") ||
              ticket.participants.some(
                (item) =>
                  item.partner_id === query.get("partner_id") && item.partner_type === query.get("partner_type"),
              ),
          ),
          20,
        ),
      );
    }),
    http.put("/invoices/{id}/ticket", async ({ request, response }) => {
      const body = await request.json();
      asked.ties.push(body);
      const ticket = [chosen, newer].find(({ id }) => id === body.ticket_id) ?? chosen;
      state.note = { ...state.note, ticket: tieOf(ticket) };
      return response(200).json({ data: tieOf(ticket) });
    }),
    http.delete("/invoices/{id}/ticket", ({ response }) => {
      asked.unties += 1;
      state.note = { ...state.note, ticket: null };
      return response(204).empty();
    }),
  );
  return { asked, state };
}

function refuseTie(status: 404 | 409 | 422, code: string, message: string) {
  server.use(
    http.put("/invoices/{id}/ticket", ({ response }) => response(status).json(errorBody(code, message))),
  );
}

async function openWindow() {
  await userEvent.click(await screen.findByRole("button", { name: "Ligar a um ticket" }));
  return screen.findByRole("dialog", { name: "Ligar a um ticket" });
}

async function chooseInMenu(item: string) {
  await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: item }));
}

async function tie(dialog: HTMLElement, ticket: RegExp) {
  await userEvent.click(await within(dialog).findByRole("radio", { name: ticket }));
  await userEvent.click(within(dialog).getByRole("button", { name: "Ligar a nota" }));
}

beforeEach(() => resetNavigation());

describe("The entry ticket of a received note (#154 AC-21 to AC-24, AC-27; #176 AC-6)", () => {
  it("lists the entries of the note's issuer first, ties the chosen one and shows it on the page", async () => {
    const success = vi.spyOn(notify, "success").mockReturnValue("t");
    const { asked } = serve();
    renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();

    const radios = await within(dialog).findAllByRole("radio");
    expect(radios).toHaveLength(2);
    expect(radios[0]).toHaveAccessibleName("Ticket 48213 · 28/10/2026");
    expect(radios[0]).toHaveAccessibleDescription(/^João Exemplo · 29\.700\skg$/);
    expect(radios[1]).toHaveAccessibleName("Ticket 48214 · 29/10/2026");
    for (const radio of radios) expect(radio).not.toBeChecked();
    expect(asked.partners).toEqual([PRODUCER_DOCUMENT]);
    expect(
      asked.entries.map((query) => [query.get("direction"), query.get("partner_id"), query.get("partner_type")]),
    ).toEqual([
      ["inbound", PRODUCER_ID, "producer"],
      ["inbound", null, null],
    ]);
    expect(within(dialog).queryByText(/Esta nota já está ligada a uma compra/)).not.toBeInTheDocument();
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);

    await tie(dialog, /48213/);

    await waitFor(() => expect(success).toHaveBeenCalledWith("Nota ligada ao ticket 48213."));
    expect(asked.ties).toEqual([{ ticket_id: chosen.id }]);
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    const link = screen.getByRole("link", { name: /^Ticket 48213 · 28\/10\/2026 · 29\.700\skg$/ });
    expect(link).toHaveAttribute("href", `/balanca/tickets/${chosen.id}`);
    await waitFor(() => expect(link).toHaveFocus());
    expect(screen.queryByRole("button", { name: "Ligar a um ticket" })).not.toBeInTheDocument();
  });

  it("asks for a ticket before tying", async () => {
    const { asked } = serve();
    renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();
    await within(dialog).findByRole("radio", { name: /48213/ });
    await userEvent.click(within(dialog).getByRole("button", { name: "Ligar a nota" }));

    expect(within(dialog).getByRole("alert")).toHaveTextContent("Escolha um ticket.");
    expect(asked.ties).toEqual([]);
  });

  it("names the load of the company's own stock and the one with no producer", async () => {
    serve({
      tickets: [
        anEntry({
          participants: [aTicketParticipant({ partner_type: "producer", partner_id: null, own_stock: true })],
        }),
        anEntry({ id: "nobody", scale_code: "48215", participants: [] }),
      ],
    });
    renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();

    expect(await within(dialog).findByRole("radio", { name: /48213/ })).toHaveAccessibleDescription(
      /^Estoque da companhia · /,
    );
    expect(within(dialog).getByRole("radio", { name: /48215/ })).toHaveAccessibleDescription(/^Sem produtor · /);
  });

  it("changes the ticket for another one", async () => {
    const { asked } = serve({ note: producerNote({ ticket: tieOf(chosen) }) });
    renderPage(<InvoicePage id={NOTE_ID} />);
    await chooseInMenu("Trocar ticket");
    const dialog = await screen.findByRole("dialog", { name: "Ligar a um ticket" });
    expect(dialog).toHaveAccessibleDescription(expect.stringContaining("ligada ao ticket 48213"));
    await tie(dialog, /48214/);

    const link = await screen.findByRole("link", { name: /^Ticket 48214 · 29\/10\/2026 · 30\.010,5\skg$/ });
    expect(asked.ties).toEqual([{ ticket_id: newer.id }]);
    await waitFor(() => expect(link).toHaveFocus());
    expect(screen.queryByRole("link", { name: /^Ticket 48213/ })).not.toBeInTheDocument();
  });

  it("unties the note after asking, and only then", async () => {
    const success = vi.spyOn(notify, "success").mockReturnValue("t");
    const { asked } = serve({ note: producerNote({ ticket: tieOf(chosen) }) });
    renderPage(<InvoicePage id={NOTE_ID} />);
    await chooseInMenu("Desligar do ticket");
    const dialog = await screen.findByRole("alertdialog", { name: "Desligar a nota do ticket 48213?" });
    expect(dialog).toHaveAccessibleDescription("Nenhuma compra, estoque ou conta muda.");
    expect(asked.unties).toBe(0);
    await userEvent.click(within(dialog).getByRole("button", { name: "Desligar do ticket" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Nota desligada do ticket."));
    expect(asked.unties).toBe(1);
    expect(await screen.findByRole("button", { name: "Ligar a um ticket" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /^Ticket 48213/ })).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Mais ações" })).toHaveFocus());
  });

  it("says why the closed month doesn't let the note be untied", async () => {
    const message = "O mês 10/2026 está fechado no financeiro.";
    serve({ note: producerNote({ ticket: tieOf(chosen) }) });
    server.use(
      http.delete("/invoices/{id}/ticket", ({ response }) =>
        response(422).json(errorBody("period_closed", message)),
      ),
    );
    renderPage(<InvoicePage id={NOTE_ID} />);
    await chooseInMenu("Desligar do ticket");
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desligar do ticket" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    expect(within(dialog).getByRole("button", { name: "Fechar" })).toBeInTheDocument();
    expect(screen.getByText(/^Ticket 48213 · /)).toBeInTheDocument();
  });

  it.each<[string, Partial<NoteTicket>, string]>([
    ["with no final weight yet", { weight_kg: null }, "Ticket 48213 · 28/10/2026 · sem peso final"],
    ["corrected at the scale", { code: "48231", weight_kg: "29500" }, "Ticket 48231 · 28/10/2026 · 29.500 kg"],
  ])("shows a ticket %s", async (_what, ticket, text) => {
    serve({ note: producerNote({ ticket: { ...tieOf(chosen), ...ticket } }) });
    renderPage(<InvoicePage id={NOTE_ID} />);

    expect(await screen.findByText(text)).toHaveAttribute("href", `/balanca/tickets/${chosen.id}`);
  });

  it.each([
    [false, 1],
    [true, 0],
    [null, 0],
  ])("says that a ticket whose inbound is %s is now an exit %i time(s), still with its link", async (inbound, times) => {
    serve({ note: producerNote({ ticket: { ...tieOf(chosen), inbound } }) });
    renderPage(<InvoicePage id={NOTE_ID} />);

    expect(await screen.findByRole("link", { name: /^Ticket 48213 · / })).toBeInTheDocument();
    expect(screen.queryAllByText("Agora é de saída")).toHaveLength(times);
  });

  it("keeps the code of a removed ticket, marked and with no link, and lets the person change it", async () => {
    serve({ note: producerNote({ ticket: { ...tieOf(chosen), day: null, weight_kg: null, inbound: null, removed: true } }) });
    renderPage(<InvoicePage id={NOTE_ID} />);

    expect(await screen.findByText("Ticket 48213")).toBeInTheDocument();
    expect(screen.getByText("Removido")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Ticket 48213/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    expect(await screen.findByRole("menuitem", { name: "Trocar ticket" })).toBeInTheDocument();
  });

  it("links to the note that already has the chosen ticket", async () => {
    const message = "Este ticket já está ligado à nota 4820.";
    const asked: (string | null)[] = [];
    serve();
    refuseTie(422, "ticket_has_invoice", message);
    server.use(
      http.get("/invoices", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        if (query.has("ticket_id")) asked.push(query.get("ticket_id"));
        return response(200).json(pageOf([producerNote({ id: "n-4820", number: "4820" })]));
      }),
    );
    renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();
    await tie(dialog, /48213/);

    expect(await within(dialog).findByText(message)).toBeInTheDocument();
    expect(await within(dialog).findByRole("link", { name: "Ver a nota 4820" })).toHaveAttribute(
      "href",
      "/fiscal/notas/n-4820",
    );
    expect(asked).toEqual([chosen.id]);
    const button = within(dialog).getByRole("button", { name: "Ligar a nota" });
    expect(button).toBeDisabled();
    await userEvent.click(within(dialog).getByRole("radio", { name: /48214/ }));
    expect(within(dialog).queryByText(message)).not.toBeInTheDocument();
    expect(button).toBeEnabled();
  });

  it("leads to the purchase of supplies that somebody registered meanwhile (#184, AC-12)", async () => {
    const message = "Esta nota já tem uma compra de insumos, que dá entrada no estoque.";
    serve();
    server.use(
      http.put("/invoices/{id}/ticket", ({ response }) =>
        response.untyped(
          Response.json(
            { error: { ...errorBody("invoice_has_purchase", message).error, input_purchase_id: PURCHASE_ID } },
            { status: 422 },
          ),
        ),
      ),
    );
    renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();
    await tie(dialog, /48213/);

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    expect(within(dialog).getByRole("link", { name: "Ver a compra" })).toHaveAttribute(
      "href",
      `/financeiro/compras-de-insumos/${PURCHASE_ID}`,
    );
  });

  it("reads the note again before saying that the ticket is the one that is gone", async () => {
    const { state } = serve();
    renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();
    await within(dialog).findByRole("radio", { name: /48213/ });
    state.tickets = [newer];
    refuseTie(404, "not_found", "Registro não encontrado.");
    await tie(dialog, /48213/);

    expect(await within(dialog).findByText(REFUSED_TICKET)).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).queryByRole("radio", { name: /48213/ })).not.toBeInTheDocument());
    expect(within(dialog).getByRole("button", { name: "Ligar a nota" })).toBeDisabled();
  });

  it("says that the note is gone when it is the note", async () => {
    serve();
    renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();
    await within(dialog).findByRole("radio", { name: /48213/ });
    refuseTie(404, "not_found", "Registro não encontrado.");
    server.use(
      http.get("/invoices/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    await tie(dialog, /48213/);

    expect(await within(dialog).findByText("Esta nota não existe mais.")).toBeInTheDocument();
    expect(within(dialog).queryByText(REFUSED_TICKET)).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
  });

  it("shows what somebody else tied meanwhile, after Atualizar", async () => {
    const { state } = serve();
    renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();
    refuseTie(409, "conflict", "O registro mudou. Atualize e tente de novo.");
    state.note = producerNote({ ticket: tieOf(newer) });
    await tie(dialog, /48213/);
    await userEvent.click(await within(dialog).findByRole("button", { name: "Atualizar" }));

    expect(await screen.findByRole("link", { name: /^Ticket 48214 · / })).toBeInTheDocument();
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(document.getElementById(TICKET_VALUE_ID)).toContainElement(document.activeElement as HTMLElement);
  });

  it("says which purchase the note already has before the person confirms", async () => {
    serve({ note: producerNote({ operation: "purchase", operation_id: PURCHASE_ID }) });
    server.use(
      http.get("/purchases/{id}", ({ response }) =>
        response(200).json({
          data: aPurchase({
            id: PURCHASE_ID,
            product_name: "Milho",
            producer_name: "João Exemplo",
            purchased_on: "2026-10-30",
          }),
        }),
      ),
    );
    renderPage(<InvoicePage id={NOTE_ID} />);
    const dialog = await openWindow();

    const purchase = await within(dialog).findByRole("link", { name: "Compra de Milho · João Exemplo · 30/10/2026" });
    expect(purchase).toHaveAttribute("href", `/comercial/compras/${PURCHASE_ID}`);
    expect(purchase.closest("p")).toHaveTextContent(
      "Esta nota já está ligada a uma compra: Compra de Milho · João Exemplo · 30/10/2026. Confira se o ticket é da mesma carga.",
    );
    await tie(dialog, /48213/);
    expect(await screen.findByRole("link", { name: /^Ticket 48213 · / })).toBeInTheDocument();
  });

  it("keeps the ticket on the page after the note is linked, though that answer doesn't bring it", async () => {
    const { ticket, ...answer } = producerNote({
      ticket: tieOf(chosen),
      link_suggestion: { kind: "purchase", id: PURCHASE_ID, label: "Compra", date: "2026-10-30" },
    });
    serve({ note: { ...answer, ticket } });
    server.use(
      http.patch("/invoices/{id}", ({ response }) =>
        response(200).json({ data: { ...answer, operation: "purchase", operation_id: PURCHASE_ID } }),
      ),
    );
    renderPage(<InvoicePage id={NOTE_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Vincular" }));

    expect(await screen.findByRole("link", { name: "Compra de grão" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /^Ticket 48213 · / })).toBeInTheDocument();
  });

  it("only shows the ticket to who can't change the note", async () => {
    serve({ note: producerNote({ ticket: tieOf(chosen) }) });
    renderPage(<InvoicePage id={NOTE_ID} />, {
      membership: restrictedTo("invoice:read", "ticket:read", "change_record:read"),
    });

    expect(await screen.findByRole("link", { name: /^Ticket 48213 · / })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    expect(await screen.findByRole("menuitem", { name: "Ver histórico" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Trocar ticket" })).not.toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Desligar do ticket" })).not.toBeInTheDocument();
  });

  it.each<[string, Partial<Note>, Parameters<typeof renderPage>[1]]>([
    ["on a farm", {}, { company: aCompany({ kind: "farm" }) }],
    ["on a CT-e", { kind: "cte" }, {}],
    ["on a note issued here", { direction: "issued" }, {}],
    ["without invoice:update", {}, { membership: restrictedTo("invoice:read", "ticket:read") }],
    ["without ticket:read", {}, { membership: restrictedTo("invoice:read", "invoice:update") }],
  ])("shows nothing about tickets %s", async (_where, note, options) => {
    serve({ note: producerNote(note) });
    renderPage(<InvoicePage id={NOTE_ID} />, options);

    expect(await screen.findByText("Vínculo")).toBeInTheDocument();
    expect(screen.queryByText("Ticket")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ligar a um ticket" })).not.toBeInTheDocument();
  });
});
