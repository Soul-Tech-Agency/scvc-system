import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Ticket, TicketLinks } from "../api/tickets";
import { TICKET_ID, aCoveringExit, aScaleRemoval, aTicket, anEntryReversal, anOwnExitTicket } from "../test/factories";
import { confirmUndo, renderPage, serveLinks, serveTicket, serveTickets } from "../test/helpers";
import { aB3Ticket, aScaleChange } from "../test/scale-b3";
import { ScaleReviewPage } from "./scale-review-page";
import { TicketPage } from "./ticket-page";
import { UndoEntryPage } from "./undo-entry-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 8_000 });

const REFUSED =
  "Este ticket está ligado a nota, contrato ou conta. Só o dono, ou quem tem a permissão “Desfazer ticket ligado a nota, contrato ou conta”, pode desfazer.";
const KEEP = "Você ainda pode usar “Manter como está”.";
const AGREE = "Eu concordo, desfazer";
const linked: TicketLinks["data"] = [
  { kind: "service_contract", reference: "45", record_id: "c1", detail: null },
  { kind: "nfe", reference: null, record_id: "n1", detail: null },
];
const membership = restrictedTo("ticket:read", "ticket:update");
const decided = {
  reason: "duplicate",
  reason_set_at: "2026-12-03T14:00:00Z",
  reason_set_by: { kind: "user", user_id: "u1", name: "Ana" },
} as const;

async function press(name: string) {
  await userEvent.click(await screen.findByRole("button", { name }));
}

function openTicket() {
  serveTicket(anOwnExitTicket({ stock_status: "posted" }));
  server.use(
    http.get("/tickets/{id}/covering-exits", ({ response }) =>
      response(200).json({ data: [aCoveringExit()], has_more: false }),
    ),
  );
  renderPage(<TicketPage id={TICKET_ID} />, { membership });
}

function openReview(ticket: Ticket, searchParams = "") {
  serveTickets(() => [ticket]);
  renderPage(<ScaleReviewPage />, { membership, searchParams });
  return press("Aceitar: ticket 48213");
}

const windows: [where: string, open: () => Promise<HTMLElement>, confirm: (dialog: HTMLElement) => Promise<void>][] = [
  [
    "«Desfazer lançamento»",
    async () => {
      openTicket();
      await press("Desfazer lançamento");
      return screen.findByRole("alertdialog");
    },
    (dialog) => confirmUndo(dialog, AGREE),
  ],
  [
    "«Não lançar»",
    async () => {
      openTicket();
      await press("Não lançar");
      return screen.findByRole("dialog", { name: "Desfazer o lançamento para não lançar?" });
    },
    (dialog) => confirmUndo(dialog, AGREE),
  ],
  [
    "the review of a deletion",
    async () => {
      await openReview(aTicket({ scale_removal: aScaleRemoval({ reasons: ["linked"], ...decided }) }));
      return screen.findByRole("dialog");
    },
    (dialog) => userEvent.click(within(dialog).getByRole("button", { name: "Aceitar" })),
  ],
  [
    "the review of a change",
    async () => {
      await openReview(aB3Ticket({ scale_change: aScaleChange({ reasons: ["linked"] }) }), "?aba=alteracoes");
      return screen.findByRole("alertdialog");
    },
    (dialog) => confirmUndo(dialog, "Aceitar"),
  ],
];

function serveUndo(refusal?: string) {
  const calls: string[] = [];
  server.use(
    ...["revert", "scale-removal/revert", "scale-change/apply"].map((action) =>
      rawHttp.post(`${API_URL}/tickets/:id/${action}`, () => {
        calls.push(action);
        if (!refusal) return HttpResponse.json({ data: aTicket({ stock_status: "reversal_requested" }) });
        if (refusal === REFUSED) serveLinks(linked, REFUSED);
        return HttpResponse.json(errorBody("forbidden", refusal), { status: 403 });
      }),
    ),
  );
  return calls;
}

