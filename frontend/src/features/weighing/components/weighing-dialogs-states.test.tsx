import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http as rawHttp, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { Ticket } from "../api/tickets";
import { aTicket, aTicketParticipant, aTicketProduct } from "../test/factories";
import { renderPage } from "../test/helpers";
import { RemoveTicketDialog } from "./stock-dialogs";
import { ThirdPartyDialog } from "./third-party-dialog";
import { TicketStatusBlock } from "./ticket-status-block";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function openDialog(ticket: Ticket) {
  const props = {
    onOpenChange: vi.fn<(open: boolean) => void>(),
    onRefresh: vi.fn<() => void>(),
    onGone: vi.fn<() => void>(),
    onSaved: vi.fn<(saved: Ticket) => void>(),
  };
  renderPage(<ThirdPartyDialog ticket={ticket} open {...props} />);
  return props;
}

const rejected = aTicket({ stock_status: "rejected", stock_rejection: "insufficient_stock", stock_movement_id: null });
const unmarkable = aTicket({ stock_status: "skipped", third_party: true, stock_movement_id: null });

async function reasonBox() {
  const dialog = await screen.findByRole("dialog");
  return { dialog, reason: within(dialog).getByRole("textbox", { name: "Motivo da correção" }) };
}

describe("ThirdPartyDialog states", () => {
  beforeEach(() => vi.restoreAllMocks());

  it("is named by its title, described by its first sentence and the consequence, and labels the field", async () => {
    openDialog(rejected);

    const { dialog, reason } = await reasonBox();
    expect(dialog).toHaveAccessibleName("Marcar o ticket 48213 como pesagem avulsa?");
    expect(dialog).toHaveAccessibleDescription(
      /Pesagem avulsa é o caminhão de terceiros que a balança pesa\. Não entra no estoque e não gera cobrança\..*Ao salvar, o ticket fica “Fora do estoque”\./,
    );
    expect(reason).toHaveAccessibleDescription("Fica registrado com o seu nome, a data e o que mudou.");
    expect(reason).toHaveAttribute("rows", "3");
    expect(dialog).not.toHaveTextContent("/500");
    expect(within(dialog).getByRole("status")).toHaveTextContent("Ao salvar, o ticket fica “Fora do estoque”.");
  });

  it("names the primary button for the action, never 'Salvar'", async () => {
    const first = openDialog(rejected);
    const { dialog } = await reasonBox();
    expect(within(dialog).getByRole("button", { name: "Marcar como avulsa" })).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: /^Salvar$|^OK$/ })).not.toBeInTheDocument();
    expect(first.onOpenChange).not.toHaveBeenCalled();
  });

  it("asks for the reason with the three messages of the spec", async () => {
    openDialog(rejected);
    const { dialog, reason } = await reasonBox();

    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como avulsa" }));
    expect(await within(dialog).findByText("Informe o motivo da correção.")).toBeInTheDocument();
    expect(reason).toHaveAttribute("aria-invalid", "true");
    await userEvent.type(reason, "ab");
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como avulsa" }));
    expect(await within(dialog).findByText("Use pelo menos 3 caracteres.")).toBeInTheDocument();
    await userEvent.clear(reason);
    await userEvent.click(reason);
    await userEvent.paste("x".repeat(10_001));
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como avulsa" }));
    expect(await within(dialog).findByText("Use no máximo 10.000 caracteres.")).toBeInTheDocument();
  });

  it("takes Enter in the reason as a line break and does not send", async () => {
    let calls = 0;
    server.use(
      http.patch("/tickets/{id}", ({ response }) => {
        calls += 1;
        return response(200).json({ data: aTicket() });
      }),
    );
    openDialog(rejected);
    const { reason } = await reasonBox();

    await userEvent.type(reason, "linha um{Enter}linha dois");
    expect(reason).toHaveValue("linha um\nlinha dois");
    expect(calls).toBe(0);
  });

  it("closes with Cancelar and with Escape, with no question", async () => {
    const first = openDialog(rejected);
    const { dialog, reason } = await reasonBox();
    await userEvent.type(reason, "Texto digitado");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    expect(first.onOpenChange).toHaveBeenCalledWith(false);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();

    await userEvent.keyboard("{Escape}");
    expect(first.onOpenChange.mock.calls.length).toBeGreaterThan(1);
  });

  it("shows 'Salvando…', disables the field and both buttons, and does not close until the API answers", async () => {
    let release: () => void = () => undefined;
    const hold = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.patch("/tickets/{id}", async ({ response }) => {
        await hold;
        return response(200).json({ data: aTicket({ stock_status: "skipped", third_party: true }) });
      }),
    );
    const props = openDialog(rejected);
    const { dialog, reason } = await reasonBox();

    await userEvent.type(reason, "Caminhão do vizinho");
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como avulsa" }));

    expect(await within(dialog).findByRole("button", { name: "Salvando…" })).toBeDisabled();
    expect(reason).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled();
    expect(within(dialog).queryByRole("button", { name: "Close" })).not.toBeInTheDocument();
    expect(props.onOpenChange).not.toHaveBeenCalled();
    release();
    await waitFor(() => expect(props.onOpenChange).toHaveBeenCalledWith(false));
  });

  it("toasts 'Ticket corrigido.', closes, and hands the new ticket to the caller", async () => {
    const success = vi.spyOn(notify, "success");
    const next = aTicket({ stock_status: "skipped", third_party: true, corrected: true });
    server.use(http.patch("/tickets/{id}", ({ response }) => response(200).json({ data: next })));
    const props = openDialog(rejected);
    const { dialog, reason } = await reasonBox();

    await userEvent.type(reason, "Caminhão do vizinho");
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como avulsa" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Ticket corrigido."));
    expect(props.onSaved).toHaveBeenCalledWith(next);
    expect(props.onOpenChange).toHaveBeenCalledWith(false);
  });

  it("trims the reason before sending", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.patch("/tickets/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aTicket() });
      }),
    );
    openDialog(unmarkable);
    const { dialog, reason } = await reasonBox();

    await userEvent.type(reason, "   Era nosso   ");
    await userEvent.click(within(dialog).getByRole("button", { name: "Desmarcar avulsa" }));

    await waitFor(() => expect(bodies).toEqual([{ third_party: false, reason: "Era nosso" }]));
  });

  it("offers a refresh that closes the dialog on a conflict", async () => {
    server.use(
      http.patch("/tickets/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "O ticket foi alterado ao mesmo tempo.")),
      ),
    );
    const props = openDialog(rejected);
    const { dialog, reason } = await reasonBox();

    await userEvent.type(reason, "Terceiro");
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como avulsa" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent("O ticket foi alterado ao mesmo tempo.");
    expect(within(dialog).getByRole("button", { name: "Marcar como avulsa" })).toBeEnabled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    expect(props.onRefresh).toHaveBeenCalled();
    expect(props.onOpenChange).toHaveBeenCalledWith(false);
  });

  it("shows a 403 inside the dialog with the API's message", async () => {
    server.use(
      http.patch("/tickets/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Só uma pessoa pode corrigir um ticket.")),
      ),
    );
    openDialog(rejected);
    const { dialog, reason } = await reasonBox();

    await userEvent.type(reason, "Terceiro");
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como avulsa" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent("Só uma pessoa pode corrigir um ticket.");
  });

  it("shows a network failure inside the dialog and keeps the reason", async () => {
    server.use(rawHttp.patch(`${API_URL}/tickets/:id`, () => HttpResponse.error()));
    openDialog(rejected);
    const { dialog, reason } = await reasonBox();

    await userEvent.type(reason, "Terceiro");
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como avulsa" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
    expect(reason).toHaveValue("Terceiro");
  });

  it("toasts a server failure and keeps the dialog open with the reason", async () => {
    const error = vi.spyOn(notify, "error");
    server.use(
      http.patch("/tickets/{id}", ({ response }) => response(500).json(errorBody("internal", "Erro interno. Tente novamente."))),
    );
    const props = openDialog(rejected);
    const { dialog, reason } = await reasonBox();

    await userEvent.type(reason, "Terceiro");
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como avulsa" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(reason).toHaveValue("Terceiro");
    expect(props.onOpenChange).not.toHaveBeenCalled();
  });

  it("clears an old error and an old reason when the dialog is opened again", async () => {
    server.use(
      http.patch("/tickets/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "O ticket foi alterado ao mesmo tempo.")),
      ),
    );
    const props = { onOpenChange: vi.fn(), onRefresh: vi.fn(), onGone: vi.fn() };
    const view = renderPage(<ThirdPartyDialog ticket={rejected} open {...props} />);
    const { dialog, reason } = await reasonBox();
    await userEvent.type(reason, "Terceiro");
    await userEvent.click(within(dialog).getByRole("button", { name: "Marcar como avulsa" }));
    await within(dialog).findByRole("alert");

    view.rerender(<ThirdPartyDialog ticket={rejected} open={false} {...props} />);
    view.rerender(<ThirdPartyDialog ticket={rejected} open {...props} />);

    const again = await reasonBox();
    expect(again.reason).toHaveValue("");
    expect(within(again.dialog).queryByRole("alert")).not.toBeInTheDocument();
  });

  it("tells a ticket with no product, or net weight zero, that unmarking keeps it out", async () => {
    openDialog(aTicket({ stock_status: "skipped", third_party: true, product: null }));
    const { dialog } = await reasonBox();
    expect(within(dialog).getByRole("status")).toHaveTextContent("O ticket não tem produto: ao salvar, continua fora do estoque.");
  });

  it("previews an unmark of a ticket whose producer is missing", async () => {
    openDialog(
      aTicket({
        stock_status: "skipped",
        third_party: true,
        participants: [aTicketParticipant({ partner_id: null, partner_name: null })],
      }),
    );
    const { dialog } = await reasonBox();
    expect(within(dialog).getByRole("status")).toHaveTextContent(
      "Falta vincular o produtor: ao salvar, o ticket fica aguardando vínculo.",
    );
  });

  it("previews an unmark of a ticket whose product is missing", async () => {
    openDialog(
      aTicket({
        stock_status: "skipped",
        third_party: true,
        product: aTicketProduct({ product_id: null, product_name: null }),
      }),
    );
    const { dialog } = await reasonBox();
    expect(within(dialog).getByRole("status")).toHaveTextContent(
      "Falta vincular o produto: ao salvar, o ticket fica aguardando vínculo.",
    );
  });
});

