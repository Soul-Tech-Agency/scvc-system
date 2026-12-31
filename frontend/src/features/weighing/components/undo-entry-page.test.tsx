import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Ticket } from "../api/tickets";
import { TICKET_ID, aScaleRemoval, aTicket, anEntryReversal, anEntryUse } from "../test/factories";
import { confirmUndo, renderPage, serveTicket } from "../test/helpers";
import { TicketPage } from "./ticket-page";
import { UndoEntryPage } from "./undo-entry-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });

type Preview = components["schemas"]["EntryReversalPreviewData"];

const TICKET_HREF = `/balanca/tickets/${TICKET_ID}`;
const UNDO_HREF = `${TICKET_HREF}/desfazer`;
const SEE_UNDO = "Ver o que acontece se desfizer";
const GONE = "Este lançamento já foi desfeito ou mudou.";
const NO_STOCK =
  "O estoque da companhia não tem mais esta quantidade e não pode ficar negativo. Registre o que falta no estoque e tente de novo.";
const BLOCKED = { can_accept: false, preview_token: null };
const NOTHING_CLOSED = { month: null, harvest_id: null, harvest_name: null };

function servePreview(preview: Preview | ((page: number) => Preview)): number[] {
  const pages: number[] = [];
  server.use(
    http.get("/movements/{id}/reversal-preview", ({ params, request, response }) => {
      if (params.id !== aTicket().stock_movement_id) return response(404).json(errorBody("not_found", "Registro não encontrado."));
      const page = Number(new URL(request.url).searchParams.get("page"));
      pages.push(page);
      return response(200).json({ data: typeof preview === "function" ? preview(page) : preview });
    }),
  );
  return pages;
}

function serveUndo(): unknown[] {
  const calls: unknown[] = [];
  let ticket: Ticket = aTicket();
  serveTicket(() => ticket);
  server.use(
    http.post("/movements/{id}/reversal-acceptance", async ({ request, response }) => {
      calls.push(await request.json());
      return response(204).empty();
    }),
    http.post("/tickets/{id}/revert", async ({ request, response }) => {
      calls.push(await request.json());
      ticket = aTicket({ stock_status: "reversal_requested", stock_movement_id: null });
      return response(200).json({ data: ticket });
    }),
  );
  return calls;
}

function summary(): HTMLElement {
  const box = screen.getByRole("heading", { level: 2, name: "O que vai acontecer" }).closest("[data-slot='alert']");
  if (!(box instanceof HTMLElement)) throw new Error("No summary");
  return box;
}

function summaryLines(): (string | undefined)[] {
  return within(summary())
    .getAllByRole("listitem")
    .map((line) => line.textContent?.replaceAll("\u00a0", " "));
}

const reasonField = () => screen.getByRole("textbox", { name: "Motivo" });

async function pressAccept() {
  const accept = await screen.findByRole("button", { name: "Aceitar" });
  await waitFor(() => expect(accept).toBeEnabled());
  await userEvent.click(accept);
}

