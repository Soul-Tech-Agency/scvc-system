import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { formatMoney as rawMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { restrictedTo } from "@/test/render";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";

import { TITLE_ID } from "../test/factories";
import { renderPage, serveTitle, serveTitles } from "../test/helpers";
import {
  ENCONTRO_REASON,
  OTHER_RECEIVABLE_ID,
  PAYABLE_SETTLEMENT_ID,
  RECEIVABLE_ID,
  RECEIVABLE_SETTLEMENT_ID,
  aCandidate,
  aPurchasePayable,
  serveEncontros,
  type Failure,
} from "../test/encontros";
import { TitlePage } from "./title-page";
import { TitlesPage } from "./titles-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

beforeEach(() => {
  vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
});

const formatMoney = (cents: number) => rawMoney(cents).replace(/\s/g, " ");

const WRITER = restrictedTo("title:read", "settlement:create", "settlement:read");

async function openDialog() {
  await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: "Encontro de contas" }));
  return screen.findByRole("dialog", { name: "Encontro de contas com João Pereira" });
}

async function fill(dialog: HTMLElement, { date = "25/09/2026", reason = ENCONTRO_REASON } = {}) {
  await userEvent.type(within(dialog).getByRole("textbox", { name: "Data do acordo" }), date);
  await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), reason);
}

async function toReview(dialog: HTMLElement) {
  await fill(dialog);
  await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
  return within(dialog).findByRole("heading", { name: "Confira antes de registrar" });
}

function renderTitle(membership = WRITER) {
  serveTitle(() => aPurchasePayable());
  return renderPage(<TitlePage id={TITLE_ID} kind="payable" />, { membership });
}

describe("Encontro de contas: who sees it", () => {
  it("is in Mais ações for a member with settlement:create", async () => {
    serveEncontros();
    renderTitle();
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    expect(await screen.findByRole("menuitem", { name: "Encontro de contas" })).toBeInTheDocument();
  });

  it("is not drawn without settlement:create, nor when can_encontro is false", async () => {
    serveEncontros();
    serveTitle(() => aPurchasePayable());
    const view = renderPage(<TitlePage id={TITLE_ID} kind="payable" />, {
      membership: restrictedTo("title:read", "title:delete"),
    });
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await screen.findByRole("menuitem", { name: /^Remover/ });
    expect(screen.queryByRole("menuitem", { name: "Encontro de contas" })).not.toBeInTheDocument();
    view.unmount();
    serveTitle(() => aPurchasePayable({ can_encontro: false }));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await screen.findByRole("menu");
    expect(screen.queryByRole("menuitem", { name: "Encontro de contas" })).not.toBeInTheDocument();
  });

  it("is in the row menu of the list, named by the conta", async () => {
    serveEncontros();
    serveTitle(() => aPurchasePayable());
    serveTitles(() => [aPurchasePayable()]);
    renderPage(<TitlesPage kind="payable" />, { membership: WRITER });
    const [menu] = await screen.findAllByRole("button", { name: "Ações da conta Compra de milho em 23/09/2026" });
    await userEvent.click(menu as HTMLElement);
    await userEvent.click(
      await screen.findByRole("menuitem", { name: "Encontro de contas da conta Compra de milho em 23/09/2026" }),
    );
    expect(await screen.findByRole("dialog", { name: "Encontro de contas com João Pereira" })).toBeInTheDocument();
  });
});

