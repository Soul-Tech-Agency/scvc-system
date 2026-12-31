import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { restrictedTo } from "@/test/render";

import type { NotChargedEntry } from "../api/not-charged";
import { TITLE_ID, aSettlement, aTitle } from "../test/factories";
import { renderPage, serveTitle } from "../test/helpers";
import { OFFSET_ID, REASON, anEntry, serveNotCharged, type Failure } from "../test/not-charged";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const REVERSED = anEntry({
  offset_id: "01960000-0000-7000-8000-0000000001f2",
  amount: 11_800,
  reason: "Item pago pela Cerealista, acordado.",
  settled_on: "2026-12-10",
  created_at: "2026-12-10T12:00:00Z",
  reversed: { by_name: "Cassio Lima", at: "2026-12-11T15:00:00Z", reason: "Foi lançado na conta errada." },
});

function waived(entries: NotChargedEntry[] = [REVERSED, anEntry()], overrides: Partial<ReturnType<typeof aTitle>> = {}) {
  return {
    ...aTitle({
      kind: "receivable",
      description: "Manutenção L200",
      amount: 300_000,
      settled_amount: 124_000,
      open_amount: 176_000,
      status: "partial",
      has_settlements: true,
      settlements: [
        aSettlement({
          kind: "offset",
          account_id: null,
          account_name: null,
          offset: null,
          offset_id: OFFSET_ID,
          offset_purpose: "not_charged",
          not_charged: true,
          amount: 124_000,
          net: 124_000,
        }),
      ],
      ...overrides,
    }),
    not_charged: entries,
    not_charged_amount: entries.reduce((sum, entry) => (entry.reversed ? sum : sum + entry.amount), 0),
  };
}