describe("UndoEntryPage", () => {
  beforeEach(() => resetNavigation());

  it("says what undoing does and does not do, and sends the acceptance before the undo", async () => {
    const success = vi.spyOn(notify, "success");
    const calls = serveUndo();
    servePreview(anEntryReversal());
    renderPage(<UndoEntryPage id={TICKET_ID} />);

    expect(await screen.findByText("Ana · Milho · safra Milho 2026 · entrada de 500,00 sc")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: "Desfazer a entrada do ticket 48213" })).toBeInTheDocument();
    expect(
      screen.getByText("Você vai desfazer só a entrada. A compra e o pagamento não são desfeitos."),
    ).toBeInTheDocument();
    expect(summaryLines()).toEqual([
      "Saldo de Ana hoje: 50,00 sc",
      "Sai a entrada: −500,00 sc",
      "O saldo fica em −450,00 sc (negativo)",
      "450,00 sc deste saldo já foram comprados em 12/10/2026.",
    ]);
    expect(
      screen.getByRole("heading", {
        level: 2,
        name: "Saídas deste saldo depois da entrada (nada disto é desfeito)",
      }),
    ).toBeInTheDocument();
    const row = within(screen.getByRole("table", { name: "Saídas deste saldo" })).getAllByRole("row")[1];
    expect(row).toHaveTextContent("Compra12/10/2026450,00 scCompra de Milho, Ana");
    expect(within(row).getByRole("link", { name: "Compra de Milho, Ana" })).toHaveAttribute(
      "href",
      "/comercial/compras/01960000-0000-7000-8000-0000000000c1",
    );
    expect(
      screen.getByText("A compra e o pagamento continuam como estão. Ana fica devendo 450,00 sc."),
    ).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.type(reasonField(), " Peso errado ");
    await pressAccept();

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(TICKET_HREF));
    expect(calls).toEqual([{ preview_token: "token-1" }, { reason: "Peso errado" }]);
    expect(success).toHaveBeenCalledWith("Desfazendo o lançamento no estoque.");
    expect(summaryLines()).toContain("O saldo fica em −450,00 sc (negativo)");
  });

  it("asks for the reason before it accepts anything", async () => {
    const calls = serveUndo();
    servePreview(anEntryReversal());
    renderPage(<UndoEntryPage id={TICKET_ID} />);

    await pressAccept();

    await waitFor(() =>
      expect(reasonField()).toHaveAccessibleDescription("Escreva por que o lançamento está sendo desfeito."),
    );
    expect(reasonField()).toHaveFocus();
    expect(calls).toEqual([]);
  });

  it("reads a balance that changed again, says both numbers, keeps the reason, and accepts the new ones", async () => {
    const failure = vi.spyOn(notify, "error");
    const calls = serveUndo();
    let preview = anEntryReversal();
    servePreview(() => preview);
    server.use(
      http.post("/movements/{id}/reversal-acceptance", async ({ request, response }) => {
        const body = await request.json();
        calls.push(body);
        if (body.preview_token === "token-2") return response(204).empty();
        preview = anEntryReversal({ balance_now: 1_200_000, balance_after: -28_800_000, preview_token: "token-2" });
        return response(409).json(errorBody("balance_changed", "O saldo mudou."));
      }),
    );
    renderPage(<UndoEntryPage id={TICKET_ID} />);
    await userEvent.type(await screen.findByRole("textbox", { name: "Motivo" }), "Peso errado");
    await pressAccept();

    const warning = await screen.findByText(
      "O saldo mudou enquanto você lia: era 50,00 sc, agora é 20,00 sc. Confira de novo e aceite.",
    );
    await waitFor(() => expect(warning.closest("[data-slot='alert']")).toHaveFocus());
    expect(summaryLines()).toContain("O saldo fica em −480,00 sc (negativo)");
    expect(reasonField()).toHaveValue("Peso errado");
    expect(failure).not.toHaveBeenCalled();
    expect(router.push).not.toHaveBeenCalled();

    await pressAccept();
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(TICKET_HREF));
    expect(calls).toEqual([{ preview_token: "token-1" }, { preview_token: "token-2" }, { reason: "Peso errado" }]);
  });

  it.each([
    [
      "period_closed",
      { kind: "closed_month", month: "2026-10", harvest_id: null, harvest_name: null },
      "O mês 10/2026 está fechado no financeiro. Antes de desfazer, o dono precisa reabrir o mês.",
    ],
    [
      "harvest_closing_in_force",
      { kind: "closed_harvest", month: null, harvest_id: "h1", harvest_name: "Milho 2026" },
      "A safra Milho 2026 está fechada. Antes de desfazer, o dono precisa reabrir a safra.",
    ],
    ["insufficient_stock", { ...NOTHING_CLOSED, kind: "insufficient_stock" }, NO_STOCK],
    ["movement_not_reversible", { ...NOTHING_CLOSED, kind: "not_posted" }, GONE],
    ["balance_changed", { ...NOTHING_CLOSED, kind: "insufficient_stock" }, NO_STOCK],
  ] as const)("stops offering to accept and says why when the stock refuses: %s", async (code, blocker, why) => {
    const calls = serveUndo();
    let preview = anEntryReversal();
    servePreview(() => preview);
    server.use(
      http.post("/movements/{id}/reversal-acceptance", ({ response }) => {
        preview = anEntryReversal({ ...BLOCKED, blockers: [blocker] });
        const refusal = errorBody(code, "O estoque recusou.");
        return code === "balance_changed" ? response(409).json(refusal) : response(422).json(refusal);
      }),
    );
    renderPage(<UndoEntryPage id={TICKET_ID} />);
    await userEvent.type(await screen.findByRole("textbox", { name: "Motivo" }), "Peso errado");
    await pressAccept();

    const sentence = await screen.findByText(why);
    await waitFor(() => expect(sentence.closest("[data-slot='alert']")).toHaveFocus());
    expect(screen.queryByRole("button", { name: "Aceitar" })).not.toBeInTheDocument();
    expect(screen.queryByText(/O saldo mudou enquanto você lia/)).not.toBeInTheDocument();
    expect(calls).toEqual([]);
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows why the undo was refused, keeps the reason, and repeats both calls", async () => {
    const calls = serveUndo();
    servePreview(anEntryReversal());
    let refused = true;
    server.use(
      http.post("/tickets/{id}/revert", async ({ request, response }) => {
        calls.push(await request.json());
        return refused
          ? response(403).json(errorBody("forbidden", "Este ticket está ligado a nota, contrato ou conta."))
          : response(200).json({ data: aTicket({ stock_status: "reversal_requested" }) });
      }),
    );
    renderPage(<UndoEntryPage id={TICKET_ID} />);
    await userEvent.type(await screen.findByRole("textbox", { name: "Motivo" }), "Peso errado");
    await pressAccept();

    const refusal = await screen.findByText("Este ticket está ligado a nota, contrato ou conta.");
    await waitFor(() => expect(refusal.closest("[role='alert']")).toHaveFocus());
    expect(reasonField()).toHaveValue("Peso errado");
    expect(router.push).not.toHaveBeenCalled();

    refused = false;
    await pressAccept();
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(TICKET_HREF));
    expect(calls).toEqual([
      { preview_token: "token-1" },
      { reason: "Peso errado" },
      { preview_token: "token-1" },
      { reason: "Peso errado" },
    ]);
  });

  it("says the entry is gone when someone else undid it meanwhile", async () => {
    servePreview(anEntryReversal());
    serveUndo();
    let ticket: Ticket = aTicket();
    serveTicket(() => ticket);
    server.use(
      http.post("/tickets/{id}/revert", ({ response }) => {
        ticket = aTicket({ stock_status: "reverted", stock_movement_id: null });
        return response(422).json(
          errorBody("ticket_not_posted", "Só um ticket lançado no estoque pode ter o lançamento desfeito."),
        );
      }),
    );
    renderPage(<UndoEntryPage id={TICKET_ID} />);
    await userEvent.type(await screen.findByRole("textbox", { name: "Motivo" }), "Peso errado");
    await pressAccept();

    expect(await screen.findByText(GONE)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar ao ticket" })).toHaveAttribute("href", TICKET_HREF);
    expect(screen.queryByRole("button", { name: "Aceitar" })).not.toBeInTheDocument();
  });

  it("says what is closed, the month before the harvest, and does not offer to accept", async () => {
    serveTicket(aTicket());
    servePreview(
      anEntryReversal({
        ...BLOCKED,
        blockers: [
          { kind: "closed_month", month: "2026-10", harvest_id: null, harvest_name: null },
          { kind: "closed_harvest", month: null, harvest_id: "h1", harvest_name: "Milho 2026" },
        ],
      }),
    );
    const page = renderPage(<UndoEntryPage id={TICKET_ID} />);

    const month = await screen.findByText(
      "O mês 10/2026 está fechado no financeiro. Antes de desfazer, o dono precisa reabrir o mês.",
    );
    const harvest = screen.getByText(
      "A safra Milho 2026 está fechada. Antes de desfazer, o dono precisa reabrir a safra.",
    );
    expect(month.compareDocumentPosition(harvest) & Node.DOCUMENT_POSITION_FOLLOWING).not.toBe(0);
    expect(harvest.compareDocumentPosition(summary()) & Node.DOCUMENT_POSITION_FOLLOWING).not.toBe(0);
    expect(screen.getByRole("link", { name: "Ver fechamento da safra" })).toHaveAttribute("href", "/estoque/safras/h1");
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Aceitar" })).not.toBeInTheDocument();
    expect(screen.queryByText(/Só o dono, ou quem tem/)).not.toBeInTheDocument();
    page.unmount();

    renderPage(<UndoEntryPage id={TICKET_ID} />, {
      membership: restrictedTo("ticket:read", "ticket:update", "harvest:read"),
    });
    expect(await screen.findByText(/A safra Milho 2026 está fechada\./)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver fechamento da safra" })).not.toBeInTheDocument();
  });

  it("does not say the company's stock goes below zero when it can't", async () => {
    serveTicket(aTicket());
    servePreview(
      anEntryReversal({
        ...BLOCKED,
        own_stock: true,
        owner_name: null,
        blockers: [{ kind: "insufficient_stock", month: null, harvest_id: null, harvest_name: null }],
      }),
    );
    const page = renderPage(<UndoEntryPage id={TICKET_ID} />);

    expect(await screen.findByText(NO_STOCK)).toBeInTheDocument();
    expect(summaryLines()).toContain("Saldo da companhia hoje: 50,00 sc");
    expect(screen.queryByText(/fica negativo em/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Aceitar" })).not.toBeInTheDocument();
    page.unmount();

    renderPage(<UndoEntryPage id={TICKET_ID} />, { membership: restrictedTo("ticket:read", "ticket:update") });
    expect(
      await screen.findByText(
        "O estoque da companhia não tem mais esta quantidade e não pode ficar negativo. Peça a quem lança no estoque a entrada que faltou; depois tente de novo.",
      ),
    ).toBeInTheDocument();
  });

  it("speaks of the company's stock, not of a debt, when the grain is the company's", async () => {
    serveTicket(aTicket());
    servePreview(anEntryReversal({ own_stock: true, owner_name: null }));
    renderPage(<UndoEntryPage id={TICKET_ID} />);

    expect(await screen.findByText(/O estoque da companhia fica negativo em 450,00 sc\./)).toBeInTheDocument();
    expect(screen.queryByText(/devendo/)).not.toBeInTheDocument();
  });

  it("shows everything to who can't accept, and who can", async () => {
    serveTicket(aTicket());
    servePreview(anEntryReversal(BLOCKED));
    renderPage(<UndoEntryPage id={TICKET_ID} />);

    expect(
      await screen.findByText(
        "Só o dono, ou quem tem as permissões «Editar Tickets», «Criar Movimentos» e «Ver Saldos de estoque», pode desfazer esta entrada. Peça a uma dessas pessoas.",
      ),
    ).toBeInTheDocument();
    expect(summaryLines()).toContain("O saldo fica em −450,00 sc (negativo)");
    expect(screen.getByRole("table", { name: "Saídas deste saldo" })).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Aceitar" })).not.toBeInTheDocument();
  });

  it("gives no figure of the balance nor the exits to who can't see them", async () => {
    serveTicket(aTicket());
    servePreview(
      anEntryReversal({
        ...BLOCKED,
        balance_now: null,
        balance_after: null,
        purchased_quantity: null,
        uses: null,
        uses_total: null,
      }),
    );
    renderPage(<UndoEntryPage id={TICKET_ID} />);

    expect(
      await screen.findByText("Só quem tem a permissão «Ver Movimentos» vê onde a entrada foi usada."),
    ).toBeInTheDocument();
    expect(summaryLines()).toEqual([
      "Parte deste grão já foi usada. Desfazer a entrada pode deixar o saldo negativo.",
    ]);
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(screen.queryByText(/devendo/)).not.toBeInTheDocument();
  });

  it("accepts nothing while it can't tell what will happen", async () => {
    let fail = true;
    serveTicket(aTicket());
    server.use(
      http.get("/movements/{id}/reversal-preview", ({ response }) =>
        fail
          ? response(500).json(errorBody("internal", "Erro interno."))
          : response(200).json({ data: anEntryReversal() }),
      ),
    );
    renderPage(<UndoEntryPage id={TICKET_ID} />);

    expect(await screen.findByText("Não foi possível calcular o que vai acontecer.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Aceitar" })).not.toBeInTheDocument();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("button", { name: "Aceitar" })).toBeInTheDocument();
  });

  it("does not accept while it can't show what is linked to the ticket", async () => {
    serveTicket(aTicket());
    servePreview(anEntryReversal());
    let fail = true;
    server.use(
      http.get("/tickets/{id}/links", ({ response }) =>
        fail
          ? response(500).json(errorBody("internal", "Erro interno."))
          : response(200).json({ data: [{ kind: "nfe", reference: "1234", record_id: "n1", detail: null }] }),
      ),
    );
    renderPage(<UndoEntryPage id={TICKET_ID} />);

    const retry = await screen.findByRole("button", { name: "Tentar de novo" });
    expect(screen.getByRole("button", { name: "Aceitar" })).toBeDisabled();
    fail = false;
    await userEvent.click(retry);
    expect(await screen.findByText("NF-e 1234")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Aceitar" })).toBeEnabled();
  });

  it("brings the next exits on demand and moves the focus to the first of them", async () => {
    const withdrawal = (index: number) =>
      anEntryUse({
        kind: "withdrawal",
        purchase_id: null,
        movement_id: `m${index}`,
        description: `Retirada ${index}`,
      });
    serveTicket(aTicket());
    const pages = servePreview((page) =>
      anEntryReversal({
        purchased_quantity: 0,
        uses: page === 1 ? Array.from({ length: 20 }, (_, index) => withdrawal(index + 1)) : [withdrawal(21)],
        uses_total: 21,
      }),
    );
    renderPage(<UndoEntryPage id={TICKET_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Mostrar mais" }));
    const last = await screen.findByRole("link", { name: "Retirada 21" });
    expect(last).toHaveAttribute("href", "/estoque/movimentos/m21");
    await waitFor(() => expect(last.closest("tr")).toHaveFocus());
    expect(screen.queryByRole("button", { name: "Mostrar mais" })).not.toBeInTheDocument();
    expect(pages).toEqual([1, 2]);
    expect(
      screen.getByText("O que já saiu continua como está. Ana fica devendo 450,00 sc."),
    ).toBeInTheDocument();
  });

  it("does not speak of a negative balance nor of a debt when the balance stays", async () => {
    serveTicket(aTicket());
    servePreview(anEntryReversal({ used: false, balance_now: 48_000_000, balance_after: 18_000_000 }));
    renderPage(<UndoEntryPage id={TICKET_ID} />);

    await screen.findByRole("button", { name: "Aceitar" });
    expect(summaryLines()).toContain("O saldo fica em 300,00 sc");
    expect(screen.queryByText(/negativo|devendo/)).not.toBeInTheDocument();
  });

  it("asks before it throws the typed reason away", async () => {
    serveTicket(aTicket());
    servePreview(anEntryReversal());
    renderPage(<UndoEntryPage id={TICKET_ID} />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Motivo" }), "Peso");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(router.push).not.toHaveBeenCalled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(TICKET_HREF));
  });

  it("shows the exits as cards on a phone, without a link to a purchase the person can't open", async () => {
    setViewportWidth(360);
    serveTicket(aTicket());
    servePreview(anEntryReversal(BLOCKED));
    renderPage(<UndoEntryPage id={TICKET_ID} />, {
      membership: restrictedTo("ticket:read", "ticket:update", "movement:read", "stock_balance:read"),
    });

    const card = within(await screen.findByRole("list", { name: "Saídas deste saldo" })).getByRole("listitem");
    expect(card).toHaveTextContent("Compra450,00 scCompra de Milho, Ana12/10/2026");
    expect(within(card).queryByRole("link")).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("asks the stock for nothing on behalf of who may only read tickets", async () => {
    serveTicket(aTicket());
    const pages = servePreview(anEntryReversal());
    renderPage(<UndoEntryPage id={TICKET_ID} />, { membership: restrictedTo("ticket:read") });

    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    expect(pages).toEqual([]);
  });

  it("has no page for an exit nor for an entry that is no longer in the stock", async () => {
    const pages = servePreview(anEntryReversal());
    serveTicket(aTicket({ direction: "outbound" }));
    const page = renderPage(<UndoEntryPage id={TICKET_ID} />);
    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    page.unmount();

    serveTicket(aTicket({ stock_status: "reverted", stock_movement_id: null }));
    renderPage(<UndoEntryPage id={TICKET_ID} />);
    expect(await screen.findByText(GONE)).toBeInTheDocument();
    expect(pages).toEqual([]);
  });
});

describe("how one gets to the undo of an entry already used", () => {
  beforeEach(() => resetNavigation());

  it.each([
    ["inbound", "insufficient_stock", true],
    ["inbound", "period_closed", false],
    ["outbound", "insufficient_stock", false],
  ] as const)("offers it on a refused undo: %s, %s", async (direction, stock_rejection, offered) => {
    serveTicket(aTicket({ direction, stock_rejection }));
    renderPage(<TicketPage id={TICKET_ID} />, { membership: restrictedTo("ticket:read", "ticket:update") });

    await screen.findByText("Não foi possível desfazer o lançamento.");
    expect(screen.queryByRole("link", { name: SEE_UNDO })?.getAttribute("href")).toBe(offered ? UNDO_HREF : undefined);
  });

  it("offers neither the page nor the dialog to who may only read tickets", async () => {
    serveTicket(aTicket({ stock_rejection: "insufficient_stock" }));
    renderPage(<TicketPage id={TICKET_ID} />, { membership: restrictedTo("ticket:read") });

    await screen.findByText("Não foi possível desfazer o lançamento.");
    expect(screen.queryByRole("link", { name: SEE_UNDO })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Desfazer lançamento" })).not.toBeInTheDocument();
  });

  it("does not offer it while the ticket waits for a decision about the scale", async () => {
    serveTicket(aTicket({ stock_rejection: "insufficient_stock", scale_removal: aScaleRemoval() }));
    renderPage(<TicketPage id={TICKET_ID} />);

    await screen.findByText("Não foi possível desfazer o lançamento.");
    expect(screen.queryByRole("link", { name: SEE_UNDO })).not.toBeInTheDocument();
  });

  async function openUndo(ticket: Ticket) {
    serveTicket(ticket);
    renderPage(<TicketPage id={TICKET_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Desfazer lançamento" }));
    return screen.findByRole("alertdialog", { name: "Desfazer o lançamento do ticket 48213?" });
  }

  it("gives way to the page when part of the grain was used", async () => {
    servePreview(anEntryReversal());
    const dialog = await openUndo(aTicket());

    expect(await within(dialog).findByText("Parte deste grão já foi usada.")).toBeInTheDocument();
    expect(within(dialog).queryByRole("textbox", { name: "Motivo" })).not.toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "Desfazer lançamento" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: SEE_UNDO }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(UNDO_HREF));
  });

  it("does not ask for a reason it may throw away before it knows if the grain was used", async () => {
    let answer: () => void = () => undefined;
    const held = new Promise<void>((resolve) => {
      answer = resolve;
    });
    server.use(
      http.get("/movements/{id}/reversal-preview", async ({ response }) => {
        await held;
        return response(200).json({ data: anEntryReversal({ used: false }) });
      }),
    );
    const dialog = await openUndo(aTicket());

    expect(await within(dialog).findByText("Nada está ligado a este ticket.")).toBeInTheDocument();
    expect(within(dialog).getByRole("status")).toHaveTextContent("Calculando o que vai acontecer…");
    expect(within(dialog).queryByRole("textbox", { name: "Motivo" })).not.toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Desfazer lançamento" })).toBeDisabled();
    answer();
    expect(await within(dialog).findByRole("textbox", { name: "Motivo" })).toBeInTheDocument();
    expect(within(dialog).queryByRole("status")).not.toBeInTheDocument();
    expect(within(dialog).queryByText("Parte deste grão já foi usada.")).not.toBeInTheDocument();
  });

  it("undoes as before when the preview can't be read", async () => {
    const calls = serveUndo();
    server.use(
      http.get("/movements/{id}/reversal-preview", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno.")),
      ),
    );
    renderPage(<TicketPage id={TICKET_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Desfazer lançamento" }));
    await confirmUndo(await screen.findByRole("alertdialog"));

    await waitFor(() => expect(calls).toEqual([{ reason: "Peso errado" }]));
  });

  it("asks for no preview of an exit", async () => {
    const pages = servePreview(anEntryReversal());
    const dialog = await openUndo(aTicket({ direction: "outbound" }));

    expect(await within(dialog).findByRole("textbox", { name: "Motivo" })).toBeInTheDocument();
    expect(await within(dialog).findByText("Nada está ligado a este ticket.")).toBeInTheDocument();
    expect(pages).toEqual([]);
  });
});
