import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { delay } from "msw";

import { notify } from "@/lib/notify";
import { server } from "@/test/msw/server";
import { http } from "@/test/msw/http";
import { todayInBrasilia } from "@/lib/period";
import { ALREADY_SAVED, LOST, REUSED, hold, serveRegister } from "@/test/register-retries";
import { restrictedTo } from "@/test/render";

import { TITLE_ID, aTitle } from "../test/factories";
import { renderPage, serveTitle, serveTitles } from "../test/helpers";
import { REASON, aPreview, serveNotCharged, type Failure } from "../test/not-charged";
import { TitlePage } from "./title-page";
import { TitlesPage } from "./titles-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type TitleData = ReturnType<typeof aTitle>;

function receivable(overrides: Partial<TitleData> = {}): TitleData {
  return aTitle({
    kind: "receivable",
    description: "Manutenção L200",
    partner_name: "Parceiro A",
    amount: 124_000,
    open_amount: 124_000,
    ...overrides,
  });
}

async function openDialog(item = "Não cobrar") {
  await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: item }));
  return screen.findByRole("dialog");
}

async function fill(dialog: HTMLElement, reason = REASON) {
  await userEvent.click(within(dialog).getByRole("button", { name: "Hoje" }));
  await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), reason);
}

async function toReview(dialog: HTMLElement) {
  await fill(dialog);
  await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
  await within(dialog).findByRole("heading", { name: "Confira antes de confirmar" });
}

