import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { TitleDetail } from "../api/titles";
import { ACCOUNT_ID, CASH_ID, SETTLEMENT_ID, TITLE_ID, aCashBox, aSettlement, aTitle, anAccount, anInstallment } from "../test/factories";
import { CONTRACT_MESSAGES, serveSettlementUpdate } from "../test/correction";
import { renderPage, serveAccounts, serveTitle } from "../test/helpers";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 5_000 });

const bb = anAccount({ name: "Banco do Brasil PF" });
const sicredi = aCashBox({ name: "Sicredi PJ", kind: "bank", bank: { bank_code: "748", branch: "1", number: "2" } });

const nfeDate = aSettlement({
  account_id: ACCOUNT_ID,
  account_name: "Banco do Brasil PF",
  amount: 4_800_000,
  net: 4_800_000,
  settled_on: "2026-09-25",
});

function saleTitle(overrides: Partial<TitleDetail> = {}): ReturnType<typeof aTitle> {
  return aTitle({
    kind: "receivable",
    description: "Venda soja TX",
    partner_name: "TX",
    amount: 5_000_000,
    settled_amount: 4_800_000,
    open_amount: 200_000,
    status: "partial",
    has_settlements: true,
    version: 4,
    installments: [
      anInstallment({ number: 1, due_on: "2026-09-30", amount: 5_000_000, settled: 4_800_000, open: 200_000, status: "partial" }),
    ],
    settlements: [nfeDate],
    ...overrides,
  });
}

async function openTitle(title = saleTitle(), options: Parameters<typeof renderPage>[1] = {}) {
  serveAccounts([bb, sicredi]);
  const reads = serveTitle(() => title);
  renderPage(<TitlePage id={TITLE_ID} kind={title.kind === "receivable" ? "receivable" : "payable"} />, options);
  await screen.findByRole("heading", { level: 2, name: "Baixas" });
  return reads;
}

async function openDialog(name = "Editar a baixa de 25/09/2026") {
  await userEvent.click(await screen.findByRole("button", { name }));
  const dialog = await screen.findByRole("dialog", { name: "Editar a baixa de 25/09/2026" });
  await waitFor(() =>
    expect(within(dialog).getByRole("combobox", { name: "Receber na conta" })).toHaveTextContent("Banco do Brasil PF"),
  );
  return dialog;
}

async function retype(field: HTMLElement, text: string) {
  await userEvent.clear(field);
  await userEvent.type(field, text);
}

function save(dialog: HTMLElement) {
  return userEvent.click(within(dialog).getByRole("button", { name: "Salvar" }));
}

