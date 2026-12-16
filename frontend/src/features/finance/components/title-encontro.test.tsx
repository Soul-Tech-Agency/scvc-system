import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { formatMoney as rawMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { restrictedTo } from "@/test/render";

import { TITLE_ID, aSettlement } from "../test/factories";
import { renderPage, serveTitle } from "../test/helpers";
import {
  ENCONTRO_ID,
  ENCONTRO_REASON,
  RECEIVABLE_ID,
  aPurchasePayable,
  anEncontroSettlement,
  serveEncontros,
  type Failure,
} from "../test/encontros";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const formatMoney = (cents: number) => rawMoney(cents).replace(/\s/g, " ");

const REVERSED = { by_name: "Carlos Lima", at: "2026-09-27T13:00:00Z", reason: "Valor digitado errado." };

function settledPayable(overrides: Record<string, unknown> = {}) {
  return aPurchasePayable({
    settled_amount: 4_918_500,
    open_amount: 0,
    status: "settled",
    has_settlements: true,
    installments: [
      { number: 1, due_on: "2026-10-23", amount: 4_918_500, open: 0, settled: 4_918_500, overdue: false, status: "settled" },
    ],
    settlements: [anEncontroSettlement()],
    ...overrides,
  });
}

function renderTitle(title = settledPayable(), membership?: ReturnType<typeof restrictedTo>) {
  serveEncontros({ title: () => title });
  serveTitle(() => title);
  return renderPage(<TitlePage id={TITLE_ID} kind="payable" />, membership ? { membership } : {});
}

describe("Encontro de contas on the conta", () => {
  it("shows the selo, the part paid by encontro, the parcela line and the settlement line with the reason", async () => {
    renderTitle();
    expect(await screen.findByText(`Encontro de contas: ${formatMoney(4_918_500)}`)).toBeInTheDocument();
    expect(screen.getByText("dos quais por encontro de contas")).toBeInTheDocument();
    expect(screen.getByText(`inclui ${formatMoney(4_918_500)} por encontro`)).toBeInTheDocument();
    const link = screen.getByRole("link", { name: "“Adiantamento para a colheita”" });
    expect(link).toHaveAttribute("href", `/financeiro/contas-a-receber/${RECEIVABLE_ID}`);
    expect(screen.getByText(/Compensado com a conta a receber/)).toHaveTextContent(
      `Compensado com a conta a receber “Adiantamento para a colheita”, parcela 1 · Motivo: ${ENCONTRO_REASON}`,
    );
    expect(screen.getByText("Encontro de contas não movimenta conta bancária nem caixa.")).toBeInTheDocument();
    expect(screen.queryByText(/Compensado na troca: a conta a receber/)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Editar a baixa/ })).not.toBeInTheDocument();
    expect(document.getElementById(`encontro-${ENCONTRO_ID}`)).not.toBeNull();
  });

  it("gives the Estornar of an encontro to the owner only", async () => {
    const view = renderTitle();
    expect(
      await screen.findByRole("button", { name: /^Estornar o encontro de contas de 25\/09\/2026, R\$\s49\.185,00$/ }),
    ).toBeInTheDocument();
    view.unmount();
    renderTitle(settledPayable({ can_reverse_encontro: false }), restrictedTo("title:read", "settlement:delete", "settlement:create"));
    await screen.findByText(`Encontro de contas: ${formatMoney(4_918_500)}`);
    expect(screen.queryByRole("button", { name: /Estornar/ })).not.toBeInTheDocument();
  });

  it("lists a reversed encontro with who, when and why, and no selo", async () => {
    renderTitle(
      aPurchasePayable({
        settlements: [anEncontroSettlement({ reversed: REVERSED }, { deleted_at: "2026-09-27T13:00:00Z" })],
      }),
    );
    expect(await screen.findByText("Estornado por Carlos Lima em 27/09/2026: Valor digitado errado.")).toBeInTheDocument();
    expect(screen.getByText("Estornado")).toBeInTheDocument();
    expect(screen.queryByText(/^Encontro de contas: /)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Estornar o encontro/ })).not.toBeInTheDocument();
  });

  it("says Compensado com outra conta when the other conta is not readable", async () => {
    renderTitle(settledPayable({ settlements: [anEncontroSettlement({ counterpart: null })] }));
    expect(await screen.findByText(/Compensado com outra conta/)).toBeInTheDocument();
  });

  it("keeps a reversed plain payment out of Baixas", async () => {
    renderTitle(
      settledPayable({
        settlements: [anEncontroSettlement(), aSettlement({ id: "gone", deleted_at: "2026-09-26T10:00:00Z", account_name: "Conta antiga" })],
      }),
    );
    await screen.findByText(`Encontro de contas: ${formatMoney(4_918_500)}`);
    expect(screen.queryByText("Conta antiga")).not.toBeInTheDocument();
  });

  it("tells to reverse the encontro before removing a manual conta", async () => {
    renderTitle(settledPayable({ origin: "manual", origin_id: null }));
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    expect(await screen.findByRole("menuitem", { name: /Remover/ })).toHaveAccessibleDescription(
      "Estorne o encontro de contas antes.",
    );
  });

  it("shows the notice of an operation undone in the stock with a live encontro", async () => {
    renderTitle(settledPayable({ origin_status: "reverted" }));
    expect(
      await screen.findByText("Operação desfeita no estoque com encontro de contas ativo: confira o encontro."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver o encontro" })).toHaveAttribute("href", `#encontro-${ENCONTRO_ID}`);
    expect(screen.queryByText(/Estorne as baixas dela/)).not.toBeInTheDocument();
  });
});