describe("Não cobrar: who sees it", () => {
  it("is not drawn for a member who is not the owner", async () => {
    serveTitle(() => receivable());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />, {
      membership: restrictedTo("title:read", "title:delete"),
    });
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    expect(await screen.findByRole("menuitem", { name: "Remover" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Não cobrar" })).not.toBeInTheDocument();
  });

  it.each([
    ["a payroll conta", { origin: "employee_payment" }],
    ["a monthly withholding", { origin: "monthly_withholding" }],
    ["an undone operation", { origin: "sale", origin_status: "reverted" }],
    ["a conta with nothing open", { open_amount: 0, status: "settled" }],
  ])("is not drawn on %s", async (_name, overrides) => {
    serveTitle(() => receivable(overrides as Partial<TitleData>));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await screen.findByRole("menu");
    expect(screen.queryByRole("menuitem", { name: "Não cobrar" })).not.toBeInTheDocument();
  });
});

describe("Não cobrar: the two steps", () => {
  it("prefills the open amount, previews the API's figures and confirms with the token", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveTitle(() => receivable());
    const served = serveNotCharged({ title: () => receivable() });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);

    const dialog = await openDialog();
    expect(within(dialog).getByRole("heading", { name: "Não cobrar esta conta" })).toBeInTheDocument();
    expect(within(dialog).getByText("Manutenção L200 · Parceiro A · em aberto R$ 1.240,00")).toBeInTheDocument();
    const amount = within(dialog).getByRole("textbox", { name: "Valor que não será cobrado" });
    expect(amount).toHaveValue("1.240,00");
    expect(amount).toHaveFocus();
    expect(within(dialog).getByRole("textbox", { name: "Data" })).toHaveValue("");
    expect(within(dialog).getByText("0/200")).toBeInTheDocument();

    await toReview(dialog);
    expect(served.previews).toEqual([
      { amount: 124_000, settled_on: todayInBrasilia(), reason: REASON, version: 3 },
    ]);
    expect(within(dialog).getByText("Passo 2 de 2")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Voltar" })).toHaveFocus();
    expect(within(dialog).getByText("R$ 0,00 (a conta fica fechada)")).toBeInTheDocument();
    expect(within(dialog).getByText("Parcela 1 · vence 30/11/2026 · fecha R$ 1.240,00")).toBeInTheDocument();
    expect(within(dialog).getByText("Manutenção L200 · Parceiro A · 02/11/2026")).toBeInTheDocument();
    expect(
      within(dialog).getByText("Nenhuma conta do banco é mexida. Só um dono pode estornar, com um motivo."),
    ).toBeInTheDocument();

    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(served.registers).toEqual([
      { amount: 124_000, settled_on: todayInBrasilia(), reason: REASON, version: 3, preview_token: "v1.token" },
    ]);
    expect(success).toHaveBeenCalledWith("Não cobrado registrado.");
  });

  it("goes back to step 1 keeping what was typed", async () => {
    serveTitle(() => receivable());
    serveNotCharged({ title: () => receivable() });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveValue(REASON);
    expect(within(dialog).getByRole("textbox", { name: "Valor que não será cobrado" })).toHaveFocus();
  });

  it("validates before asking the preview", async () => {
    serveTitle(() => receivable());
    const served = serveNotCharged({ title: () => receivable() });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    const amount = within(dialog).getByRole("textbox", { name: "Valor que não será cobrado" });
    await userEvent.clear(amount);
    await userEvent.type(amount, "150000");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "curto");
    await userEvent.tab();
    expect(within(dialog).getByText("Faltam 5 caracteres.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByText("O valor passa do que está em aberto.")).toBeInTheDocument();
    expect(within(dialog).getByText("Informe a data.")).toBeInTheDocument();
    expect(
      within(dialog).getByText("Escreva o motivo para Não cobrar (pelo menos 10 caracteres)."),
    ).toBeInTheDocument();
    expect(served.previews).toEqual([]);

    await userEvent.click(within(dialog).getByRole("button", { name: "Tudo" }));
    expect(amount).toHaveValue("1.240,00");
  });

  it("keeps the reason in one paragraph", async () => {
    serveTitle(() => receivable());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    const reason = within(dialog).getByRole("textbox", { name: "Motivo" });
    await userEvent.type(reason, "linha um{Enter}linha dois");
    expect(reason).toHaveValue("linha umlinha dois");
  });

  it("keeps Confirmar disabled when the preview has no token", async () => {
    serveTitle(() => receivable());
    const served = serveNotCharged({ title: () => receivable(), previews: [aPreview({ preview_token: null })] });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);
    expect(within(dialog).getByText("Para Não cobrar, confirme na tela da conta.")).toBeInTheDocument();
    const confirm = within(dialog).getByRole("button", { name: "Confirmar" });
    expect(confirm).toBeDisabled();
    await userEvent.click(confirm);
    expect(served.registers).toEqual([]);
  });

  it("uses the payable words, toast and 403 text", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveTitle(() => aTitle());
    serveNotCharged({ title: () => aTitle(), previews: [aPreview({ purpose: "creditor_forgave" })] });
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openDialog("Dívida perdoada pelo credor");
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(success).toHaveBeenCalledWith("Dívida perdoada pelo credor registrada.");
  });

  it("shows the payable 403 text", async () => {
    serveTitle(() => aTitle());
    serveNotCharged({ title: () => aTitle(), previews: [{ status: 403, code: "forbidden", message: "x" }] });
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openDialog("Dívida perdoada pelo credor");
    await fill(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Só o dono da companhia pode registrar dívida perdoada pelo credor.",
    );
  });

  it("counts characters in the counter", async () => {
    serveTitle(() => receivable());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "👍👍👍");
    expect(within(dialog).getByText("3/200")).toBeInTheDocument();
  });

  it("uses the payable words", async () => {
    serveTitle(() => aTitle());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openDialog("Dívida perdoada pelo credor");
    expect(within(dialog).getByRole("heading", { name: "Dívida perdoada pelo credor" })).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Valor perdoado" })).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "A conta fica fechada neste valor, sem pagamento. A despesa, a categoria e o custo do plantio não mudam.",
      ),
    ).toBeInTheDocument();
  });
});