async function expectOnlyCloses(dialog: HTMLElement) {
  expect(within(dialog).getByRole("alert")).toHaveTextContent(REFUSED);
  expect(within(dialog).getByText("Contrato de serviço 45")).toBeInTheDocument();
  expect(within(dialog).queryByRole("textbox")).not.toBeInTheDocument();
  expect(within(dialog).queryByText(/^Motivo/)).not.toBeInTheDocument();
  expect(
    within(dialog).queryByText(/O financeiro cancela|continua ligada|Primeiro o estoque/),
  ).not.toBeInTheDocument();
  await expectFocusOnClose(dialog);
}

async function expectFocusOnClose(dialog: HTMLElement) {
  const buttons = within(dialog).getAllByRole("button");
  expect(new Set(buttons.map((button) => button.textContent))).toEqual(new Set(["Fechar"]));
  await waitFor(() => expect(buttons[0]).toHaveFocus());
}

describe("undoing a ticket tied to a note, a contract or a bill", () => {
  beforeEach(resetNavigation);

  it.each(windows)("in %s, shows what is linked and whom to ask, and only closes (AC-1, AC-5)", async (where, open) => {
    serveLinks(linked, REFUSED);
    const dialog = await open();

    expect(await within(dialog).findByText(REFUSED)).toBeInTheDocument();
    await expectOnlyCloses(dialog);
    expect(within(dialog).queryAllByText(KEEP)).toHaveLength(where.startsWith("the review") ? 1 : 0);
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    await userEvent.click(within(dialog).getAllByRole("button", { name: "Fechar" })[0]);
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
  });

  it.each(windows)("in %s, turns into that when the bill arrives with it open (AC-4)", async (_where, open, confirm) => {
    serveLinks(linked);
    const calls = serveUndo(REFUSED);
    const dialog = await open();
    await confirm(dialog);

    expect(await within(dialog).findByText(REFUSED)).toBeInTheDocument();
    await expectOnlyCloses(dialog);
    expect(calls).toHaveLength(1);
  });

  it.each(windows)("in %s, undoes as before while the server says nothing of a refusal", async (_where, open, confirm) => {
    const older = { data: linked } as TicketLinks;
    server.use(http.get("/tickets/{id}/links", ({ response }) => response(200).json(older)));
    const calls = serveUndo();
    const dialog = await open();
    await confirm(dialog);

    await waitFor(() => expect(calls).toHaveLength(1));
    await waitFor(() => expect(dialog).not.toBeInTheDocument());
  });

  it.each(windows.slice(2))("in %s, still closes when the refusal is about something else", async (_where, open, confirm) => {
    const failure = vi.spyOn(notify, "error");
    serveLinks(linked);
    serveUndo("Sem permissão.");
    const dialog = await open();
    await confirm(dialog);

    await waitFor(() => expect(dialog).not.toBeInTheDocument());
    expect(failure).toHaveBeenCalledWith("Sem permissão.");
  });

  it("in «Desfazer lançamento», keeps what was typed when the refusal is about something else", async () => {
    const failure = vi.spyOn(notify, "error");
    const links = serveLinks(linked);
    serveUndo("Sem permissão.");
    const [, open, confirm] = windows[0];
    const dialog = await open();
    await confirm(dialog);

    await waitFor(() => expect(links.reads).toBe(2));
    expect(failure).toHaveBeenCalledWith("Sem permissão.");
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveValue("Peso errado");
    await waitFor(() => expect(within(dialog).getByRole("button", { name: AGREE })).toBeEnabled());
  });

  it("in «Não lançar», says so and only closes when the refusal is about something else", async () => {
    serveLinks(linked);
    serveUndo("Sem permissão.");
    const [, open, confirm] = windows[1];
    const dialog = await open();
    await confirm(dialog);

    expect(await within(dialog).findByText("Você não tem permissão para marcar este ticket.")).toBeInTheDocument();
    expect(within(dialog).queryByText("Contrato de serviço 45")).not.toBeInTheDocument();
    await expectFocusOnClose(dialog);
  });

  it("keeps the focus in the review's window when it opens again already refused, and still keeps the ticket", async () => {
    serveLinks(linked, REFUSED);
    const kept: unknown[] = [];
    server.use(
      http.post("/tickets/{id}/scale-removal/keep", async ({ request, response }) => {
        kept.push(await request.json());
        return response(200).json({ data: aTicket() });
      }),
    );
    await openReview(aTicket({ scale_removal: aScaleRemoval({ reasons: ["linked"] }) }));
    for (const attempt of [1, 2]) {
      if (attempt === 2) await press("Aceitar: ticket 48213");
      const dialog = await screen.findByRole("dialog");
      expect(await within(dialog).findByText(REFUSED)).toBeInTheDocument();
      await waitFor(() => expect(dialog.contains(document.activeElement)).toBe(true));
      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(dialog).not.toBeInTheDocument());
    }

    await press("Manter como está: ticket 48213");
    const keep = await screen.findByRole("dialog", { name: "Manter o ticket 48213 no sistema?" });
    expect(within(keep).queryByText(REFUSED)).not.toBeInTheDocument();
    await userEvent.click(within(keep).getByRole("combobox", { name: "Motivo da exclusão" }));
    await userEvent.click(await screen.findByRole("option", { name: "Teste" }));
    await userEvent.click(within(keep).getByRole("button", { name: "Manter como está" }));
    await waitFor(() => expect(kept).toEqual([{ reason: "test" }]));
  });

  describe("an entry whose grain was already used", () => {
    beforeEach(() => {
      serveTicket(aTicket());
      server.use(
        http.get("/movements/{id}/reversal-preview", ({ response }) => response(200).json({ data: anEntryReversal() })),
      );
    });

    it("says whom to ask in the dialog, instead of leading to the page", async () => {
      serveLinks(linked, REFUSED);
      const { queryClient } = renderPage(<TicketPage id={TICKET_ID} />, { membership });
      await press("Desfazer lançamento");
      const dialog = await screen.findByRole("alertdialog");

      expect(await within(dialog).findByText(REFUSED)).toBeInTheDocument();
      await waitFor(() => expect(queryClient.isFetching()).toBe(0));
      expect(within(dialog).queryByText("Parte deste grão já foi usada.")).not.toBeInTheDocument();
      await expectOnlyCloses(dialog);
    });

    it("says it on the page too, in place of the reason and of Aceitar", async () => {
      serveLinks(linked, REFUSED);
      renderPage(<UndoEntryPage id={TICKET_ID} />, { membership });

      expect(await screen.findByText(REFUSED)).toBeInTheDocument();
      expect(screen.getByText("Contrato de serviço 45")).toBeInTheDocument();
      expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
      expect(screen.queryByRole("button", { name: "Aceitar" })).not.toBeInTheDocument();
      expect(screen.getByRole("link", { name: "Voltar ao ticket" })).toHaveAttribute(
        "href",
        `/balanca/tickets/${TICKET_ID}`,
      );
    });

    it("turns the page into that when the undo is refused", async () => {
      serveLinks(linked);
      serveUndo(REFUSED);
      server.use(http.post("/movements/{id}/reversal-acceptance", ({ response }) => response(204).empty()));
      renderPage(<UndoEntryPage id={TICKET_ID} />, { membership });

      await userEvent.type(await screen.findByRole("textbox", { name: "Motivo" }), "Peso errado");
      await waitFor(() => expect(screen.getByRole("button", { name: "Aceitar" })).toBeEnabled());
      await press("Aceitar");
      expect(await screen.findByRole("link", { name: "Voltar ao ticket" })).toBeInTheDocument();
      expect(screen.getByText(REFUSED)).toBeInTheDocument();
      expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    });
  });
});
