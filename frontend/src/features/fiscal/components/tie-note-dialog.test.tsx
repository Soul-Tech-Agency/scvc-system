import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aPartnerDetail, anInvoice, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { useNoteOfTicket } from "../api/note-ticket";
import { CHOICES_PER_PAGE } from "../api/partner-first";
import { aPurchase } from "../test/factories";
import { renderPage } from "../test/helpers";
import { TieNoteDialog } from "./tie-note-dialog";

vi.setConfig({ testTimeout: 30_000 });

type Note = ReturnType<typeof anInvoice>;

const PRODUCER_ID = "01960000-0000-7000-8000-000000000301";
const PRODUCER_DOCUMENT = "52998224725";
const PURCHASE_ID = "01960000-0000-7000-8000-000000000201";
const TICKET = { id: "01960000-0000-7000-8000-000000000801", code: "48213", producerId: PRODUCER_ID };
const TIED = { id: TICKET.id, code: TICKET.code, day: "2026-10-28", weight_kg: "29700", inbound: true, removed: false };
const OTHER_TICKET = { ...TIED, id: "01960000-0000-7000-8000-000000000800", code: "48100" };

function aReceivedNote(overrides: Partial<Note> = {}): Note {
  return anInvoice({
    id: "note-4821",
    direction: "received",
    company_role: "recipient",
    source: "xml",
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
    ...overrides,
  });
}

const joao = aReceivedNote();
const maria = aReceivedNote({
  id: "note-77",
  number: "77",
  issued_on: "2026-10-30",
  issuer_name: "Maria Exemplo",
  issuer_document: "11144477735",
  total: 1_250_050,
});

function serve(notes: Note[] = [maria, joao]) {
  const asked = { partners: 0, lists: [] as (string | null)[], ties: [] as unknown[] };
  const state = { notes, tied: null as Note | null };
  server.use(
    http.get("/partners/{id}", ({ response }) => {
      asked.partners += 1;
      return response(200).json({ data: aPartnerDetail({ id: PRODUCER_ID, document: PRODUCER_DOCUMENT }) });
    }),
    http.get("/invoices", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      if (query.has("ticket_id")) return response(200).json(pageOf(state.tied ? [state.tied] : [], 1));
      expect(query.get("direction")).toBe("received");
      const document = query.get("document");
      asked.lists.push(document);
      const found = state.notes.filter((note) => document === null || note.issuer_document === document);
      const page = Number(query.get("page"));
      return response(200).json({
        ...pageOf(found, CHOICES_PER_PAGE),
        data: found.slice((page - 1) * CHOICES_PER_PAGE, page * CHOICES_PER_PAGE),
      });
    }),
    http.get("/invoices/{id}", ({ params, response }) => {
      const note = state.notes.find(({ id }) => id === params.id);
      return note
        ? response(200).json({ data: note })
        : response(404).json(errorBody("not_found", "Registro não encontrado."));
    }),
    http.put("/invoices/{id}/ticket", async ({ params, request, response }) => {
      asked.ties.push([params.id, await request.json()]);
      state.tied = state.notes.find(({ id }) => id === params.id) ?? null;
      return response(200).json({ data: TIED });
    }),
  );
  return { asked, state };
}

function refuseTie(status: 404 | 409 | 422, code: string, message: string) {
  server.use(
    http.put(
      "/invoices/{id}/ticket",
      ({ response }) => response(status).json(errorBody(code, message)),
      { once: true },
    ),
  );
}

function TicketPage({ ticket = TICKET }: { ticket?: Parameters<typeof TieNoteDialog>[0]["ticket"] }) {
  const [open, setOpen] = useState(false);
  const note = useNoteOfTicket(ticket.id).data;
  return (
    <>
      <p id="ticket-note" tabIndex={-1}>
        {note ? <a href={`/fiscal/notas/${note.id}`}>{`Nota ${note.number}`}</a> : "Nenhuma nota ligada a este ticket."}
      </p>
      {note ? null : (
        <button type="button" onClick={() => setOpen(true)}>
          Ligar a uma nota
        </button>
      )}
      <TieNoteDialog ticket={ticket} lineId="ticket-note" open={open} onOpenChange={setOpen} />
    </>
  );
}

async function openWindow() {
  await userEvent.click(screen.getByRole("button", { name: "Ligar a uma nota" }));
  return screen.findByRole("dialog", { name: "Ligar a uma nota" });
}

const confirmOf = (dialog: HTMLElement) => within(dialog).getByRole("button", { name: "Ligar a nota" });

async function choose(dialog: HTMLElement, note: RegExp) {
  await userEvent.click(await within(dialog).findByRole("radio", { name: note }));
}

async function tie(dialog: HTMLElement, note: RegExp) {
  await choose(dialog, note);
  await waitFor(() => expect(confirmOf(dialog)).toBeEnabled());
  await userEvent.click(confirmOf(dialog));
}