describe("Estornar o encontro de contas", () => {
  async function openReverse() {
    await userEvent.click(
      await screen.findByRole("button", { name: /^Estornar o encontro de contas de 25\/09\/2026, R\$\s49\.185,00$/ }),
    );
    return screen.findByRole("dialog", { name: "Estornar o encontro de contas?" });
  }

  it("names both contas, asks a reason of 10 characters and reverses with the acting conta and its version", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const served = serveEncontros({ title: () => settledPayable() });
    serveTitle(() => settledPayable());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openReverse();
    expect(dialog).toHaveTextContent("Compra de milho em 23/09/2026 × Adiantamento para a colheita");
    expect(dialog).toHaveTextContent(
      `As baixas das duas contas serão estornadas. As duas contas voltam a ficar em aberto em ${formatMoney(4_918_500)}.`,
    );
    const field = within(dialog).getByRole("textbox", { name: "Motivo do estorno" });
    expect(field).toHaveFocus();
    await userEvent.type(field, "Errado");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(await within(dialog).findByText("Escreva o motivo do estorno (pelo menos 10 caracteres).")).toBeInTheDocument();
    expect(served.reverses).toHaveLength(0);
    await userEvent.type(field, " o valor digitado");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() =>
      expect(success).toHaveBeenCalledWith("Encontro de contas estornado. As duas contas voltaram a ficar em aberto."),
    );
    expect(served.reverses).toEqual([
      { id: ENCONTRO_ID, body: { reason: "Errado o valor digitado", title_id: TITLE_ID, version: 3 } },
    ]);
  });

  it("warns that the reason is not kept when the partner was purged", async () => {
    renderTitle(settledPayable({ settlements: [anEncontroSettlement({ partner_purged: true })] }));
    const dialog = await openReverse();
    expect(dialog).toHaveTextContent("O parceiro pediu a exclusão dos dados.");
  });

  it.each<[string, Failure, string]>([
    [
      "a closed month",
      { status: 422, code: "period_closed", message: "O mês de setembro de 2026 está fechado." },
      "O encontro é de 09/2026. Um dono precisa reabrir o mês antes de estornar.",
    ],
    ["a conflict", { status: 409, code: "conflict", message: "x" }, "Esta conta mudou desde que você abriu. Atualize e tente de novo."],
    ["a 403", { status: 403, code: "forbidden", message: "x" }, "Só o dono da companhia pode estornar o encontro de contas."],
  ])("shows %s in an alert", async (_name, failure, text) => {
    serveEncontros({ title: () => settledPayable(), reverse: failure });
    serveTitle(() => settledPayable());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openReverse();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Lançado com o valor errado");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(text);
  });

  it("moves the focus to the closed-month alert, which names the month of the agreement", async () => {
    serveEncontros({
      title: () => settledPayable(),
      reverse: { status: 422, code: "period_closed", message: "O mês de setembro de 2026 está fechado." },
    });
    serveTitle(() => settledPayable());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openReverse();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Lançado com o valor errado");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("O mês de setembro de 2026 está fechado.");
    expect(alert).toHaveTextContent("O encontro é de 09/2026.");
    await waitFor(() => expect(alert).toHaveFocus());
  });

  it("puts a 422 on the reason under the field and keeps the dialog open", async () => {
    serveEncontros({
      title: () => settledPayable(),
      reverse: {
        status: 422,
        code: "invalid",
        field: "reason",
        message: "Escreva o motivo do estorno (pelo menos 10 caracteres).",
      },
    });
    serveTitle(() => settledPayable());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openReverse();
    const field = within(dialog).getByRole("textbox", { name: "Motivo do estorno" });
    await userEvent.type(field, "Lançado com o valor errado");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(await within(dialog).findByText("Escreva o motivo do estorno (pelo menos 10 caracteres).")).toBeInTheDocument();
    expect(field).toHaveFocus();
    expect(screen.getByRole("dialog", { name: "Estornar o encontro de contas?" })).toBeInTheDocument();
  });

  it("closes the dialog on a 403 only through Fechar, after saying who may reverse", async () => {
    serveEncontros({ title: () => settledPayable(), reverse: { status: 403, code: "forbidden", message: "x" } });
    serveTitle(() => settledPayable());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openReverse();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Lançado com o valor errado");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Só o dono da companhia pode estornar o encontro de contas.",
    );
    expect(within(dialog).queryByRole("button", { name: "Estornar" })).not.toBeInTheDocument();
    expect(within(dialog).getAllByRole("button", { name: "Fechar" }).length).toBeGreaterThan(0);
  });

  it("closes with a toast when the encontro was already reversed", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveEncontros({ title: () => settledPayable(), reverse: { status: 404, code: "not_found", message: "x" } });
    serveTitle(() => settledPayable());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openReverse();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Lançado com o valor errado");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Este encontro de contas já foi estornado."));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });
});