describe("the Não cobrado section", () => {
  it("lists the live and reversed lines, newest first, and keeps them out of Baixas", async () => {
    serveTitle(() => waived());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const section = (await screen.findByRole("heading", { name: "Não cobrado", level: 2 })).closest("section");
    if (!section) throw new Error("section");
    const items = within(section).getAllByRole("listitem");
    expect(items[0]).toHaveTextContent(`Não cobrado: R$ 1.240,00 · ${REASON} · Ana Souza, 14/12/2026`);
    expect(items[1]).toHaveTextContent("Não cobrado: R$ 118,00 · Item pago pela Cerealista, acordado. · Ana Souza, 10/12/2026");
    expect(items[1]).toHaveTextContent("Estornado por Cassio Lima em 11/12/2026: Foi lançado na conta errada.");
    expect(within(items[1] as HTMLElement).getByText("Estornado")).toBeInTheDocument();
    expect(within(section).getAllByRole("button", { name: /Estornar o Não cobrado/ })).toHaveLength(1);
    expect(screen.getByText("Nenhuma baixa nesta conta.")).toBeInTheDocument();
    expect(screen.getByText("Não cobrado: R$ 1.240,00", { selector: "[data-slot='badge']" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: formatMoney(124_000) })).toHaveAttribute("href", "#nao-cobrado");
  });

  it("is read by every member who sees the conta, without Estornar", async () => {
    serveTitle(() => waived());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />, { membership: restrictedTo("title:read") });
    expect(await screen.findByRole("heading", { name: "Não cobrado", level: 2 })).toBeInTheDocument();
    expect(screen.getByText(new RegExp(REASON.replace(/[.:]/g, "\\$&")))).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Estornar o Não cobrado/ })).not.toBeInTheDocument();
  });

  it("is not drawn on a conta without Não cobrado", async () => {
    serveTitle(() => aTitle({ kind: "receivable" }));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    await screen.findByRole("heading", { name: "Baixas" });
    expect(screen.queryByRole("heading", { name: "Não cobrado" })).not.toBeInTheDocument();
  });

  it.each([
    ["the owner", undefined, "Estorne o Não cobrado antes."],
    [
      "who isn't one",
      restrictedTo("title:read", "title:delete", "settlement:delete"),
      "Peça a um dono para estornar o Não cobrado antes.",
    ],
  ])("disables Remover with the Não cobrado hint, for %s", async (_, membership, hint) => {
    serveTitle(() => waived());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />, { membership });
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    expect(await screen.findByRole("menuitem", { name: /Remover/ })).toHaveAccessibleDescription(hint);
  });

  it("shows the status Não cobrado on a conta closed only by it", async () => {
    serveTitle(() => waived([anEntry()], { status: "not_charged", open_amount: 0 }));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    await screen.findByRole("heading", { name: "Não cobrado", level: 2 });
    expect(screen.getByText("Não cobrado", { selector: "[data-slot='badge']" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Dar baixa" })).not.toBeInTheDocument();
  });
});

describe("Estornar o Não cobrado", () => {
  async function openReverse() {
    await userEvent.click(
      await screen.findByRole("button", { name: `Estornar o Não cobrado de 14/12/2026, ${formatMoney(124_000)}` }),
    );
    return screen.findByRole("dialog", { name: "Estornar o Não cobrado?" });
  }

  it("reverses with a reason and focuses the section", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveTitle(() => waived());
    const served = serveNotCharged({ title: () => waived() });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openReverse();
    expect(within(dialog).getByText("Manutenção L200 · Não cobrado em 14/12/2026 · R$ 1.240,00")).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "A conta volta a ficar em aberto em R$ 1.240,00. O Não cobrado continua no histórico, com o estorno.",
      ),
    ).toBeInTheDocument();
    const reason = within(dialog).getByRole("textbox", { name: "Motivo do estorno" });
    expect(reason).toHaveFocus();
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(
      await within(dialog).findByText("Escreva o motivo do estorno (pelo menos 10 caracteres)."),
    ).toBeInTheDocument();
    await userEvent.type(reason, "Foi lançado na conta errada.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(served.reverses).toEqual([{ id: OFFSET_ID, body: { reason: "Foi lançado na conta errada.", version: 3 } }]);
    expect(success).toHaveBeenCalledWith("Não cobrado estornado. A conta voltou a ficar em aberto.");
    await waitFor(() => expect(screen.getByRole("heading", { name: "Não cobrado", level: 2 })).toHaveFocus());
  });

  it("asks which load the amount was for, with nothing chosen", async () => {
    const title = {
      ...waived(),
      payment_loads: [
        { sale_id: "01960000-0000-7000-8000-0000000c0010", sold_on: "2026-11-05", quantity: 6_000_000, value: 150_000, undone: false },
        { sale_id: "01960000-0000-7000-8000-0000000c0011", sold_on: "2026-11-06", quantity: 6_000_000, value: 150_000, undone: true },
      ],
    };
    serveTitle(() => title);
    const served = serveNotCharged({ title: () => title });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openReverse();
    expect(within(dialog).getByRole("button", { name: "Estornar" })).toBeDisabled();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Foi lançado na conta errada.");
    await userEvent.click(within(dialog).getByRole("radio", { name: /^Carga de 06/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(served.reverses).toHaveLength(1));
    expect(served.reverses[0]).toMatchObject({ body: { load_sale_id: "01960000-0000-7000-8000-0000000c0011" } });
  });

  it("closes with a toast when it was already reversed", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveTitle(() => waived());
    serveNotCharged({ title: () => waived(), reverse: { status: 404, code: "not_found", message: "x" } });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openReverse();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Foi lançado na conta errada.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(error).toHaveBeenCalledWith("Este Não cobrado já foi estornado.");
  });

  it.each<[Failure, string, string]>([
    [{ status: 409, code: "conflict", message: "x" }, "Esta conta mudou desde que você abriu. Atualize e tente de novo.", "Atualizar"],
    [{ status: 403, code: "forbidden", message: "x" }, "Só o dono da companhia pode estornar o Não cobrado.", "Fechar"],
    [
      { status: 422, code: "offset_is_intercompany", message: "x" },
      "Este Não cobrado vale para as duas companhias. Estorne pelo acerto entre companhias.",
      "Fechar",
    ],
  ])("shows %o in an alert", async (failure, text, button) => {
    serveTitle(() => waived());
    serveNotCharged({ title: () => waived(), reverse: failure });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openReverse();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Foi lançado na conta errada.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(text);
    expect(within(dialog).getByText(button, { selector: "button" })).toBeInTheDocument();
  });

  it("uses the payable texts for a dívida perdoada", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const forgiven = () =>
      waived([anEntry({ purpose: "creditor_forgave" })], { kind: "payable", settlements: [] });
    serveTitle(forgiven);
    serveNotCharged({ title: forgiven });
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await userEvent.click(
      await screen.findByRole("button", { name: `Estornar a dívida perdoada de 14/12/2026, ${formatMoney(124_000)}` }),
    );
    const dialog = await screen.findByRole("dialog", { name: "Estornar a dívida perdoada?" });
    expect(within(dialog).getByText("Manutenção L200 · Perdoada em 14/12/2026 · R$ 1.240,00")).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "A conta volta a ficar em aberto em R$ 1.240,00. A dívida perdoada continua no histórico, com o estorno.",
      ),
    ).toBeInTheDocument();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Foi lançado na conta errada.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(success).toHaveBeenCalledWith("Dívida perdoada estornada. A conta voltou a ficar em aberto.");
  });

  it("puts a 422 invalid reason under the field", async () => {
    serveTitle(() => waived());
    serveNotCharged({
      title: () => waived(),
      reverse: { status: 422, code: "invalid", field: "reason", message: "O motivo tem caracteres inválidos." },
    });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openReverse();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Foi lançado na conta errada.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(await within(dialog).findByText("O motivo tem caracteres inválidos.")).toBeInTheDocument();
  });
});
