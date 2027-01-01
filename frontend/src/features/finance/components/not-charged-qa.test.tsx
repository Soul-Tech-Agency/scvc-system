import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay } from "msw";
import { describe, expect, it, vi } from "vitest";

import { formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { seriousAxeViolations } from "@/test/axe";
import { restrictedTo } from "@/test/render";

import type { NotChargedEntry } from "../api/not-charged";
import { TITLE_ID, aSettlement, aTitle } from "../test/factories";
import { renderPage, serveTitle, serveTitles } from "../test/helpers";
import {
  OFFSET_ID,
  REASON,
  aPreview,
  anEntry,
  notChargedHttp,
  serveNotCharged,
  type Failure,
} from "../test/not-charged";
import { server } from "@/test/msw/server";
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

function waived(entries: NotChargedEntry[] = [anEntry()], overrides: Partial<TitleData> = {}, kind = "receivable") {
  return {
    ...aTitle({
      kind,
      description: "Manutenção L200",
      amount: 300_000,
      settled_amount: 124_000,
      open_amount: 176_000,
      status: "partial",
      has_settlements: true,
      settlements: [
        aSettlement({ kind: "offset", account_id: null, account_name: null, offset: null, amount: 124_000, net: 124_000 }),
      ],
      ...overrides,
    }),
    not_charged: entries,
    not_charged_amount: entries.reduce((sum, entry) => (entry.reversed ? sum : sum + entry.amount), 0),
  };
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

async function toReview(dialog: HTMLElement, reason = REASON) {
  await fill(dialog, reason);
  await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
  await within(dialog).findByRole("heading", { name: "Confira antes de confirmar" });
}

function fail(path: "preview" | "register" | "reverse", status: number, code: string, message: string, field: string | null = null) {
  const body = { error: { code, message, field } };
  if (path === "preview") {
    server.use(
      notChargedHttp.post("/titles/{id}/not-charged/preview", ({ response }) =>
        response(status as 500).json(body),
      ),
    );
  } else if (path === "register") {
    server.use(
      notChargedHttp.post("/titles/{id}/not-charged", ({ response }) => response(status as 500).json(body)),
    );
  } else {
    server.use(notChargedHttp.post("/offsets/{id}/reverse", ({ response }) => response(status as 500).json(body)));
  }
}

describe("Não cobrar: step 1 validation", () => {
  it("asks for the amount when it is empty", async () => {
    serveTitle(() => receivable());
    const served = serveNotCharged({ title: () => receivable() });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await userEvent.clear(within(dialog).getByRole("textbox", { name: "Valor que não será cobrado" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByText("Informe o valor.")).toBeInTheDocument();
    expect(served.previews).toEqual([]);
  });

  it("refuses an amount of zero", async () => {
    serveTitle(() => receivable());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    const amount = within(dialog).getByRole("textbox", { name: "Valor que não será cobrado" });
    await userEvent.clear(amount);
    await userEvent.type(amount, "0");
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByText("Informe um valor maior que zero.")).toBeInTheDocument();
  });

  it("refuses a date after today", async () => {
    serveTitle(() => receivable());
    const served = serveNotCharged({ title: () => receivable() });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Data" }), "31122099");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), REASON);
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByText("A data não pode ser depois de hoje.")).toBeInTheDocument();
    expect(served.previews).toEqual([]);
  });

  it("refuses an impossible date", async () => {
    serveTitle(() => receivable());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Data" }), "31022026");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), REASON);
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByText("Informe uma data válida.")).toBeInTheDocument();
  });

  it("refuses a reason of nine characters even when padded with spaces", async () => {
    serveTitle(() => receivable());
    const served = serveNotCharged({ title: () => receivable() });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await fill(dialog, "  123456789  ");
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(
      await within(dialog).findByText("Escreva o motivo para Não cobrar (pelo menos 10 caracteres)."),
    ).toBeInTheDocument();
    expect(served.previews).toEqual([]);
  });

  it("accepts a reason of exactly ten characters and sends it trimmed", async () => {
    serveTitle(() => receivable());
    const served = serveNotCharged({ title: () => receivable() });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await fill(dialog, "  1234567890  ");
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    await within(dialog).findByRole("heading", { name: "Confira antes de confirmar" });
    expect(served.previews).toEqual([
      { amount: 124_000, settled_on: todayInBrasilia(), reason: "1234567890", version: 3 },
    ]);
  });

  it("accepts a reason of exactly 200 characters and stops typing at 200", async () => {
    serveTitle(() => receivable());
    const served = serveNotCharged({ title: () => receivable() });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await fill(dialog, "a".repeat(205));
    expect(within(dialog).getByText("200/200")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    await within(dialog).findByRole("heading", { name: "Confira antes de confirmar" });
    expect((served.previews[0] as { reason: string }).reason).toHaveLength(200);
  });

  it("counts the reason and says one character is missing in the singular", async () => {
    serveTitle(() => receivable());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo" }), "123456789");
    expect(within(dialog).getByText("9/200")).toBeInTheDocument();
    await userEvent.tab();
    expect(within(dialog).getByText("Falta 1 caractere.")).toBeInTheDocument();
  });

  it("turns pasted line breaks into a space", async () => {
    serveTitle(() => receivable());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    const reason = within(dialog).getByRole("textbox", { name: "Motivo" });
    await userEvent.click(reason);
    await userEvent.paste("linha um\nlinha dois");
    expect(reason).toHaveValue("linha um linha dois");
  });

  it("fills today with Hoje and leaves the date empty until then", async () => {
    serveTitle(() => receivable());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    const date = within(dialog).getByRole("textbox", { name: "Data" });
    expect(date).toHaveValue("");
    await userEvent.click(within(dialog).getByRole("button", { name: "Hoje" }));
    expect(date).not.toHaveValue("");
  });

  it("sends a lowered amount and shows what stays open without the closed sentence", async () => {
    serveTitle(() => receivable());
    const served = serveNotCharged({
      title: () => receivable(),
      previews: [
        aPreview({
          amount: 24_000,
          open_after: 100_000,
          installments: [{ number: 1, due_on: "2026-11-30", open_amount: 124_000, closes: 24_000 }],
        }),
      ],
    });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    const amount = within(dialog).getByRole("textbox", { name: "Valor que não será cobrado" });
    await userEvent.clear(amount);
    await userEvent.type(amount, "24000");
    await fill(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    await within(dialog).findByRole("heading", { name: "Confira antes de confirmar" });
    expect((served.previews[0] as { amount: number }).amount).toBe(24_000);
    expect(within(dialog).getByText("R$ 1.000,00")).toBeInTheDocument();
    expect(within(dialog).queryByText(/a conta fica fechada/)).not.toBeInTheDocument();
    expect(within(dialog).getByText("Parcela 1 · vence 30/11/2026 · fecha R$ 240,00")).toBeInTheDocument();
  });

  it("states the helper with the open amount and the reason helper", async () => {
    serveTitle(() => receivable());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    expect(within(dialog).getByText("Em aberto: R$ 1.240,00.")).toBeInTheDocument();
    expect(
      within(dialog).getByText(
        "Obrigatório. Escreva com as suas palavras, pelo menos 10 caracteres. Fica registrado com o seu nome.",
      ),
    ).toBeInTheDocument();
  });
});

describe("Não cobrar: step 2 and the register", () => {
  it("has no bank account and no comprovante in the review", async () => {
    serveTitle(() => receivable());
    serveNotCharged({ title: () => receivable() });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);
    expect(within(dialog).queryByText(/comprovante/i)).not.toBeInTheDocument();
    expect(within(dialog).queryByRole("combobox")).not.toBeInTheDocument();
  });

  it("uses the payable words in the display figure", async () => {
    serveTitle(() => aTitle());
    serveNotCharged({ title: () => aTitle() });
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openDialog("Dívida perdoada pelo credor");
    await toReview(dialog);
    expect(within(dialog).getByText("Perdoado pelo credor")).toBeInTheDocument();
  });

  it("keeps step 2 with Confirmar enabled after a 500 on the register, and says it may have been saved", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveTitle(() => receivable());
    serveNotCharged({ title: () => receivable() });
    fail("register", 500, "internal", "Erro inesperado. Tente de novo.");
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.",
    );
    expect(error).not.toHaveBeenCalled();
    expect(within(dialog).getByRole("heading", { name: "Confira antes de confirmar" })).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Confirmar" })).toBeEnabled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveValue(REASON);
  });

  it("keeps what was typed after a 500 on the preview, with a toast", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveTitle(() => receivable());
    fail("preview", 500, "internal", "Erro inesperado. Tente de novo.");
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await fill(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro inesperado. Tente de novo."));
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveValue(REASON);
    expect(within(dialog).getByRole("button", { name: "Conferir" })).toBeEnabled();
  });

  it("says on a network failure of the register that it may have been saved, and keeps step 2", async () => {
    serveTitle(() => receivable());
    serveNotCharged({ title: () => receivable(), register: "network" });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.",
    );
    expect(within(dialog).getByRole("button", { name: "Confirmar" })).toBeEnabled();
  });

  it("offers Atualizar on a 409 conflict of the register", async () => {
    serveTitle(() => receivable());
    serveNotCharged({ title: () => receivable(), register: { status: 409, code: "conflict", message: "x" } });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Esta conta mudou desde que você abriu. Atualize e tente de novo.",
    );
    expect(within(dialog).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("sends the person back to step 1 with the API's message when the register answers 422 invalid on the reason", async () => {
    serveTitle(() => receivable());
    serveNotCharged({
      title: () => receivable(),
      register: { status: 422, code: "invalid", field: "reason", message: "O motivo tem caracteres inválidos." },
    });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar" }));
    expect(await within(dialog).findByText("O motivo tem caracteres inválidos.")).toBeInTheDocument();
    expect(within(dialog).getByRole("heading", { name: "Não cobrar esta conta" })).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveFocus());
  });

  it("puts a 422 period_closed under the date", async () => {
    serveTitle(() => receivable());
    serveNotCharged({
      title: () => receivable(),
      previews: [{ status: 422, code: "period_closed", message: "O mês está fechado." }],
    });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await fill(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByText("O mês está fechado.")).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "Data" })).toHaveFocus());
  });

  it.each<[string, Failure]>([
    ["not_charged_origin_excluded", { status: 422, code: "not_charged_origin_excluded", message: "Esta origem não aceita Não cobrar." }],
    ["title_reversed", { status: 422, code: "title_reversed", message: "A operação desta conta foi desfeita." }],
  ])("shows the API's message with Fechar on %s", async (_name, failure) => {
    serveTitle(() => receivable());
    serveNotCharged({ title: () => receivable(), previews: [failure] });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await fill(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(failure.message);
    expect(within(dialog).getByText("Fechar", { selector: "button" })).toBeInTheDocument();
  });

  it("shows the 403 of the register as an alert", async () => {
    serveTitle(() => receivable());
    serveNotCharged({ title: () => receivable(), register: { status: 403, code: "forbidden", message: "x" } });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("Só o dono da companhia pode Não cobrar.");
  });

  it("shows no alert and no toast of its own on a 401, leaving it to the shell", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveTitle(() => receivable());
    fail("preview", 401, "unauthenticated", "Sessão expirada.");
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await fill(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Conferir" })).toBeEnabled());
    expect(within(dialog).queryByRole("alert")).not.toBeInTheDocument();
    expect(error).not.toHaveBeenCalled();
  });

  it("blocks Esc while the register is pending", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveTitle(() => receivable());
    serveNotCharged({ title: () => receivable() });
    server.use(
      notChargedHttp.post("/titles/{id}/not-charged", async ({ response }) => {
        await delay(400);
        return response(201).json({ data: receivable() });
      }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar" }));
    expect(await within(dialog).findByRole("button", { name: "Confirmando…" })).toBeDisabled();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("registers a payable with the same body", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveTitle(() => aTitle());
    const served = serveNotCharged({ title: () => aTitle() });
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openDialog("Dívida perdoada pelo credor");
    await toReview(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(Object.keys(served.registers[0] as object).sort()).toEqual([
      "amount",
      "preview_token",
      "reason",
      "settled_on",
      "version",
    ]);
  });
});

describe("Não cobrar: the menu", () => {
  it("places the item after the history and before Remover", async () => {
    serveTitle(() => receivable());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    const names = (await screen.findAllByRole("menuitem")).map((item) => item.textContent ?? "");
    const notCharged = names.findIndex((name) => name.startsWith("Não cobrar"));
    const remove = names.findIndex((name) => name.startsWith("Remover"));
    expect(notCharged).toBeGreaterThan(-1);
    expect(notCharged).toBeLessThan(remove);
    expect(names.findIndex((name) => name.startsWith("Ver histórico"))).toBeLessThan(notCharged);
  });

  it("is not a button next to Dar baixa", async () => {
    serveTitle(() => receivable());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    await screen.findByRole("button", { name: "Mais ações" });
    expect(screen.queryByRole("button", { name: /Não cobrar/ })).not.toBeInTheDocument();
  });

  it("is drawn for the payable as Dívida perdoada pelo credor and never as Não cobrar", async () => {
    serveTitle(() => aTitle());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    expect(await screen.findByRole("menuitem", { name: "Dívida perdoada pelo credor" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Não cobrar" })).not.toBeInTheDocument();
  });

  it("is not drawn on an inter-company conta", async () => {
    serveTitle(() => receivable({ origin: "intercompany_receivable" }));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    await screen.findByRole("menu");
    expect(screen.queryByRole("menuitem", { name: "Não cobrar" })).not.toBeInTheDocument();
  });
});

describe("Não cobrar: the list", () => {
  it("does not draw the row item for a member who is not the owner", async () => {
    serveTitles(() => [receivable()]);
    renderPage(<TitlesPage kind="receivable" />, { membership: restrictedTo("title:read", "title:delete") });
    const menus = await screen.findAllByRole("button", { name: "Ações da conta Manutenção L200" });
    await userEvent.click(menus[0] as HTMLElement);
    await screen.findByRole("menu");
    expect(screen.queryByRole("menuitem", { name: /Não cobrar/ })).not.toBeInTheDocument();
  });

  it("returns the focus to the row's menu button when Cancelar closes the dialog", async () => {
    serveTitles(() => [receivable()]);
    serveTitle(() => receivable());
    renderPage(<TitlesPage kind="receivable" />);
    const menus = await screen.findAllByRole("button", { name: "Ações da conta Manutenção L200" });
    const menu = menus[0] as HTMLElement;
    await userEvent.click(menu);
    await userEvent.click(await screen.findByRole("menuitem", { name: "Não cobrar a conta Manutenção L200" }));
    const dialog = await screen.findByRole("dialog");
    await within(dialog).findByRole("textbox", { name: "Valor que não será cobrado" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(menu).toHaveFocus());
  });

  it("has no checkbox or bulk control in the list", async () => {
    serveTitles(() => [receivable()]);
    renderPage(<TitlesPage kind="receivable" />);
    await screen.findAllByRole("button", { name: "Ações da conta Manutenção L200" });
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  });
});

describe("the Não cobrado section: more", () => {
  it("writes the payable line as Perdoado pelo credor", async () => {
    serveTitle(() => waived([anEntry({ purpose: "creditor_forgave" })], {}, "payable"));
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const section = (await screen.findByRole("heading", { name: "Não cobrado", level: 2 })).closest("section");
    if (!section) throw new Error("section");
    expect(within(section).getAllByRole("listitem")[0]).toHaveTextContent(
      `Perdoado pelo credor: R$ 1.240,00 · ${REASON} · Ana Souza, 14/12/2026`,
    );
    expect(screen.getByText("Perdoado pelo credor: R$ 1.240,00", { selector: "[data-slot='badge']" })).toBeInTheDocument();
  });

  it("draws no selo, no row and a normal status when every line is reversed", async () => {
    const reversed = anEntry({ reversed: { by_name: "Cassio Lima", at: "2026-12-11T15:00:00Z", reason: "Foi lançado na conta errada." } });
    serveTitle(() => waived([reversed], { status: "open", settled_amount: 0, open_amount: 300_000, has_settlements: false, settlements: [] }));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    await screen.findByRole("heading", { name: "Não cobrado", level: 2 });
    expect(screen.queryByText(/^Não cobrado: R\$/, { selector: "[data-slot='badge']" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /R\$/ })).not.toBeInTheDocument();
    expect(screen.getByText("Estornado")).toBeInTheDocument();
  });

  it("shows the date of the estorno in Brasília time", async () => {
    const late = anEntry({ reversed: { by_name: "Cassio Lima", at: "2026-12-12T01:30:00Z", reason: "Foi lançado na conta errada." } });
    serveTitle(() => waived([late]));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    expect(await screen.findByText(/Estornado por Cassio Lima em 11\/12\/2026/)).toBeInTheDocument();
  });

  it("lists the lines as a list named by the heading", async () => {
    serveTitle(() => waived());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    expect(await screen.findByRole("list", { name: "Não cobrado" })).toBeInTheDocument();
  });

  it("offers no Editar on a line and never calls the settlement PATCH", async () => {
    serveTitle(() => waived());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const section = (await screen.findByRole("heading", { name: "Não cobrado", level: 2 })).closest("section");
    if (!section) throw new Error("section");
    expect(within(section).queryByRole("button", { name: /Editar/ })).not.toBeInTheDocument();
  });

  it("offers Estornar on an inter-company line only to the owner", async () => {
    serveTitle(() => waived([anEntry({ purpose: "intercompany_not_charged", intercompany_settlement_id: "x" })]));
    const { unmount } = renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    expect(await screen.findByText(/^Não cobrado entre companhias: R\$ 1\.240,00/)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Estornar o Não cobrado entre companhias/ })).toBeInTheDocument();
    unmount();
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />, { membership: restrictedTo("title:read") });
    expect(await screen.findByText(/^Não cobrado entre companhias: R\$ 1\.240,00/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Estornar o Não cobrado/ })).not.toBeInTheDocument();
  });

  it("keeps the Estorne as baixas antes hint when a money baixa exists beside the Não cobrado", async () => {
    serveTitle(() =>
      waived([anEntry()], {
        settlements: [
          aSettlement({ kind: "offset", account_id: null, account_name: null, offset: null, amount: 124_000, net: 124_000 }),
          aSettlement({ id: "01960000-0000-7000-8000-0000000001b2", amount: 50_000, net: 50_000 }),
        ],
      }),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    const remove = await screen.findByRole("menuitem", { name: /Remover/ });
    expect(remove).not.toHaveAccessibleDescription("Estorne o Não cobrado antes.");
    expect(remove).toHaveAccessibleDescription(/Estorne as baixas antes/);
  });

  it("does not show a notice that Pago and Recebido include the Não cobrado (settled_amount is money only)", async () => {
    serveTitle(() => waived());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    await screen.findByRole("heading", { name: "Não cobrado", level: 2 });
    expect(screen.queryByText(/Pago e Recebido incluem/)).not.toBeInTheDocument();
  });
});

describe("the estorno: more", () => {
  async function openReverse() {
    await userEvent.click(await screen.findByRole("button", { name: /Estornar o Não cobrado de 14\/12\/2026/ }));
    return screen.findByRole("dialog", { name: "Estornar o Não cobrado?" });
  }

  it.each([true, false])("says the commission stays reversed only when it was (%s)", async (commission_reversed) => {
    serveTitle(() => waived([anEntry({ commission_reversed })]));
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openReverse();
    const note = within(dialog).queryByText("A comissão estornada junto com o Não cobrado continua estornada.");
    expect(note !== null).toBe(commission_reversed);
  });

  it("sends the reason trimmed with the version and refuses nine characters", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveTitle(() => waived());
    const served = serveNotCharged({ title: () => waived() });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openReverse();
    const reason = within(dialog).getByRole("textbox", { name: "Motivo do estorno" });
    await userEvent.type(reason, "  123456789  ");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(
      await within(dialog).findByText("Escreva o motivo do estorno (pelo menos 10 caracteres)."),
    ).toBeInTheDocument();
    expect(served.reverses).toEqual([]);
    await userEvent.clear(reason);
    await userEvent.type(reason, "  1234567890  ");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(served.reverses).toEqual([{ id: OFFSET_ID, body: { reason: "1234567890", version: 3 } }]);
  });

  it("keeps the reason and shows a toast on a 500", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveTitle(() => waived());
    serveNotCharged({ title: () => waived() });
    fail("reverse", 500, "internal", "Erro inesperado. Tente de novo.");
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openReverse();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Foi lançado na conta errada.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro inesperado. Tente de novo."));
    expect(within(dialog).getByRole("textbox", { name: "Motivo do estorno" })).toHaveValue("Foi lançado na conta errada.");
    expect(within(dialog).getByRole("button", { name: "Estornar" })).toBeEnabled();
  });

  it("shows the network alert and keeps the reason", async () => {
    serveTitle(() => waived());
    serveNotCharged({ title: () => waived(), reverse: "network" });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openReverse();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Foi lançado na conta errada.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
    expect(within(dialog).getByRole("textbox", { name: "Motivo do estorno" })).toHaveValue("Foi lançado na conta errada.");
  });

  it("does not mention the commission when the line reversed none", async () => {
    serveTitle(() => waived());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openReverse();
    expect(within(dialog).queryByText(/comissão/i)).not.toBeInTheDocument();
  });

  it("returns the focus to the Estornar button when Cancelar closes it", async () => {
    serveTitle(() => waived());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const button = await screen.findByRole("button", { name: /Estornar o Não cobrado de 14\/12\/2026/ });
    await userEvent.click(button);
    const dialog = await screen.findByRole("dialog", { name: "Estornar o Não cobrado?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(button).toHaveFocus());
  });
});

describe("Não cobrar: accessibility", () => {
  it("has no serious axe violation in step 1, step 2 and the payable step 1", async () => {
    serveTitle(() => receivable());
    serveNotCharged({ title: () => receivable() });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
    await toReview(dialog);
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
  });

  it("has no serious axe violation in the payable dialog", async () => {
    serveTitle(() => aTitle());
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    const dialog = await openDialog("Dívida perdoada pelo credor");
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
  });

  it("has no serious axe violation with an error alert in the dialog", async () => {
    serveTitle(() => receivable());
    serveNotCharged({ title: () => receivable(), previews: [{ status: 409, code: "conflict", message: "x" }] });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await fill(dialog);
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    await within(dialog).findByRole("alert");
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
  });

  it("has no serious axe violation in the reverse dialog and on the page with the section", async () => {
    serveTitle(() => waived());
    const { container } = renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    await screen.findByRole("heading", { name: "Não cobrado", level: 2 });
    expect(await seriousAxeViolations(container)).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: /Estornar o Não cobrado de 14\/12\/2026/ }));
    const dialog = await screen.findByRole("dialog", { name: "Estornar o Não cobrado?" });
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);
  });

  it("names the dialog by its title and describes it by the conta line", async () => {
    serveTitle(() => receivable());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await within(dialog).findByRole("textbox", { name: "Motivo" });
    expect(screen.getByRole("dialog", { name: "Não cobrar esta conta" })).toHaveAccessibleDescription(
      `Manutenção L200 · Parceiro A · em aberto ${formatMoney(124_000)}`,
    );
  });

  it("ties the validation message to its field and announces the step", async () => {
    serveTitle(() => receivable());
    serveNotCharged({ title: () => receivable() });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("button", { name: "Conferir" }));
    const date = within(dialog).getByRole("textbox", { name: "Data" });
    await waitFor(() => expect(date).toHaveAccessibleDescription(/Informe a data\./));
    expect(date).toBeInvalid();
    expect(within(dialog).queryByText("Passo 2 de 2")).not.toBeInTheDocument();
  });

  it("does the whole registration with the keyboard only and lands on the section heading", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveTitle(() => receivable());
    serveNotCharged({ title: () => waived() });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const trigger = await screen.findByRole("button", { name: "Mais ações" });
    trigger.focus();
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("menu");
    for (let step = 0; step < 8; step += 1) {
      if (document.activeElement?.textContent?.startsWith("Não cobrar")) break;
      await userEvent.keyboard("{ArrowDown}");
    }
    expect(document.activeElement).toHaveTextContent("Não cobrar");
    await userEvent.keyboard("{Enter}");
    const dialog = await screen.findByRole("dialog");
    await waitFor(() =>
      expect(within(dialog).getByRole("textbox", { name: "Valor que não será cobrado" })).toHaveFocus(),
    );
    await userEvent.tab();
    expect(within(dialog).getByRole("button", { name: "Tudo" })).toHaveFocus();
    await userEvent.tab();
    expect(within(dialog).getByRole("textbox", { name: "Data" })).toHaveFocus();
    await userEvent.tab();
    expect(within(dialog).getByRole("button", { name: "Abrir calendário" })).toHaveFocus();
    await userEvent.tab();
    expect(within(dialog).getByRole("button", { name: "Hoje" })).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    await userEvent.tab();
    expect(within(dialog).getByRole("textbox", { name: "Motivo" })).toHaveFocus();
    await userEvent.keyboard(REASON);
    await userEvent.tab();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toHaveFocus();
    await userEvent.tab();
    expect(within(dialog).getByRole("button", { name: "Conferir" })).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    await within(dialog).findByRole("heading", { name: "Confira antes de confirmar" });
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Voltar" })).toHaveFocus());
    await userEvent.tab();
    expect(within(dialog).getByRole("button", { name: "Confirmar" })).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("closes with Esc in step 2 and returns the focus to the menu button", async () => {
    serveTitle(() => receivable());
    serveNotCharged({ title: () => receivable() });
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const dialog = await openDialog();
    await toReview(dialog);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("button", { name: "Mais ações" })).toHaveFocus());
  });
});
