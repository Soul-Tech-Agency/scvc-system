import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http as rawHttp, HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aDocument, serveDocuments } from "@/test/finance-documents/factories";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { TitleDetail } from "../api/titles";
import {
  ACCOUNT_ID,
  CASH_ID,
  DEBIT_CARD_ID,
  SETTLEMENT_ID,
  TITLE_ID,
  aCashBox,
  aDebitCard,
  aSettlement,
  aTitle,
  anAccount,
  anInstallment,
} from "../test/factories";
import { renderPage, serveAccounts, serveCards, serveTitle } from "../test/helpers";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 5_000 });

const NEW_ID = "01960000-0000-7000-8000-0000000001b9";
const bank = anAccount({ name: "Banco Exemplo" });
const other = aCashBox({ name: "Outro banco", kind: "bank", bank: { bank_code: "001", branch: "1", number: "2" } });
const paid = aSettlement({
  account_id: ACCOUNT_ID,
  account_name: "Banco Exemplo",
  amount: 4_800_000,
  interest: 10_000,
  net: 4_810_000,
  settled_on: "2026-09-25",
  adjustment_reason: "Atraso",
});

function bill(overrides: Partial<TitleDetail> = {}) {
  return aTitle({
    kind: "payable",
    description: "Compra de insumos",
    amount: 5_000_000,
    settled_amount: 4_800_000,
    open_amount: 200_000,
    status: "partial",
    has_settlements: true,
    version: 4,
    installments: [
      anInstallment({ number: 1, amount: 5_000_000, settled: 4_800_000, open: 200_000, status: "partial" }),
    ],
    settlements: [paid],
    ...overrides,
  });
}

const reopened = bill({
  settled_amount: 0,
  open_amount: 5_000_000,
  status: "open",
  has_settlements: false,
  version: 5,
  installments: [anInstallment({ number: 1, amount: 5_000_000, settled: 0, open: 5_000_000, status: "open" })],
  settlements: [],
});

function serve(title = bill()) {
  const calls: { reversed: unknown[]; registered: unknown[] } = { reversed: [], registered: [] };
  serveAccounts([bank, other]);
  serveTitle(() => (calls.reversed.length > 0 ? reopened : title));
  server.use(
    http.delete("/settlements/{id}", async ({ params, request, response }) => {
      calls.reversed.push([params.id, await request.json()]);
      return response(200).json({ data: paid });
    }),
    http.post("/settlements", async ({ request, response }) => {
      calls.registered.push(await request.json());
      return response(201).json({ data: aSettlement({ id: NEW_ID }) });
    }),
  );
  return calls;
}

function show(options: Parameters<typeof renderPage>[1] = {}) {
  return renderPage(<TitlePage id={TITLE_ID} kind="payable" />, options);
}

async function reverse() {
  await userEvent.click(await screen.findByRole("button", { name: "Corrigir a baixa de 25/09/2026" }));
  const confirm = await screen.findByRole("alertdialog", { name: "Estornar a baixa de 25/09/2026 e lançar de novo?" });
  await userEvent.type(within(confirm).getByRole("textbox", { name: "Motivo do estorno" }), "Data errada");
  await userEvent.click(within(confirm).getByRole("button", { name: "Estornar e lançar de novo" }));
}

async function reverseAndOpen() {
  await reverse();
  const dialog = await screen.findByRole("dialog", { name: "Dar baixa em Compra de insumos" });
  await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  return dialog;
}

const register = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