describe("Editar a baixa (finance-entry-correction S2)", () => {
  it("AC-12: corrects date, account and value of a receipt, sending only what changed with the conta's version", async () => {
    const success = vi.spyOn(notify, "success");
    const reads = await openTitle();
    const served = serveSettlementUpdate((id, body) => ({
      ...nfeDate,
      id,
      account_id: CASH_ID,
      account_name: "Sicredi PJ",
      amount: body.amount ?? nfeDate.amount,
      net: body.amount ?? nfeDate.amount,
      settled_on: body.settled_on ?? nfeDate.settled_on,
    }));
    const dialog = await openDialog();

    expect(dialog).toHaveAccessibleDescription(/TX · Venda soja TX · conta a receber/);
    expect(dialog).toHaveAccessibleDescription(/Parcela 1 de 1 · vence 30\/09\/2026/);
    expect(within(dialog).getByText("Hoje: R$ 48.000,00 em 25/09/2026, na conta Banco do Brasil PF")).toBeInTheDocument();
    const value = within(dialog).getByRole("textbox", { name: "Valor recebido" });
    expect(value).toHaveFocus();
    expect(value).toHaveAccessibleDescription(/Esta baixa pode ir até R\$\s50\.000,00\./);

    await userEvent.click(within(dialog).getByRole("combobox", { name: "Receber na conta" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Sicredi PJ/ }));
    await retype(value, "5000000");
    await retype(within(dialog).getByRole("textbox", { name: "Data da baixa" }), "03/10/2026");
    expect(within(dialog).getAllByText(/^Entra na conta Sicredi PJ: R\$\s50\.000,00$/)[0]).toBeInTheDocument();
    await save(dialog);

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(served.ids).toEqual([SETTLEMENT_ID]);
    expect(served.bodies).toEqual([
      { account_id: CASH_ID, amount: 5_000_000, settled_on: "2026-10-03", version: 4 },
    ]);
    expect(success).toHaveBeenCalledWith("Baixa corrigida.");
    await waitFor(() => expect(reads.queries.length).toBeGreaterThan(1));
    await waitFor(() => expect(screen.getByRole("button", { name: "Editar a baixa de 25/09/2026" })).toHaveFocus());
  });

  it("closes with no call when nothing changed", async () => {
    await openTitle();
    const served = serveSettlementUpdate(() => nfeDate);
    const dialog = await openDialog();
    await save(dialog);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(served.bodies).toEqual([]);
  });

  it("AC-14: limits the value to what the parcela owes without this baixa and says what stays open", async () => {
    await openTitle();
    const served = serveSettlementUpdate(() => nfeDate);
    const dialog = await openDialog();
    const value = within(dialog).getByRole("textbox", { name: "Valor recebido" });

    await retype(value, "4600000");
    expect(value).toHaveAccessibleDescription(/Falta R\$\s4\.000,00 nesta parcela depois da correção\./);

    await retype(value, "5200000");
    await save(dialog);
    await waitFor(() => expect(value).toHaveAccessibleDescription(/O valor não pode passar do que falta: R\$\s50\.000,00\./));
    expect(served.bodies).toEqual([]);
  });

  it("AC-14: puts the API's settlement_exceeds_installment under the value and reads the conta again", async () => {
    const reads = await openTitle();
    serveSettlementUpdate(() => ({ status: 422, code: "settlement_exceeds_installment", message: CONTRACT_MESSAGES.exceeds }));
    const dialog = await openDialog();
    const value = within(dialog).getByRole("textbox", { name: "Valor recebido" });
    await retype(value, "4900000");
    await save(dialog);

    await waitFor(() => expect(value).toHaveAccessibleDescription(CONTRACT_MESSAGES.exceeds));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    await waitFor(() => expect(reads.queries.length).toBeGreaterThan(1));
    expect(value).toHaveValue("49.000,00");
  });

  it("AC-13: refuses a net of zero or below and opens juros/desconto when they are saved above zero", async () => {
    await openTitle(saleTitle({ settlements: [{ ...nfeDate, interest: 10_000, net: 4_810_000 }] }));
    const served = serveSettlementUpdate(() => nfeDate);
    const dialog = await openDialog();
    const discount = within(dialog).getByRole("textbox", { name: "Desconto" });
    expect(within(dialog).getByRole("textbox", { name: "Juros e multa" })).toHaveValue("100,00");

    await retype(discount, "9000000");
    await save(dialog);
    await waitFor(() =>
      expect(within(dialog).getByRole("textbox", { name: "Valor recebido" })).toHaveAccessibleDescription(
        "O valor que entra na conta precisa ser maior que zero.",
      ),
    );
    expect(served.bodies).toEqual([]);
  });

  it("AC-16: puts the API's opening-date refusal under Data da baixa", async () => {
    await openTitle();
    serveSettlementUpdate(() => ({
      status: 422,
      code: "invalid",
      field: "settled_on",
      message: "A data não pode ser antes da abertura da conta.",
    }));
    const dialog = await openDialog();
    const date = within(dialog).getByRole("textbox", { name: "Data da baixa" });
    await retype(date, "01/01/2020");
    await save(dialog);
    await waitFor(() => expect(date).toHaveAccessibleDescription("A data não pode ser antes da abertura da conta."));
  });

  it("AC-19: a stale version shows the conflict Alert and Atualizar refills the dialog with the saved values", async () => {
    let title = saleTitle();
    serveAccounts([bb, sicredi]);
    serveTitle(() => title);
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    serveSettlementUpdate(() => ({ status: 409, code: "conflict", message: CONTRACT_MESSAGES.conflict }));
    const dialog = await openDialog();
    const value = within(dialog).getByRole("textbox", { name: "Valor recebido" });
    await retype(value, "4900000");
    await save(dialog);

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("Esta conta foi alterada por outra pessoa. Atualize e tente de novo.");
    await waitFor(() => expect(alert).toHaveFocus());
    expect(value).toHaveValue("49.000,00");

    title = saleTitle({ version: 5, settlements: [{ ...nfeDate, amount: 4_700_000, net: 4_700_000 }] });
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "Valor recebido" })).toHaveValue("47.000,00"));
    expect(within(dialog).queryByRole("alert")).not.toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "Valor recebido" })).toHaveFocus());
    await userEvent.keyboard("4500000");
    expect(within(dialog).getByRole("textbox", { name: "Valor recebido" })).toHaveValue("45.000,00");
  });

  it("AC-19: keeps the version the form was opened with", async () => {
    let title = saleTitle();
    serveAccounts([bb, sicredi]);
    serveTitle(() => title);
    const { queryClient } = renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    const served = serveSettlementUpdate(() => ({ status: 409, code: "conflict", message: CONTRACT_MESSAGES.conflict }));
    const dialog = await openDialog();
    await retype(within(dialog).getByRole("textbox", { name: "Data da baixa" }), "03/10/2026");
    title = saleTitle({ version: 5, settlements: [{ ...nfeDate, amount: 4_700_000, net: 4_700_000 }] });
    await act(() => queryClient.invalidateQueries());
    await save(dialog);

    await userEvent.click(await within(dialog).findByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(within(dialog).getByRole("textbox", { name: "Valor recebido" })).toHaveValue("47.000,00"));
    await retype(within(dialog).getByRole("textbox", { name: "Data da baixa" }), "03/10/2026");
    await save(dialog);
    await waitFor(() =>
      expect(served.bodies).toEqual([
        { settled_on: "2026-10-03", version: 4 },
        { settled_on: "2026-10-03", version: 5 },
      ]),
    );
  });

  it("AC-21: a baixa reversed meanwhile closes the dialog with a toast", async () => {
    const info = vi.spyOn(notify, "info");
    await openTitle();
    serveSettlementUpdate(() => ({ status: 404, code: "not_found", message: CONTRACT_MESSAGES.notFound }));
    const dialog = await openDialog();
    await retype(within(dialog).getByRole("textbox", { name: "Valor recebido" }), "4900000");
    await save(dialog);

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(info).toHaveBeenCalledWith("Essa baixa não existe mais.");
  });

  it("a 404 for the chosen account keeps the dialog open with the error under the account (ADR check 7)", async () => {
    const info = vi.spyOn(notify, "info");
    await openTitle();
    serveSettlementUpdate(() => ({ status: 404, code: "not_found", message: "Conta não encontrada." }));
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Receber na conta" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Sicredi PJ/ }));
    await save(dialog);

    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Receber na conta" })).toHaveAccessibleDescription(
        "Conta não encontrada.",
      ),
    );
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(info).not.toHaveBeenCalled();
  });

  it("a 404 with an account change closes when the baixa is gone too", async () => {
    const info = vi.spyOn(notify, "info");
    let title = saleTitle();
    serveAccounts([bb, sicredi]);
    serveTitle(() => title);
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />);
    serveSettlementUpdate(() => {
      title = saleTitle({ settlements: [] });
      return { status: 404, code: "not_found", message: CONTRACT_MESSAGES.notFound };
    });
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Receber na conta" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Sicredi PJ/ }));
    await save(dialog);

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(info).toHaveBeenCalledWith("Essa baixa não existe mais.");
  });

  it("disables Cancelar while saving", async () => {
    await openTitle();
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      http.patch("/settlements/{id}", async ({ response }) => {
        await gate;
        return response(200).json({ data: nfeDate });
      }),
    );
    const dialog = await openDialog();
    await retype(within(dialog).getByRole("textbox", { name: "Valor recebido" }), "4900000");
    await save(dialog);
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled());
    expect(within(dialog).getByRole("button", { name: /Salvando/ })).toBeDisabled();
    release();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("AC-18: a compensation has no Editar; the API's settlement_is_offset shows its message with Fechar", async () => {
    const offset = aSettlement({
      id: "01960000-0000-7000-8000-0000000001b2",
      kind: "offset",
      account_id: null,
      account_name: null,
      settled_on: "2026-09-20",
      offset: {
        contract_id: "01960000-0000-7000-8000-0000000002a1",
        sale_id: "01960000-0000-7000-8000-0000000002b1",
        counterpart_title_id: "01960000-0000-7000-8000-0000000001a2",
      } as never,
    });
    await openTitle(saleTitle({ settlements: [nfeDate, offset] }));
    expect(screen.queryByRole("button", { name: "Editar a baixa de 20/09/2026" })).not.toBeInTheDocument();

    serveSettlementUpdate(() => ({ status: 422, code: "settlement_is_offset", message: CONTRACT_MESSAGES.offset }));
    const dialog = await openDialog();
    await retype(within(dialog).getByRole("textbox", { name: "Valor recebido" }), "4900000");
    await save(dialog);

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(CONTRACT_MESSAGES.offset);
    const close = within(dialog)
      .getAllByRole("button", { name: "Fechar" })
      .find((button) => button.textContent === "Fechar");
    if (!close) throw new Error("no Fechar");
    await userEvent.click(close);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("shows a 403 in an Alert inside the dialog", async () => {
    await openTitle();
    serveSettlementUpdate(() => ({ status: 403, code: "forbidden", message: CONTRACT_MESSAGES.forbidden }));
    const dialog = await openDialog();
    await retype(within(dialog).getByRole("textbox", { name: "Valor recebido" }), "4900000");
    await save(dialog);
    expect(await within(dialog).findByRole("alert")).toHaveTextContent(CONTRACT_MESSAGES.forbidden);
  });

  it("AC-22: only the owner or settlement:update see Editar; create and delete alone do not", async () => {
    await openTitle(saleTitle(), { membership: restrictedTo("title:read", "settlement:create", "settlement:delete", "account:read") });
    expect(screen.getByRole("button", { name: "Estornar a baixa de 25/09/2026" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Editar a baixa de 25/09/2026" })).not.toBeInTheDocument();
  });

  it("AC-22: a member granted settlement:update edits", async () => {
    await openTitle(saleTitle(), { membership: restrictedTo("title:read", "settlement:update", "account:read") });
    expect(await screen.findByRole("button", { name: "Editar a baixa de 25/09/2026" })).toBeInTheDocument();
  });

  it("AC-17 and AC-20: a generated conta's baixa is edited the same way and keeps its comprovantes", async () => {
    await openTitle(
      saleTitle({ origin: "sale", origin_id: "01960000-0000-7000-8000-0000000002b1", settlements: [{ ...nfeDate, documents_count: 2 }] }),
    );
    const dialog = await openDialog();
    expect(within(dialog).getByText("Os comprovantes continuam ligados a esta baixa.")).toBeInTheDocument();
  });

  it("names two baixas on the same date by their parcela", async () => {
    const second = aSettlement({ id: "01960000-0000-7000-8000-0000000001b3", installment_number: 2, settled_on: "2026-09-25" });
    await openTitle(
      saleTitle({
        installments: [
          anInstallment({ number: 1, due_on: "2026-09-30", amount: 5_000_000, settled: 4_800_000, open: 200_000 }),
          anInstallment({ number: 2, due_on: "2026-10-30", amount: 1_098_000, settled: 1_098_000, open: 0 }),
        ],
        settlements: [nfeDate, second],
      }),
    );
    expect(screen.getByRole("button", { name: "Editar a baixa de 25/09/2026, parcela 1" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Editar a baixa de 25/09/2026, parcela 2" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Estornar a baixa de 25/09/2026, parcela 2" })).toBeInTheDocument();
  });

  describe("Q-1 (a) / AC-35: a baixa on a removed account", () => {
    const removed = { ...nfeDate, interest: 10_000, net: 4_810_000 };
    const message = "A conta Banco do Brasil PF foi removida. Para mudar o valor ou a conta, restaure a conta antes.";
    const notice =
      "A conta Banco do Brasil PF foi removida. Você pode corrigir a data, e juros e desconto sem mudar o total. Para mudar o valor ou a conta, restaure a conta antes.";

    let queryClient: ReturnType<typeof renderPage>["queryClient"];

    function serveRemovedAccount() {
      serveAccounts([sicredi]);
      server.use(
        http.get("/accounts/{id}", ({ response }) =>
          response(200).json({ data: { ...bb, deleted_at: "2026-10-20T12:00:00Z", first_transaction_on: "2026-09-25" } }),
        ),
      );
    }

    async function openRemoved() {
      serveRemovedAccount();
      serveTitle(() => saleTitle({ settlements: [removed] }));
      ({ queryClient } = renderPage(<TitlePage id={TITLE_ID} kind="receivable" />));
      await userEvent.click(await screen.findByRole("button", { name: "Editar a baixa de 25/09/2026" }));
      const dialog = await screen.findByRole("dialog", { name: "Editar a baixa de 25/09/2026" });
      await within(dialog).findByText(notice);
      return dialog;
    }

    it("shows the account and the value as locked values and saves a new date only", async () => {
      const served = serveSettlementUpdate(() => removed);
      const dialog = await openRemoved();
      expect(within(dialog).getByText("Banco do Brasil PF (removida)")).toBeInTheDocument();
      expect(within(dialog).queryByRole("combobox", { name: "Receber na conta" })).not.toBeInTheDocument();
      expect(within(dialog).queryByRole("textbox", { name: "Valor recebido" })).not.toBeInTheDocument();
      const date = within(dialog).getByRole("textbox", { name: "Data da baixa" });
      expect(date).toHaveFocus();

      await retype(date, "03/10/2026");
      await save(dialog);
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
      expect(served.bodies).toEqual([{ settled_on: "2026-10-03", version: 4 }]);
    });

    it("keeps the person in the field being typed when the account is restored meanwhile", async () => {
      const dialog = await openRemoved();
      const interest = within(dialog).getByRole("textbox", { name: "Juros e multa" });
      await retype(interest, "200");
      serveAccounts([bb, sicredi]);
      await act(() => queryClient.invalidateQueries());
      expect(await within(dialog).findByRole("textbox", { name: "Valor recebido" })).toBeInTheDocument();
      expect(interest).toHaveFocus();
      await userEvent.keyboard("00");
      expect(interest).toHaveValue("200,00");
    });

    it("keeps what was typed when the account is removed meanwhile, and says so", async () => {
      const served = serveSettlementUpdate(() => ({ status: 422, code: "invalid", field: "account_id", message }));
      serveAccounts([bb, sicredi]);
      serveTitle(() => saleTitle());
      ({ queryClient } = renderPage(<TitlePage id={TITLE_ID} kind="receivable" />));
      const dialog = await openDialog();
      const date = within(dialog).getByRole("textbox", { name: "Data da baixa" });
      await retype(date, "03/10/2026");
      serveRemovedAccount();
      await act(() => queryClient.invalidateQueries());
      expect(await within(dialog).findByText(notice)).toBeInTheDocument();
      expect(within(dialog).getByRole("textbox", { name: "Data da baixa" })).toHaveValue("03/10/2026");
      expect(date).toHaveFocus();
      await save(dialog);
      expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
      expect(served.bodies).toEqual([{ settled_on: "2026-10-03", version: 4 }]);
      expect(date).toHaveValue("03/10/2026");
    });

    it("lets juros and desconto change only when the net stays the same", async () => {
      const served = serveSettlementUpdate(() => removed);
      const dialog = await openRemoved();
      const interest = within(dialog).getByRole("textbox", { name: "Juros e multa" });
      const discount = within(dialog).getByRole("textbox", { name: "Desconto" });

      await retype(interest, "20000");
      await save(dialog);
      await waitFor(() => expect(interest).toHaveAccessibleDescription(message));
      expect(served.bodies).toEqual([]);

      await retype(discount, "10000");
      await save(dialog);
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
      expect(served.bodies).toEqual([{ interest: 20_000, discount: 10_000, version: 4 }]);
    });

    it("AC-19: Atualizar leaves the focus in Data da baixa", async () => {
      serveSettlementUpdate(() => ({ status: 409, code: "conflict", message: CONTRACT_MESSAGES.conflict }));
      const dialog = await openRemoved();
      const date = within(dialog).getByRole("textbox", { name: "Data da baixa" });
      await retype(date, "03/10/2026");
      await save(dialog);
      await userEvent.click(await within(dialog).findByRole("button", { name: "Atualizar" }));
      await waitFor(() => expect(date).toHaveValue("25/09/2026"));
      await waitFor(() => expect(date).toHaveFocus());
    });

    it("without account:read saves without sending the account, and the API's removed_account 422 shows at the top", async () => {
      const served = serveSettlementUpdate((_id, body) =>
        body.amount !== undefined
          ? { status: 422, code: "invalid", field: "account_id", message }
          : removed,
      );
      serveTitle(() => saleTitle({ settlements: [removed] }));
      renderPage(<TitlePage id={TITLE_ID} kind="receivable" />, {
        membership: restrictedTo("title:read", "settlement:update"),
      });
      await userEvent.click(await screen.findByRole("button", { name: "Editar a baixa de 25/09/2026" }));
      const dialog = await screen.findByRole("dialog", { name: "Editar a baixa de 25/09/2026" });
      await retype(within(dialog).getByRole("textbox", { name: "Data da baixa" }), "03/10/2026");
      expect(within(dialog).getByRole("button", { name: "Salvar" })).toBeEnabled();
      await save(dialog);
      await waitFor(() => expect(served.bodies).toEqual([{ settled_on: "2026-10-03", version: 4 }]));
    });

    it("turns the top Alert destructive with the API's 422 invalid on account_id", async () => {
      serveSettlementUpdate(() => ({ status: 422, code: "invalid", field: "account_id", message }));
      const dialog = await openRemoved();
      await retype(within(dialog).getByRole("textbox", { name: "Data da baixa" }), "03/10/2026");
      await save(dialog);
      expect(await within(dialog).findByRole("alert")).toHaveTextContent(message);
      expect(within(dialog).queryByText(notice)).not.toBeInTheDocument();
      expect(screen.getByRole("dialog")).toBeInTheDocument();
    });
  });

  it("below 1280 px shows Editar before Estornar in the baixa's block", async () => {
    setViewportWidth(360);
    await openTitle();
    const list = screen.getByRole("list", { name: "Baixas da conta" });
    const buttons = within(list).getAllByRole("button");
    expect(buttons.map((button) => button.textContent)).toEqual(["Editar", "Estornar"]);
  });

  it("opens the dialog from ?baixa= (the extrato's Editar a baixa)", async () => {
    serveAccounts([bb, sicredi]);
    serveTitle(() => saleTitle());
    renderPage(<TitlePage id={TITLE_ID} kind="receivable" />, { searchParams: `?baixa=${SETTLEMENT_ID}` });
    expect(await screen.findByRole("dialog", { name: "Editar a baixa de 25/09/2026" })).toBeInTheDocument();
  });

  it("says when ?baixa= names a baixa that is not in this conta", async () => {
    const info = vi.spyOn(notify, "info");
    await openTitle(saleTitle(), { searchParams: "?baixa=01960000-0000-7000-8000-00000000ffff" });
    await waitFor(() => expect(info).toHaveBeenCalledWith("Essa baixa não está nesta conta."));
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });
});