describe("Não cobrar: API errors", () => {
  it("puts a 422 invalid under its field, back in step 1", async () => {
    serveTitle(() => receivable());
    serveNotCharged({
      title: () => receivable(),
      previews: [{ status: 422, code: "invalid", field: "settled_on", message: "A data é antes da conta." }],
    });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await fill(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByText("A data é antes da conta.")).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "Data" })).toHaveFocus());
  });

  it("maps settlement_exceeds_installment to the amount", async () => {
    serveTitle(() => receivable());
    serveNotCharged({
      title: () => receivable(),
      previews: [{ status: 422, code: "settlement_exceeds_installment", message: "O valor passa do que falta." }],
    });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await fill(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByText("O valor passa do que está em aberto.")).toBeInTheDocument();
  });

  it.each<[string, Failure, string]>([
    [
      "a commission",
      {
        status: 422,
        code: "not_charged_commission_pending",
        message: "Esta conta tem comissão de corretor e, por enquanto, não pode deixar de ser cobrada.",
      },
      "Esta conta tem comissão de corretor e, por enquanto, não pode deixar de ser cobrada.",
    ],
    [
      "an inter-company conta",
      { status: 422, code: "offset_title_intercompany", message: "x" },
      "Contas de acerto entre companhias só deixam de ser cobradas pelas duas companhias juntas.",
    ],
    [
      "a member who is not the owner",
      { status: 403, code: "forbidden", message: "Sem permissão." },
      "Só o dono da companhia pode Não cobrar.",
    ],
  ])("shows an alert with only Fechar for %s", async (_name, failure, text) => {
    serveTitle(() => receivable());
    serveNotCharged({ title: () => receivable(), previews: [failure] });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await fill(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(text);
    expect(within(dialog).queryByRole("button", { name: "Conferir" })).not.toBeInTheDocument();
    const close = within(dialog).getByText("Fechar", { selector: "button" });
    await waitFor(() => expect(close).toHaveFocus());
    await userEvent.click(close);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("keeps the names of the categories in sight when both are taken by expenses", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const message =
      "Já existem categorias de despesa com os nomes “Devolução de comissão” e “Devolução de comissão (a receber)”. Mude o nome de uma delas e tente de novo.";
    serveTitle(() => receivable());
    serveNotCharged({ title: () => receivable(), register: { status: 409, code: "category_name_in_use", message } });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
    expect(error).not.toHaveBeenCalled();
    expect(within(dialog).queryByRole("button", { name: "Confirmar" })).not.toBeInTheDocument();
    const close = within(dialog).getByText("Fechar", { selector: "button" });
    await waitFor(() => expect(close).toHaveFocus());
    await userEvent.click(close);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("offers Atualizar on a 409 conflict", async () => {
    serveTitle(() => receivable());
    serveNotCharged({ title: () => receivable(), previews: [{ status: 409, code: "conflict", message: "x" }] });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await fill(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Esta conta mudou desde que você abriu. Atualize e tente de novo.",
    );
    const refresh = within(dialog).getByRole("button", { name: "Atualizar" });
    await waitFor(() => expect(refresh).toHaveFocus());
    await userEvent.click(refresh);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("asks the preview again on preview_stale and shows the new figures", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveTitle(() => receivable());
    const served = serveNotCharged({
      title: () => receivable(),
      previews: [aPreview(), aPreview({ open_after: 10_000, preview_token: "v1.new" })],
      register: { status: 409, code: "preview_stale", message: "x" },
    });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "A conta mudou depois da prévia. Confira de novo antes de confirmar.",
    );
    const recheck = within(dialog).getByRole("button", { name: "Conferir de novo" });
    await waitFor(() => expect(recheck).toHaveFocus());
    await userEvent.click(recheck);
    expect(await within(dialog).findByText("R$ 100,00")).toBeInTheDocument();
    expect(within(dialog).queryByRole("alert")).not.toBeInTheDocument();
    expect(served.previews).toHaveLength(2);
  });

  it("closes with a toast on a 404", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveTitle(() => receivable());
    serveNotCharged({ title: () => receivable(), previews: [{ status: 404, code: "not_found", message: "x" }] });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await fill(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(error).toHaveBeenCalledWith("Esta conta não existe mais.");
  });

  it("keeps the dialog open on a network failure", async () => {
    serveTitle(() => receivable());
    serveNotCharged({ title: () => receivable(), previews: ["network"] });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await fill(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
    expect(within(dialog).getByRole("button", { name: "Conferir" })).toBeEnabled();
  });
});

describe("Não cobrar from the list", () => {
  it("opens the same dialog on the row's conta, read again", async () => {
    serveTitles(() => [receivable()]);
    const read = serveTitle(() => receivable());
    renderPage(<TitlesPage kind="receivable" />);
    const menus = await screen.findAllByRole("button", { name: "Ações da conta Manutenção L200" });
    await userEvent.click(menus[0] as HTMLElement);
    await userEvent.click(await screen.findByRole("menuitem", { name: "Não cobrar a conta Manutenção L200" }));
    const dialog = await screen.findByRole("dialog");
    expect(await within(dialog).findByRole("textbox", { name: "Valor que não será cobrado" })).toHaveValue("1.240,00");
    expect(read.queries.length).toBeGreaterThan(0);
  });

  it("names the payable row item with the conta", async () => {
    serveTitles(() => [aTitle()]);
    serveTitle(() => aTitle());
    renderPage(<TitlesPage kind="payable" />);
    const menus = await screen.findAllByRole("button", { name: "Ações da conta Energia de setembro" });
    await userEvent.click(menus[0] as HTMLElement);
    expect(
      await screen.findByRole("menuitem", { name: "Dívida perdoada pelo credor na conta Energia de setembro" }),
    ).toBeInTheDocument();
  });

  it("focuses the amount when the conta arrives after the dialog opened", async () => {
    serveTitles(() => [receivable()]);
    server.use(
      http.get("/titles/{id}", async ({ response }) => {
        await delay(300);
        return response(200).json({ data: receivable() });
      }),
    );
    renderPage(<TitlesPage kind="receivable" />);
    const menus = await screen.findAllByRole("button", { name: "Ações da conta Manutenção L200" });
    await userEvent.click(menus[0] as HTMLElement);
    await userEvent.click(await screen.findByRole("menuitem", { name: "Não cobrar a conta Manutenção L200" }));
    const dialog = await screen.findByRole("dialog");
    const amount = await within(dialog).findByRole("textbox", { name: "Valor que não será cobrado" });
    await waitFor(() => expect(amount).toHaveFocus());
  });
});

describe("Não cobrar: retries", () => {
  let readsAfterSaving = 0;

  function serve(previews: Parameters<typeof serveNotCharged>[0]["previews"], after: Partial<TitleData>) {
    const world = { register: null as ReturnType<typeof serveRegister> | null };
    readsAfterSaving = 0;
    const title = () => {
      if (!world.register?.saved.size) return receivable();
      readsAfterSaving += 1;
      return receivable({ version: 4, ...after });
    };
    serveTitle(title);
    serveNotCharged({ title, previews });
    world.register = serveRegister("/titles/{id}/not-charged", { data: receivable() });
    return world.register;
  }

  const WHOLE = { open_amount: 0, status: "settled", can_not_charge: false } as Partial<TitleData>;
  const PART = { open_amount: 100_000 } as Partial<TitleData>;
  const CONFLICT: Failure = { status: 409, code: "conflict", message: "x" };

  async function loseTheAnswer(register: ReturnType<typeof serveRegister>, dialog: HTMLElement) {
    register.answers = false;
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(LOST);
    expect(within(dialog).getByRole("button", { name: "Confirmar" })).toHaveFocus();
    register.answers = true;
  }

  it("sends the same register again after a lost answer and says it was saved", async () => {
    const info = vi.spyOn(notify, "info").mockImplementation(() => 1);
    const register = serve([aPreview()], WHOLE);
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);
    await loseTheAnswer(register, dialog);

    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(info).toHaveBeenCalledWith(ALREADY_SAVED);
    expect(register.sent).toHaveLength(2);
    expect(register.sent[1]).toEqual(register.sent[0]);
    expect(register.saved.size).toBe(1);
  });

  it("keeps the open amount of when it was opened while the answer is unknown", async () => {
    const register = serve([aPreview()], WHOLE);
    const { queryClient } = renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);
    await loseTheAnswer(register, dialog);
    await waitFor(() => expect(readsAfterSaving).toBeGreaterThan(0));
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));

    expect(within(dialog).getByText(/Parceiro A · em aberto R\$\s1\.240,00$/)).toBeInTheDocument();
  });

  it("tells the person their own register was saved when the new preview says the conta changed", async () => {
    const info = vi.spyOn(notify, "info").mockImplementation(() => 1);
    const register = serve([aPreview(), CONFLICT], PART);
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);
    await loseTheAnswer(register, dialog);

    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(info).toHaveBeenCalledWith(ALREADY_SAVED);
    expect(register.saved.size).toBe(1);
  });

  it("does not register a second one when the dialog is opened again, until the person asks", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    const register = serve([aPreview(), aPreview({ preview_token: "v1.second" })], PART);
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    let dialog = await openDialog();
    await toReview(dialog);
    await loseTheAnswer(register, dialog);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    dialog = await openDialog();
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(REUSED);
    expect(within(dialog).getByRole("button", { name: "Voltar" })).toHaveFocus();
    expect(within(dialog).getByRole("button", { name: "Confirmar" })).toBeDisabled();
    expect(register.saved.size).toBe(1);

    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar outro" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(register.saved.size).toBe(2);
    expect(register.sent[2].key).not.toBe(register.sent[0].key);
  });

  async function goBackAndCheck(dialog: HTMLElement) {
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
  }

  it("keeps Conferir off while the unanswered register is sent again, and offers to send it when lost again", async () => {
    const info = vi.spyOn(notify, "info").mockImplementation(() => 1);
    const register = serve([aPreview(), CONFLICT], WHOLE);
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);
    await loseTheAnswer(register, dialog);

    const release = hold(register);
    register.answers = false;
    await goBackAndCheck(dialog);
    await waitFor(() => expect(register.sent).toHaveLength(2));
    expect(within(dialog).getByRole("button", { name: "Conferindo…" })).toBeDisabled();
    release();

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(LOST);
    const resend = within(dialog).getByRole("button", { name: "Enviar de novo" });
    await waitFor(() => expect(resend).toHaveFocus());
    expect(within(dialog).getByRole("button", { name: "Conferir" })).toBeEnabled();

    register.answers = true;
    await userEvent.click(resend);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(info).toHaveBeenCalledWith(ALREADY_SAVED);
    expect(register.sent).toHaveLength(3);
    expect(register.sent[2]).toEqual(register.sent[0]);
    expect(register.saved.size).toBe(1);
  });

  it("sends the latest unanswered register again, not the first", async () => {
    const register = serve([aPreview(), aPreview({ preview_token: "v1.second" }), CONFLICT], PART);
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);
    await loseTheAnswer(register, dialog);
    await goBackAndCheck(dialog);
    await within(dialog).findByRole("heading", { name: "Confira antes de confirmar" });
    await loseTheAnswer(register, dialog);
    await goBackAndCheck(dialog);

    await waitFor(() => expect(register.sent).toHaveLength(3));
    expect(register.sent[1].body.preview_token).toBe("v1.second");
    expect(register.sent[2]).toEqual(register.sent[1]);
  });

  it("checks what is on the screen when another is asked for on the first step", async () => {
    const register = serve([aPreview(), CONFLICT, aPreview({ preview_token: "v1.third" })], PART);
    const read: unknown[] = [];
    server.events.on("request:start", ({ request }) => {
      if (request.url.endsWith("/not-charged/preview")) void request.clone().json().then((body) => read.push(body));
    });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);
    await loseTheAnswer(register, dialog);
    register.removed = true;
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    const amount = within(dialog).getByRole("textbox", { name: "Valor que não será cobrado" });
    await userEvent.clear(amount);
    await userEvent.type(amount, "10000");
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    const another = await within(dialog).findByRole("button", { name: "Registrar outro" });
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Cancelar" })).toHaveFocus());

    await userEvent.click(another);

    await within(dialog).findByRole("heading", { name: "Confira antes de confirmar" });
    expect(register.sent).toHaveLength(2);
    expect(read).toHaveLength(3);
    expect(read[2]).toMatchObject({ amount: 10_000 });
    server.events.removeAllListeners();
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar" }));
    await waitFor(() => expect(register.sent).toHaveLength(3));
    expect(register.sent[2].body).toMatchObject({ amount: 10_000, preview_token: "v1.third" });
    expect(register.sent[2].key).not.toBe(register.sent[0].key);
  });
});