describe("Estornar e lançar de novo", () => {
  it("reverses with the reason, opens the new payment filled as the old one and registers it", async () => {
    const calls = serve();
    show();
    const dialog = await reverseAndOpen();
    expect(calls).toEqual({ reversed: [[SETTLEMENT_ID, { reason: "Data errada", to_correct: true }]], registered: [] });
    expect(
      within(dialog).getByText(
        "A baixa de 25/09/2026 já foi estornada. Enquanto você não registrar a nova, a conta fica em aberto.",
      ),
    ).toBeInTheDocument();
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Pagar com" })).toHaveTextContent("Banco Exemplo"),
    );
    expect(within(dialog).getByRole("textbox", { name: "Valor pago" })).toHaveValue("48.000,00");
    expect(within(dialog).getByRole("textbox", { name: "Juros e multa" })).toHaveValue("100,00");
    const date = within(dialog).getByRole("textbox", { name: "Data da baixa" });
    expect(date).toHaveValue("25/09/2026");
    await userEvent.clear(date);
    await userEvent.type(date, "28/09/2026");
    await register(dialog);

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(calls.registered).toEqual([
      {
        title_id: TITLE_ID,
        installment_number: 1,
        account_id: ACCOUNT_ID,
        adjustment_reason: "Atraso",
        amount: 4_800_000,
        interest: 10_000,
        discount: 0,
        settled_on: "2026-09-28",
        version: 5,
      },
    ]);
  });

  it("is not offered on the bill of an undone operation, nor by its address", async () => {
    const calls = serve(bill({ origin: "purchase", origin_status: "reverted" }));
    const info = vi.spyOn(notify, "info");
    show({ searchParams: `?baixa=${SETTLEMENT_ID}` });
    await waitFor(() =>
      expect(info).toHaveBeenCalledWith("A operação desta conta foi desfeita: a baixa não pode ser corrigida, só estornada."),
    );
    expect(screen.getByRole("button", { name: "Estornar a baixa de 25/09/2026" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Corrigir a baixa de 25/09/2026" })).not.toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(calls).toEqual({ reversed: [], registered: [] });
  });

  it("opens no new payment when the operation was undone since the page was read", async () => {
    const message = "A operação desta conta foi desfeita, então a baixa não pode ser corrigida.";
    serve();
    server.use(
      http.delete("/settlements/{id}", ({ response }) =>
        response(422).json(errorBody("correction_of_undone_operation", message)),
      ),
    );
    show();
    await reverse();
    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("stays on the bill of an undone sale, which does not close", async () => {
    serve(bill({ origin: "sale", origin_status: "reverted" }));
    show();
    expect(await screen.findByRole("button", { name: "Corrigir a baixa de 25/09/2026" })).toBeInTheDocument();
  });

  it("leaves the conta em aberto when the new payment is given up", async () => {
    const calls = serve();
    show();
    const dialog = await reverseAndOpen();
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(calls.registered).toEqual([]);
    expect(await screen.findByText("Nenhuma baixa nesta conta.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Parcelas" })).toHaveFocus());
  });

  it("opens no new payment when the reversal is refused", async () => {
    serve();
    server.use(
      http.delete("/settlements/{id}", ({ response }) =>
        response(422).json(errorBody("period_closed", "Setembro de 2026 está fechado.")),
      ),
    );
    show();
    await reverse();
    expect(await screen.findByRole("alert")).toHaveTextContent("Setembro de 2026 está fechado.");
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("fills the debit card of the old payment", async () => {
    const card = { id: DEBIT_CARD_ID, name: "Cartão da oficina", kind: "debit" };
    serve(bill({ settlements: [{ ...paid, card }] }));
    serveCards([aDebitCard()]);
    show();
    const dialog = await reverseAndOpen();
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Pagar com" })).toHaveTextContent("Cartão da oficina"),
    );
  });

  it("asks for the account again when the old one was removed", async () => {
    const calls = serve(bill({ settlements: [{ ...paid, account_id: CASH_ID, account_name: "Outro banco" }] }));
    serveAccounts([bank]);
    show();
    const dialog = await reverseAndOpen();
    await waitFor(() =>
      expect(within(dialog).getByRole("combobox", { name: "Pagar com" })).not.toHaveTextContent("Banco Exemplo"),
    );
    await register(dialog);
    expect(calls.registered).toEqual([]);
  });

  describe("the comprovante of the old payment", () => {
    function withProof(status: 200 | 500 = 200) {
      const linked: unknown[] = [];
      const calls = serve(bill({ settlements: [{ ...paid, documents_count: 1 } as TitleDetail["settlements"][number]] }));
      serveDocuments(() => ({
        own: [],
        settlements: [
          { settlement_id: SETTLEMENT_ID, reversed: true, kind: "payment", net: 4_810_000, offset: null, documents: [aDocument({ id: "doc1" })] },
        ],
        by_type: {},
      }));
      server.use(
        rawHttp.post(`${API_URL}/documents/:id/links`, async ({ params, request }) => {
          linked.push([params.id, await request.json()]);
          return status === 200
            ? HttpResponse.json({ data: aDocument({ id: "doc1" }) })
            : HttpResponse.json(errorBody("internal", "Erro interno."), { status });
        }),
      );
      return { calls, linked };
    }
    const offer = "Anexar à nova baixa o comprovante da baixa estornada";

    it("is attached to the new one too", async () => {
      const { linked } = withProof();
      show();
      const dialog = await reverseAndOpen();
      expect(await within(dialog).findByRole("checkbox", { name: offer })).toBeChecked();
      await register(dialog);
      await waitFor(() => expect(linked).toEqual([["doc1", { links: [{ target: "settlement", id: NEW_ID }] }]]));
    });

    it("stays only on the old one when the person says so", async () => {
      const { calls, linked } = withProof();
      show();
      const dialog = await reverseAndOpen();
      await userEvent.click(await within(dialog).findByRole("checkbox", { name: offer }));
      await register(dialog);
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
      expect(calls.registered).toHaveLength(1);
      expect(linked).toEqual([]);
    });

    it("keeps the new payment and says so when it cannot be attached", async () => {
      const { calls } = withProof(500);
      const said = vi.spyOn(notify, "error");
      show();
      const dialog = await reverseAndOpen();
      await within(dialog).findByRole("checkbox", { name: offer });
      await register(dialog);
      await waitFor(() =>
        expect(said).toHaveBeenCalledWith(
          "A baixa foi registrada, mas o comprovante anterior não foi anexado a ela. Anexe na conta.",
        ),
      );
      expect(calls.registered).toHaveLength(1);
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    });
  });

  it("needs both permissions: to reverse and to pay", async () => {
    serve();
    show({ membership: restrictedTo("title:read", "settlement:delete", "settlement:update", "account:read") });
    expect(await screen.findByRole("button", { name: "Estornar a baixa de 25/09/2026" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Corrigir a baixa/ })).not.toBeInTheDocument();
  });

  it("does not offer it for a compensation", async () => {
    const offset = aSettlement({
      kind: "offset",
      account_id: null,
      account_name: null,
      settled_on: "2026-09-25",
      offset: {
        contract_id: "01960000-0000-7000-8000-0000000002a1",
        sale_id: "01960000-0000-7000-8000-0000000002b1",
        counterpart_title_id: "01960000-0000-7000-8000-0000000001a2",
      } as never,
    });
    serve(bill({ settlements: [offset] }));
    show();
    await screen.findByRole("heading", { level: 2, name: "Baixas" });
    expect(screen.queryByRole("button", { name: /Corrigir a baixa/ })).not.toBeInTheDocument();
  });

  it("names two payments of the same date by their parcela", async () => {
    const second = { ...paid, id: NEW_ID, installment_number: 2 };
    serve(bill({ settlements: [paid, second] }));
    show();
    expect(await screen.findByRole("button", { name: "Corrigir a baixa de 25/09/2026, parcela 1" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Corrigir a baixa de 25/09/2026, parcela 2" })).toBeInTheDocument();
  });

  it("shows Corrigir before Estornar on a phone", async () => {
    setViewportWidth(360);
    serve();
    show();
    const list = await screen.findByRole("list", { name: "Baixas da conta" });
    expect(within(list).getAllByRole("button").map((button) => button.textContent)).toEqual(["Corrigir", "Estornar"]);
  });

  it("opens from the extrato (?baixa=)", async () => {
    serve();
    show({ searchParams: `?baixa=${SETTLEMENT_ID}` });
    expect(
      await screen.findByRole("alertdialog", { name: "Estornar a baixa de 25/09/2026 e lançar de novo?" }),
    ).toBeInTheDocument();
  });

  it("says when ?baixa= names a payment that is not of this conta", async () => {
    const info = vi.spyOn(notify, "info");
    serve();
    show({ searchParams: "?baixa=01960000-0000-7000-8000-00000000ffff" });
    await waitFor(() => expect(info).toHaveBeenCalledWith("Essa baixa não está nesta conta."));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });
});