describe("Encontro de contas: step 1", () => {
  it("chooses the only candidate, prefills the smaller open amount, never the date, and shows the earliest date", async () => {
    serveEncontros();
    renderTitle();
    const dialog = await openDialog();
    const radio = await within(dialog).findByRole("radio", { name: /Adiantamento para a colheita/ });
    expect(radio).toBeChecked();
    expect(within(dialog).getByRole("textbox", { name: "Valor" })).toHaveValue("49.185,00");
    expect(within(dialog).getByRole("textbox", { name: "Data do acordo" })).toHaveValue("");
    expect(within(dialog).getByText(`Até ${formatMoney(4_918_500)}, o menor valor em aberto das duas contas.`)).toBeInTheDocument();
    expect(within(dialog).getByText("A data pode ser a partir de 23/09/2026, a emissão da conta mais nova.")).toBeInTheDocument();
  });

  it("asks to choose when there are several candidates and keeps the fields locked until then", async () => {
    serveEncontros({
      candidates: [aCandidate(), aCandidate({ title_id: OTHER_RECEIVABLE_ID, description: "Adubo de setembro", open_amount: 800_000 })],
    });
    renderTitle();
    const dialog = await openDialog();
    await within(dialog).findByRole("radio", { name: /Adubo de setembro/ });
    expect(within(dialog).getByRole("textbox", { name: "Valor" })).toBeDisabled();
    expect(within(dialog).queryByText(/A data pode ser a partir de/)).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("radio", { name: /Adubo de setembro/ }));
    expect(within(dialog).getByRole("textbox", { name: "Valor" })).toHaveValue("8.000,00");
  });

  it("validates the date, the floor, the reason and the amount on Conferir", async () => {
    serveEncontros();
    renderTitle();
    const dialog = await openDialog();
    await within(dialog).findByRole("radio", { name: /Adiantamento/ });
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByText("Informe a data do acordo.")).toBeInTheDocument();
    expect(within(dialog).getByText("Informe o motivo do encontro de contas.")).toBeInTheDocument();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Data do acordo" }), "22/09/2026");
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByText("A data do acordo não pode ser antes da emissão das contas.")).toBeInTheDocument();
    const amount = within(dialog).getByRole("textbox", { name: "Valor" });
    await userEvent.clear(amount);
    await userEvent.type(amount, "60.000,00");
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByText("O valor passa do que está em aberto em uma das contas.")).toBeInTheDocument();
  });

  it("refuses a future date", async () => {
    serveEncontros();
    renderTitle();
    const dialog = await openDialog();
    await within(dialog).findByRole("radio", { name: /Adiantamento/ });
    await fill(dialog, { date: "01/01/2099" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByText("A data do acordo não pode ser depois de hoje.")).toBeInTheDocument();
  });

  it("shows a candidate that needs an owner as disabled, with the reason, to a member who is not an owner", async () => {
    serveEncontros({ candidates: [aCandidate({ requires_owner: true, owner_reason: "own" })] });
    renderTitle();
    const dialog = await openDialog();
    const radio = await within(dialog).findByRole("radio", { name: /Adiantamento/ });
    expect(radio).toBeDisabled();
    expect(radio).toHaveAccessibleDescription(
      expect.stringContaining("Você criou esta conta a pagar depois da dívida do parceiro."),
    );
  });

  it("lets the owner choose a candidate that needs an owner, with no reason line", async () => {
    serveEncontros({ candidates: [aCandidate({ requires_owner: true, owner_reason: "unknown" })] });
    serveTitle(() => aPurchasePayable());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openDialog();
    expect(await within(dialog).findByRole("radio", { name: /Adiantamento/ })).toBeEnabled();
    expect(within(dialog).queryByText(/Não se sabe quem lançou/)).not.toBeInTheDocument();
  });

  it("shows the empty state when the partner has nothing open of the other kind", async () => {
    serveEncontros({ candidates: [] });
    renderTitle();
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Encontro de contas" }));
    const dialog = await screen.findByRole("dialog");
    expect(await within(dialog).findByText("Nenhuma conta para o encontro")).toBeInTheDocument();
    expect(
      within(dialog).getByText("João Pereira precisa ter uma conta a receber em aberto para um encontro com esta conta a pagar."),
    ).toBeInTheDocument();
    expect(within(dialog).getAllByRole("button", { name: "Fechar" }).length).toBeGreaterThan(0);
  });

  it("shows the sócio refusal of the candidates with its text", async () => {
    serveEncontros({
      candidates: {
        status: 422,
        code: "encontro_shareholder",
        message: "Encontro de contas de sócio é feito na conta corrente do sócio.",
      },
    });
    renderTitle();
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Encontro de contas" }));
    expect(
      await screen.findByText("Encontro de contas de sócio é feito na conta corrente do sócio."),
    ).toBeInTheDocument();
  });
});