describe("Não cobrar: the broker's commission", () => {
  const commissions = [
    { commission_id: "01960000-0000-7000-8000-0000000001e1", broker_name: "Corretor Exemplo", value: 7_000, paid: 3_000 },
  ];
  const left = aPreview({
    commission: { present: true, commissions, payable: null, broker_debit_proposed: null },
  });
  const reversed = aPreview({
    commission: {
      present: true,
      commissions,
      payable: {
        title_id: "01960000-0000-7000-8000-0000000001e2",
        amount_before: 7_000,
        amount_after: 3_000,
        settled: 3_000,
      },
      broker_debit_proposed: 3_000,
    },
    preview_token: "v1.reversed",
  });

  it("asks with Não chosen and leaves the commission out of the request", async () => {
    serveTitle(() => receivable());
    const served = serveNotCharged({ title: () => receivable(), previews: [left] });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);

    const question = within(dialog).getByRole("radiogroup", { name: "Estornar a comissão também?" });
    expect(within(question).getByRole("radio", { name: "Não" })).toBeChecked();
    expect(within(dialog).queryByText(/Comissão estornada/)).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar" }));

    await waitFor(() => expect(served.registers).toHaveLength(1));
    expect(served.registers[0]).not.toHaveProperty("reverse_commission");
  });

  it("shows what Sim does to the broker's bill before confirming it", async () => {
    serveTitle(() => receivable());
    const served = serveNotCharged({ title: () => receivable(), previews: [left, reversed] });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);

    await userEvent.click(within(dialog).getByRole("radio", { name: "Sim" }));

    expect(await within(dialog).findByText("Comissão estornada: R$ 70,00 · Corretor Exemplo")).toBeInTheDocument();
    expect(within(dialog).getByText("A conta a pagar do corretor passa de R$ 70,00 para R$ 30,00.")).toBeInTheDocument();
    expect(within(dialog).getByText(/O corretor já recebeu R\$ 30,00 desta comissão/)).toBeInTheDocument();
    expect(within(dialog).getByRole("radio", { name: "Sim" })).toBeChecked();
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar" }));

    await waitFor(() => expect(served.registers).toHaveLength(1));
    expect(served.previews[1]).toMatchObject({ reverse_commission: true });
    expect(served.registers[0]).toMatchObject({ reverse_commission: true, preview_token: "v1.reversed" });
  });

  it.each<[string, boolean | undefined, string]>([
    [
      "the debit he takes on when confirming makes it",
      true,
      "O corretor já recebeu R$ 30,00 desta comissão. Ao confirmar, ele passa a dever esse valor: sai uma conta a receber que vence hoje.",
    ],
    [
      "only a proposal while the server doesn't confirm it",
      undefined,
      "O corretor já recebeu R$ 30,00 desta comissão. O sistema só registra a proposta de débito: nada é cobrado dele sozinho.",
    ],
  ])("says %s", async (_, broker_debit_confirms, text) => {
    const preview = aPreview({
      commission: { ...reversed.commission, broker_debit_confirms },
      preview_token: "v1.reversed",
    });
    serveTitle(() => receivable());
    serveNotCharged({ title: () => receivable(), previews: [left, preview] });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("radio", { name: "Sim" }));
    expect(await within(dialog).findByText(text)).toBeInTheDocument();
  });

  it("is not asked on a conta without a commission", async () => {
    serveTitle(() => receivable());
    serveNotCharged({ title: () => receivable() });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);
    expect(within(dialog).queryByRole("radiogroup")).not.toBeInTheDocument();
  });
});
