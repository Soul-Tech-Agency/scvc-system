import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { Title } from "../api/titles";
import { aDebitCard, aSettlement, aTitle, anAccount, anInstallment } from "../test/factories";
import { giveReason, renderPage, serveAccounts, serveCards } from "../test/helpers";
import { ReverseSettlementDialog, SettlementDialog } from "./settlement-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const NETWORK = "Sem conexão com o servidor. Confira a internet e tente de novo.";
const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
const INTERNAL = "Erro interno. Tente novamente.";

function Opener({ title, onSettled }: { title: Title; onSettled?: () => void }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Abrir
      </button>
      <SettlementDialog open={open} onOpenChange={setOpen} title={title} onSettled={onSettled} />
    </>
  );
}

async function open(title: Title = aTitle(), onSettled?: () => void) {
  renderPage(<Opener title={title} onSettled={onSettled} />);
  await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
  const dialog = await screen.findByRole("dialog", { name: `Dar baixa em ${title.description}` });
  await waitFor(() =>
    expect(within(dialog).getByRole("combobox", { name: /Pagar com|Receber na conta/ })).toHaveTextContent(
      "Sicredi Principal",
    ),
  );
  return dialog;
}

function give(dialog: HTMLElement) {
  return userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
}

describe("SettlementDialog: API failures", () => {
  it("shows a lost answer in an Alert inside the dialog and keeps the values", async () => {
    serveAccounts([anAccount()]);
    server.use(http.post("/settlements", () => HttpResponse.error()));
    const dialog = await open();
    const value = within(dialog).getByRole("textbox", { name: "Valor pago" });
    await userEvent.clear(value);
    await userEvent.type(value, "100000");
    await give(dialog);

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent(LOST);
    expect(value).toHaveValue("1.000,00");
    expect(within(dialog).getByRole("button", { name: "Dar baixa" })).toBeEnabled();
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("shows a 500 as a lost answer inside the open dialog", async () => {
    serveAccounts([anAccount()]);
    server.use(http.post("/settlements", ({ response }) => response(500).json(errorBody("internal", INTERNAL))));
    const dialog = await open();
    await give(dialog);

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(LOST);
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Valor pago" })).toHaveValue("1.840,00");
  });

  it("shows a 403 in an Alert at the top of the dialog", async () => {
    serveAccounts([anAccount()]);
    server.use(
      http.post("/settlements", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    const dialog = await open();
    await give(dialog);

    expect(await within(dialog).findByRole("alert")).toHaveTextContent("Você não tem permissão para esta ação.");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("closes the dialog with a toast when the conta is gone", async () => {
    serveAccounts([anAccount()]);
    server.use(
      http.get("/titles/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
      http.post("/settlements", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    const error = vi.spyOn(notify, "error");
    const dialog = await open();
    await give(dialog);

    await waitFor(() => expect(error).toHaveBeenCalledWith("Registro não encontrado."));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("stays open and asks for another choice when the card chosen was removed", async () => {
    const kept = aDebitCard({ id: "other-card", name: "Cartão do posto" });
    serveAccounts([anAccount()]);
    server.use(
      http.get("/titles/{id}", ({ response }) => response(200).json({ data: aTitle() })),
      http.post("/settlements", ({ response }) => {
        serveCards([kept]);
        return response(404).json(errorBody("not_found", "Registro não encontrado."));
      }),
    );
    serveCards([aDebitCard(), kept]);
    const error = vi.spyOn(notify, "error");
    renderPage(<Opener title={aTitle()} />);
    await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
    const dialog = await screen.findByRole("dialog");
    const payer = within(dialog).getByRole("combobox", { name: "Pagar com" });
    await userEvent.click(payer);
    await userEvent.click(await screen.findByRole("option", { name: /^Cartão da oficina/ }));
    await give(dialog);

    await waitFor(() =>
      expect(payer).toHaveAccessibleDescription(expect.stringContaining("Esta conta não está disponível para esta companhia.")),
    );
    await waitFor(() => expect(payer).toHaveFocus());
    expect(payer).not.toHaveTextContent("Cartão da oficina");
    expect(error).not.toHaveBeenCalled();
    await userEvent.click(payer);
    expect(await screen.findByRole("option", { name: /^Cartão do posto/ })).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("option", { name: /^Cartão da oficina/ })).not.toBeInTheDocument());
  });

  it("puts the API's date refusal under the date", async () => {
    serveAccounts([anAccount()]);
    server.use(
      http.post("/settlements", ({ response }) =>
        response(422).json(errorBody("invalid", "A data não pode ser antes da abertura da conta.", "settled_on")),
      ),
    );
    const dialog = await open();
    await give(dialog);

    const date = within(dialog).getByRole("textbox", { name: "Data da baixa" });
    await waitFor(() => expect(date).toHaveAccessibleDescription("A data não pode ser antes da abertura da conta."));
    await waitFor(() => expect(date).toHaveFocus());
  });

  it("puts the API's refusal of the account under the account", async () => {
    serveAccounts([anAccount()]);
    server.use(
      http.post("/settlements", ({ response }) =>
        response(422).json(errorBody("invalid", "A conta foi removida.", "account_id")),
      ),
    );
    const dialog = await open();
    await give(dialog);

    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Pagar com" })).toHaveAccessibleDescription(
        "A conta foi removida.",
      ),
    );
  });

  it("opens the block of juros e desconto when the API refuses one of them", async () => {
    serveAccounts([anAccount()]);
    server.use(
      http.post("/settlements", ({ response }) =>
        response(422).json(errorBody("invalid", "O desconto é maior que o valor.", "discount")),
      ),
    );
    const dialog = await open();
    await give(dialog);

    await waitFor(() =>
      expect(within(dialog).getByRole("textbox", { name: "Desconto" })).toHaveAccessibleDescription(
        "O desconto é maior que o valor.",
      ),
    );
    expect(within(dialog).getByRole("button", { name: /Juros, multa ou desconto/ })).toHaveAttribute(
      "aria-expanded",
      "true",
    );
  });

  it("puts a 422 on a field the dialog does not have in an Alert at the top", async () => {
    serveAccounts([anAccount()]);
    server.use(
      http.post("/settlements", ({ response }) =>
        response(422).json(errorBody("invalid", "Há um campo desconhecido.", "other")),
      ),
    );
    const dialog = await open();
    await give(dialog);

    expect(await within(dialog).findByRole("alert")).toHaveTextContent("Há um campo desconhecido.");
  });
});

describe("SettlementDialog: closing and the keyboard", () => {
  it("closes with Esc and with Cancelar without asking, even with typed values", async () => {
    serveAccounts([anAccount()]);
    const dialog = await open();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Valor pago" }), "5");
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Abrir" })).toHaveFocus();

    await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
    const again = await screen.findByRole("dialog");
    await userEvent.click(within(again).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("gives the baixa with Enter in the value field", async () => {
    serveAccounts([anAccount()]);
    const bodies: unknown[] = [];
    server.use(
      http.post("/settlements", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aSettlement() });
      }),
    );
    const onSettled = vi.fn();
    const dialog = await open(aTitle(), onSettled);
    const value = within(dialog).getByRole("textbox", { name: "Valor pago" });
    await waitFor(() => expect(value).toHaveFocus());
    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(bodies).toHaveLength(1));
    await waitFor(() => expect(onSettled).toHaveBeenCalled());
  });

  it("refuses a value too large to keep exact", async () => {
    serveAccounts([anAccount()]);
    const dialog = await open();
    const value = within(dialog).getByRole("textbox", { name: "Valor pago" });
    await userEvent.clear(value);
    await userEvent.click(value);
    await userEvent.paste("99999999999999999");
    await give(dialog);

    expect(await within(dialog).findByText("Informe um valor de até R$ 100.000.000.000,00.")).toBeInTheDocument();
  });

  it("asks for the account when the company has two and none was chosen", async () => {
    serveAccounts([anAccount(), anAccount({ id: "a2", name: "Caixa" })]);
    renderPage(<Opener title={aTitle()} />);
    await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
    const dialog = await screen.findByRole("dialog");
    await waitFor(() => expect(within(dialog).getByRole("combobox", { name: "Pagar com" })).toHaveFocus());
    await give(dialog);

    expect(await within(dialog).findByText("Escolha a conta.")).toBeInTheDocument();
  });

  it("asks for the date when it is empty and for a valid one", async () => {
    serveAccounts([anAccount()]);
    const dialog = await open();
    const date = within(dialog).getByRole("textbox", { name: "Data da baixa" });
    await userEvent.clear(date);
    await give(dialog);
    expect(await within(dialog).findByText("Informe a data da baixa.")).toBeInTheDocument();

    await userEvent.type(date, "31022026");
    await give(dialog);
    expect(await within(dialog).findByText("Data inválida. Use dd/mm/aaaa.")).toBeInTheDocument();

    await userEvent.clear(date);
    await userEvent.type(date, "31122099");
    await give(dialog);
    expect(await within(dialog).findByText("A data não pode ser depois de hoje.")).toBeInTheDocument();
  });

  it("asks for the value when it is cleared", async () => {
    serveAccounts([anAccount()]);
    const dialog = await open();
    await userEvent.clear(within(dialog).getByRole("textbox", { name: "Valor pago" }));
    await give(dialog);

    expect(await within(dialog).findByText("Informe o valor.")).toBeInTheDocument();
  });

  it("refuses a value of zero", async () => {
    serveAccounts([anAccount()]);
    const dialog = await open();
    const value = within(dialog).getByRole("textbox", { name: "Valor pago" });
    await userEvent.clear(value);
    await userEvent.type(value, "0");
    await give(dialog);

    expect(await within(dialog).findByText("Informe um valor maior que zero.")).toBeInTheDocument();
  });

  it("keeps the value the person typed when another parcela is chosen", async () => {
    serveAccounts([anAccount()]);
    const title = aTitle({
      installments: [
        anInstallment({ number: 1, due_on: "2026-11-02", amount: 100_000, open: 100_000 }),
        anInstallment({ number: 2, due_on: "2026-12-02", amount: 200_000, open: 200_000 }),
      ],
      amount: 300_000,
      open_amount: 300_000,
    });
    const dialog = await open(title);
    const value = within(dialog).getByRole("textbox", { name: "Valor pago" });
    await userEvent.clear(value);
    await userEvent.type(value, "5000");
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Parcela" }));
    await userEvent.click(await screen.findByRole("option", { name: /^2 · vence 02\/12\/2026/ }));

    expect(value).toHaveValue("50,00");
  });
});

describe("ReverseSettlementDialog", () => {
  function Reverser({
    onReversed = vi.fn(),
    onRefresh = vi.fn(),
    undone = false,
  }: {
    onReversed?: () => void;
    onRefresh?: () => void;
    undone?: boolean;
  }) {
    const [open, setOpen] = useState(true);
    return (
      <ReverseSettlementDialog
        settlement={aSettlement({ settled_on: "2026-11-13" })}
        open={open}
        onOpenChange={setOpen}
        undone={undone}
        onReversed={onReversed}
        onRefresh={onRefresh}
      />
    );
  }

  it("sends the reason, and puts the API's refusal of it under the field", async () => {
    const bodies: unknown[] = [];
    server.use(
      http.delete("/settlements/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(422).json(errorBody("invalid", "O motivo tem caracteres inválidos.", "reason"));
      }),
    );
    renderPage(<Reverser />);
    const dialog = await screen.findByRole("alertdialog");
    await giveReason("Data errada.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar baixa" }));

    const reason = within(dialog).getByRole("textbox", { name: "Motivo do estorno" });
    await waitFor(() => expect(reason).toHaveAccessibleDescription("O motivo tem caracteres inválidos."));
    expect(reason).toHaveFocus();
    expect(reason).toHaveValue("Data errada.");
    expect(bodies).toEqual([{ reason: "Data errada.", to_correct: false }]);
  });

  it("shows a network failure as a toast and keeps the dialog open", async () => {
    server.use(http.delete("/settlements/{id}", () => HttpResponse.error()));
    const error = vi.spyOn(notify, "error");
    renderPage(<Reverser />);
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar a baixa de 13/11/2026?" });
    await giveReason();
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar baixa" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith(NETWORK));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });

  it("shows a 500 as a toast and keeps the dialog open", async () => {
    server.use(http.delete("/settlements/{id}", ({ response }) => response(500).json(errorBody("internal", INTERNAL))));
    const error = vi.spyOn(notify, "error");
    renderPage(<Reverser />);
    const dialog = await screen.findByRole("alertdialog");
    await giveReason();
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar baixa" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith(INTERNAL));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });

  it("shows a 409 conflict inside the dialog with an Atualizar that reloads", async () => {
    server.use(
      http.delete("/settlements/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "A conta mudou ao mesmo tempo.")),
      ),
    );
    const onRefresh = vi.fn();
    renderPage(<Reverser onRefresh={onRefresh} />);
    const dialog = await screen.findByRole("alertdialog");
    await giveReason();
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar baixa" }));

    expect(await within(dialog).findByText("A conta mudou ao mesmo tempo.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    expect(onRefresh).toHaveBeenCalled();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  it("closes with a toast when the baixa is already gone", async () => {
    server.use(
      http.delete("/settlements/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    const info = vi.spyOn(notify, "info");
    const onRefresh = vi.fn();
    renderPage(<Reverser onRefresh={onRefresh} />);
    const dialog = await screen.findByRole("alertdialog");
    await giveReason();
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar baixa" }));

    await waitFor(() => expect(info).toHaveBeenCalledWith("Essa baixa não existe mais."));
    expect(onRefresh).toHaveBeenCalled();
  });

  it("starts the focus on Cancelar, not on the destructive button", async () => {
    renderPage(<Reverser />);
    const dialog = await screen.findByRole("alertdialog");

    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Cancelar" })).toHaveFocus());
  });

  it("names the account of the baixa and says it is removed when the account is gone", async () => {
    function Gone() {
      const [open, setOpen] = useState(true);
      return (
        <ReverseSettlementDialog
          settlement={aSettlement({ account_name: null, installment_number: 2 })}
          open={open}
          onOpenChange={setOpen}
          undone={false}
          onReversed={() => undefined}
          onRefresh={() => undefined}
        />
      );
    }
    renderPage(<Gone />);

    expect(await screen.findByRole("alertdialog")).toHaveTextContent(
      "A baixa é desfeita e o lançamento dela sai de uma conta removida. A parcela 2 volta a ficar em aberto.",
    );
  });
});