describe("Encontro de contas: step 2 and the save", () => {
  it("shows what stays open on each side and records the encontro with both sides and their versions", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const served = serveEncontros();
    renderTitle();
    const dialog = await openDialog();
    await within(dialog).findByRole("radio", { name: /Adiantamento/ });
    await toReview(dialog);
    expect(within(dialog).getByText(`${formatMoney(0)} (a conta fica paga)`)).toBeInTheDocument();
    expect(within(dialog).getByText(formatMoney(1_081_500))).toBeInTheDocument();
    expect(within(dialog).getByText("Sem arquivo")).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        `As duas contas serão baixadas em ${formatMoney(4_918_500)}, sem movimentar conta bancária ou caixa. Só um dono pode estornar, com um motivo.`,
      ),
    ).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Voltar" })).toHaveFocus();
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Encontro de contas registrado."));
    expect(served.registers).toEqual([
      {
        purpose: "encontro",
        payable: { title_id: TITLE_ID, installment_number: 1, version: 3 },
        receivable: { title_id: RECEIVABLE_ID, installment_number: 1, version: 5 },
        amount: 4_918_500,
        settled_on: "2026-09-25",
        reason: ENCONTRO_REASON,
      },
    ]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(served.documents).toBe(0);
  });

  it("sends the agreement as a contrato linked to both settlements", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const served = serveEncontros();
    renderTitle();
    const dialog = await openDialog();
    await within(dialog).findByRole("radio", { name: /Adiantamento/ });
    await userEvent.upload(
      dialog.querySelector("input[type=file]") as HTMLInputElement,
      new File(["%PDF-1.4"], "acordo-assinado.pdf", { type: "application/pdf" }),
    );
    await toReview(dialog);
    expect(within(dialog).getAllByText(/acordo-assinado\.pdf/).length).toBeGreaterThan(0);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Encontro de contas registrado e acordo anexado."));
    expect(served.documents).toBe(1);
    const body = served.documentBodies[0] ?? "";
    expect(body).toContain("contrato");
    expect(body).toContain(PAYABLE_SETTLEMENT_ID);
    expect(body).toContain(RECEIVABLE_SETTLEMENT_ID);
  });

  it("keeps the encontro when the agreement fails and offers to try again", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    const served = serveEncontros({ documents: { status: 422, code: "invalid", message: "Arquivo inválido." } });
    renderTitle();
    const dialog = await openDialog();
    await within(dialog).findByRole("radio", { name: /Adiantamento/ });
    await userEvent.upload(
      dialog.querySelector("input[type=file]") as HTMLInputElement,
      new File(["%PDF-1.4"], "acordo.pdf", { type: "application/pdf" }),
    );
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "O encontro de contas foi registrado, mas o acordo não foi enviado. Tente de novo ou conclua.",
    );
    expect(within(dialog).getByRole("button", { name: "Tentar de novo" })).toHaveFocus();
    expect(served.registers).toHaveLength(1);
    await userEvent.click(within(dialog).getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(served.documents).toBe(2));
    expect(served.registers).toHaveLength(1);
  });

  it.each<[string, Failure, string]>([
    [
      "a field error",
      { status: 422, code: "invalid", field: "settled_on", message: "A data do acordo não pode ser antes da emissão das contas." },
      "A data do acordo não pode ser antes da emissão das contas.",
    ],
    [
      "the side that is exceeded",
      { status: 422, code: "settlement_exceeds_installment", field: "receivable", message: "O valor passa do que falta pagar desta parcela." },
      "O valor passa do que falta pagar desta parcela da conta a receber.",
    ],
  ])("goes back to step 1 with %s under its field", async (_name, failure, text) => {
    serveEncontros({ register: [failure] });
    renderTitle();
    const dialog = await openDialog();
    await within(dialog).findByRole("radio", { name: /Adiantamento/ });
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    expect(await within(dialog).findByText(text)).toBeInTheDocument();
    expect(within(dialog).queryByRole("heading", { name: "Confira antes de registrar" })).not.toBeInTheDocument();
  });

  it.each<[string, Failure, string]>([
    [
      "the owner rule",
      {
        status: 403,
        code: "forbidden",
        message: "Você criou esta conta a pagar depois da dívida do parceiro. Este encontro de contas precisa ser feito por um dono da companhia.",
      },
      "Você criou esta conta a pagar depois da dívida do parceiro. Este encontro de contas precisa ser feito por um dono da companhia.",
    ],
    ["a lost permission", { status: 403, code: "forbidden", message: "Sem permissão." }, "Você não tem permissão para fazer um encontro de contas."],
    [
      "a stale screen",
      { status: 422, code: "encontro_partner_mismatch", message: "As duas contas precisam ser do mesmo parceiro." },
      "As duas contas precisam ser do mesmo parceiro.",
    ],
    [
      "a purged partner",
      { status: 422, code: "encontro_partner_purged", message: "x" },
      "Os dados deste parceiro foram excluídos a pedido do titular; não é possível fazer um encontro de contas com ele.",
    ],
  ])("shows %s in an alert with Fechar", async (_name, failure, text) => {
    serveEncontros({ register: [failure] });
    renderTitle();
    const dialog = await openDialog();
    await within(dialog).findByRole("radio", { name: /Adiantamento/ });
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(text);
    expect(within(dialog).getAllByRole("button", { name: "Fechar" }).length).toBeGreaterThan(0);
  });

  it("offers Atualizar on a conflict and keeps what was typed", async () => {
    serveEncontros({ register: [{ status: 409, code: "conflict", message: "Conflito." }] });
    renderTitle();
    const dialog = await openDialog();
    await within(dialog).findByRole("radio", { name: /Adiantamento/ });
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Uma das contas mudou desde que você abriu. Atualize e tente de novo.",
    );
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveValue(ENCONTRO_REASON);
  });

  it("goes back to step 1 with an error on the candidates when Atualizar no longer finds the chosen conta", async () => {
    serveEncontros({ register: [{ status: 409, code: "conflict", message: "Conflito." }] });
    renderTitle();
    const dialog = await openDialog();
    await within(dialog).findByRole("radio", { name: /Adiantamento/ });
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    await within(dialog).findByRole("alert");
    const served = serveEncontros({
      candidates: [aCandidate({ title_id: OTHER_RECEIVABLE_ID, description: "Adubo de setembro" })],
    });
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    expect(await within(dialog).findByText("Escolha a conta.")).toBeInTheDocument();
    expect(within(dialog).queryByRole("heading", { name: "Confira antes de registrar" })).not.toBeInTheDocument();
    expect(within(dialog).getByRole("radio", { name: /Adubo de setembro/ })).not.toBeChecked();
    expect(served.registers).toHaveLength(0);
  });

  it("closes with a toast when a conta no longer exists", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveEncontros({ register: [{ status: 404, code: "not_found", message: "Não encontrado." }] });
    renderTitle();
    const dialog = await openDialog();
    await within(dialog).findByRole("radio", { name: /Adiantamento/ });
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar encontro" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Uma das contas não existe mais."));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });
});