describe("TicketStatusBlock waiting", () => {
  const statusActions = () => ({
    onLink: vi.fn(),
    onRepost: vi.fn(),
    onRevert: vi.fn(),
    onDoNotPost: vi.fn(),
    onUndoMark: vi.fn(),
    onDecide: vi.fn(),
    onRefresh: vi.fn(),
  });

  function block(ticket: Ticket, props: Partial<Parameters<typeof TicketStatusBlock>[0]> = {}) {
    const actions = statusActions();
    renderPage(<TicketStatusBlock ticket={ticket} actions={actions} timedOut={false} refreshing={false} urgent={false} {...props} />);
    return actions;
  }

  it("says the stock has not answered, with a refresh, after the wait ran out", async () => {
    const actions = block(aTicket({ stock_status: "requested" }), { timedOut: true });

    expect(screen.getByText("O estoque ainda não respondeu. Isso pode levar alguns minutos.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
    expect(actions.onRefresh).toHaveBeenCalled();
  });

  it("says the same for an undo that is still waiting, and disables the refresh while it reads", () => {
    block(aTicket({ stock_status: "reversal_requested" }), { timedOut: true, refreshing: true });

    expect(screen.getByText("O estoque ainda não respondeu. Isso pode levar alguns minutos.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Atualizar" })).toBeDisabled();
  });

  it("says it for a ticket whose links are complete but the job did not move it", () => {
    block(aTicket({ stock_status: "awaiting_links" }), { timedOut: true });

    expect(screen.getByText("O estoque ainda não respondeu. Isso pode levar alguns minutos.")).toBeInTheDocument();
  });

  it("does not say it for a ticket that is still missing a link", () => {
    block(
      aTicket({ stock_status: "awaiting_links", participants: [aTicketParticipant({ partner_id: null, partner_name: null })] }),
      { timedOut: true },
    );

    expect(screen.queryByText(/ainda não respondeu/)).not.toBeInTheDocument();
  });

  it("does not say it while the wait is still running", () => {
    block(aTicket({ stock_status: "requested" }));
    expect(screen.queryByText(/ainda não respondeu/)).not.toBeInTheDocument();
  });

  it("uses role 'alert' for a refusal the person just caused and 'status' otherwise", () => {
    const first = renderPage(
      <TicketStatusBlock
        ticket={aTicket({ stock_status: "rejected", stock_rejection: "invalid" })}
        actions={statusActions()}
        timedOut={false}
        refreshing={false}
        urgent
      />,
    );
    const heading = screen.getByRole("heading", { level: 2 });
    expect(heading.closest("[data-slot='alert']")).toHaveAttribute("role", "alert");
    first.unmount();

    renderPage(
      <TicketStatusBlock
        ticket={aTicket({ stock_status: "rejected", stock_rejection: "invalid" })}
        actions={statusActions()}
        timedOut={false}
        refreshing={false}
        urgent={false}
      />,
    );
    expect(screen.getByRole("heading", { level: 2 }).closest("[data-slot='alert']")).toHaveAttribute("role", "status");
  });

  it("keeps a non-refusal situation as 'status' even when the person just acted", () => {
    block(aTicket({ stock_status: "reverted" }), { urgent: true });
    expect(screen.getByRole("heading", { level: 2 }).closest("[data-slot='alert']")).toHaveAttribute("role", "status");
  });
});

describe("RemoveTicketDialog", () => {
  const twin = { ticket_id: "t-2", scale_code: "M-1", removed_at_scale: false };

  it.each([
    ["warns about the next trips beside a typed ticket", false, true],
    ["says nothing about them beside a marked one", true, false],
  ])("%s", async (_name, do_not_post, warns) => {
    const ticket = aTicket({ ...rejected, possible_duplicates: [{ ...twin, do_not_post }] });
    renderPage(<RemoveTicketDialog ticket={ticket} open onOpenChange={vi.fn()} onRefresh={vi.fn()} onRemoved={vi.fn()} />);

    const dialog = await screen.findByRole("alertdialog");
    expect(dialog.textContent?.includes("as próximas viagens deste caminhão")).toBe(warns);
  });
});