describe("The note of an entry ticket, chosen from the ticket's page (#176 AC-6)", () => {
  it("lists the producer's notes first, ties the chosen one, and gives the focus to it on the page", async () => {
    const success = vi.spyOn(notify, "success").mockReturnValue("t");
    const { asked } = serve();
    renderPage(<TicketPage />);
    const dialog = await openWindow();
    expect(dialog).toHaveAccessibleDescription("Ticket 48213");
    expect(dialog).toHaveFocus();

    const radios = await within(dialog).findAllByRole("radio");
    expect(radios).toHaveLength(2);
    expect(radios[0]).toHaveAccessibleName("Nota 4821 · 28/10/2026");
    expect(radios[0]).toHaveAccessibleDescription(/^João Exemplo · R\$\s30\.000,00$/);
    expect(radios[1]).toHaveAccessibleName("Nota 77 · 30/10/2026");
    for (const radio of radios) expect(radio).not.toBeChecked();
    expect(asked.lists).toEqual([PRODUCER_DOCUMENT, null]);
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);

    await tie(dialog, /4821/);

    await waitFor(() => expect(success).toHaveBeenCalledWith("Nota 4821 ligada ao ticket 48213."));
    expect(asked.ties).toEqual([["note-4821", { ticket_id: TICKET.id }]]);
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("link", { name: "Nota 4821" })).toHaveFocus());
  });

  it("leaves out a CT-e and the company's own note, which can't have an entry ticket", async () => {
    serve([
      aReceivedNote({ id: "cte", number: "90", kind: "cte" }),
      aReceivedNote({ id: "own", number: "91", company_role: "issuer" }),
      joao,
    ]);
    renderPage(<TicketPage />);
    const dialog = await openWindow();

    expect(await within(dialog).findAllByRole("radio")).toHaveLength(1);
    expect(within(dialog).getByRole("radio", { name: /4821/ })).toBeInTheDocument();
  });

  it("loads more notes, and gives the focus to the first new one", async () => {
    serve(
      Array.from({ length: CHOICES_PER_PAGE + 1 }, (_, index) =>
        aReceivedNote({ id: `note-${index}`, number: `${100 + index}` }),
      ),
    );
    renderPage(<TicketPage ticket={{ ...TICKET, producerId: null }} />);
    const dialog = await openWindow();
    expect(await within(dialog).findAllByRole("radio")).toHaveLength(CHOICES_PER_PAGE);
    await userEvent.click(within(dialog).getByRole("button", { name: "Carregar mais" }));

    await waitFor(() => expect(within(dialog).getByRole("radio", { name: /^Nota 120 / })).toHaveFocus());
    expect(within(dialog).queryByRole("button", { name: "Carregar mais" })).not.toBeInTheDocument();
  });

  it("says that there is no received note", async () => {
    serve([]);
    renderPage(<TicketPage />);
    const dialog = await openWindow();
    expect(await within(dialog).findByText("Nenhuma nota recebida encontrada.")).toBeInTheDocument();
  });

  it("asks for a note before tying", async () => {
    const { asked } = serve();
    renderPage(<TicketPage />);
    const dialog = await openWindow();
    await within(dialog).findByRole("radio", { name: /4821/ });
    await userEvent.click(confirmOf(dialog));

    expect(within(dialog).getByRole("alert")).toHaveTextContent("Escolha uma nota.");
    expect(asked.ties).toEqual([]);
  });

  it("says that the note leaves another ticket, before the person can confirm", async () => {
    const { asked } = serve([{ ...joao, ticket: OTHER_TICKET }]);
    let read = () => {};
    const wait = new Promise<void>((resolve) => {
      read = resolve;
    });
    server.use(
      http.get("/invoices/{id}", async ({ response }) => {
        await wait;
        return response(200).json({ data: { ...joao, ticket: OTHER_TICKET } });
      }),
    );
    renderPage(<TicketPage />);
    const dialog = await openWindow();
    await choose(dialog, /4821/);
    expect(confirmOf(dialog)).toBeDisabled();
    read();

    const link = await within(dialog).findByRole("link", { name: "ticket 48100" });
    expect(link).toHaveAttribute("href", `/balanca/tickets/${OTHER_TICKET.id}`);
    expect(link.closest("p")).toHaveTextContent(
      "Esta nota já está ligada ao ticket 48100. Se ligar aqui, ela passa para o ticket 48213.",
    );
    await waitFor(() => expect(confirmOf(dialog)).toBeEnabled());
    await userEvent.click(confirmOf(dialog));
    await waitFor(() => expect(asked.ties).toHaveLength(1));
  });

  it("gives no link to the other ticket when it was removed", async () => {
    serve([{ ...joao, ticket: { ...OTHER_TICKET, day: null, weight_kg: null, inbound: null, removed: true } }]);
    renderPage(<TicketPage />);
    const dialog = await openWindow();
    await choose(dialog, /4821/);

    expect(await within(dialog).findByText(/^Esta nota já está ligada ao ticket 48100\./)).toBeInTheDocument();
    expect(within(dialog).queryByRole("link")).not.toBeInTheDocument();
  });

  it("says which purchase the chosen note already has", async () => {
    serve([{ ...joao, operation: "purchase", operation_id: PURCHASE_ID }]);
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
    renderPage(<TicketPage />);
    const dialog = await openWindow();
    await choose(dialog, /4821/);

    expect(
      await within(dialog).findByRole("link", { name: "Compra de Milho · João Exemplo · 30/10/2026" }),
    ).toHaveAttribute("href", `/comercial/compras/${PURCHASE_ID}`);
  });

  it("links to the note that took this ticket meanwhile, and shows it on the page", async () => {
    const message = "Este ticket já está ligado à nota 4820.";
    const { state } = serve();
    renderPage(<TicketPage />);
    const dialog = await openWindow();
    state.tied = aReceivedNote({ id: "note-4820", number: "4820" });
    refuseTie(422, "ticket_has_invoice", message);
    await tie(dialog, /4821/);

    expect(await within(dialog).findByText(message)).toBeInTheDocument();
    expect(await within(dialog).findByRole("link", { name: "Ver a nota 4820" })).toHaveAttribute(
      "href",
      "/fiscal/notas/note-4820",
    );
    expect(confirmOf(dialog)).toBeDisabled();
    expect(document.getElementById("ticket-note")).toHaveTextContent("Nota 4820");
  });

  it("says that the note is gone and takes it off the list", async () => {
    const { state } = serve();
    renderPage(<TicketPage />);
    const dialog = await openWindow();
    await choose(dialog, /4821/);
    await waitFor(() => expect(confirmOf(dialog)).toBeEnabled());
    state.notes = [maria];
    refuseTie(404, "not_found", "Registro não encontrado.");
    await userEvent.click(confirmOf(dialog));

    expect(await within(dialog).findByText("Esta nota não existe mais. Escolha outra.")).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).queryByRole("radio", { name: /4821/ })).not.toBeInTheDocument());
    await tie(dialog, /Nota 77/);
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
  });

  it("says that it is the ticket that is gone when the note is still there", async () => {
    serve();
    renderPage(<TicketPage />);
    const dialog = await openWindow();
    refuseTie(404, "not_found", "Registro não encontrado.");
    await tie(dialog, /4821/);

    expect(
      await within(dialog).findByText(
        "Este ticket não é mais um ticket de entrada. Feche esta janela e atualize a página.",
      ),
    ).toBeInTheDocument();
    expect(confirmOf(dialog)).toBeDisabled();
  });

  it("reads the note again after a conflict, and lets the person try once more", async () => {
    const message = "O registro mudou. Atualize e tente de novo.";
    const { asked } = serve();
    renderPage(<TicketPage />);
    const dialog = await openWindow();
    refuseTie(409, "conflict", message);
    await tie(dialog, /4821/);
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
    expect(confirmOf(dialog)).toBeDisabled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));

    expect(within(dialog).queryByText(message)).not.toBeInTheDocument();
    expect(within(dialog).getByRole("radio", { name: /4821/ })).toBeChecked();
    await waitFor(() => expect(confirmOf(dialog)).toBeEnabled());
    await userEvent.click(confirmOf(dialog));
    await waitFor(() => expect(asked.ties).toHaveLength(1));
  });

  it("doesn't let the person confirm a note that couldn't be read, and tries again", async () => {
    serve();
    server.use(
      http.get(
        "/invoices/{id}",
        ({ response }) => response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
        { once: true },
      ),
    );
    renderPage(<TicketPage />);
    const dialog = await openWindow();
    await choose(dialog, /4821/);
    expect(await within(dialog).findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(confirmOf(dialog)).toBeDisabled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Tentar de novo" }));

    await waitFor(() => expect(confirmOf(dialog)).toBeEnabled());
    expect(within(dialog).queryByText("Erro interno. Tente novamente.")).not.toBeInTheDocument();
  });

  it.each<[string, Parameters<typeof TicketPage>[0], Parameters<typeof renderPage>[1]]>([
    ["the ticket has no registered producer", { ticket: { ...TICKET, producerId: null } }, {}],
    ["the person can't read partners", {}, { membership: restrictedTo("invoice:read", "invoice:update", "ticket:read") }],
  ])("lists every received note, in the server's order, when %s", async (_why, props, options) => {
    const { asked } = serve();
    renderPage(<TicketPage {...props} />, options);
    const dialog = await openWindow();

    const radios = await within(dialog).findAllByRole("radio");
    expect(radios[0]).toHaveAccessibleName(/^Nota 77 · /);
    expect(asked).toMatchObject({ partners: 0, lists: [null] });
  });

  it("changes and rereads nothing when it is closed", async () => {
    const { asked } = serve();
    renderPage(<TicketPage />);
    const dialog = await openWindow();
    await choose(dialog, /4821/);
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));

    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(asked.ties).toEqual([]);
    expect(asked.lists).toHaveLength(2);
    await waitFor(() => expect(screen.getByRole("button", { name: "Ligar a uma nota" })).toHaveFocus());
  });
});
