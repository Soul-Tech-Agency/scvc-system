import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { aHarvest, aPartner, aProduct, aStockBalance, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import {
  CONTRACT_ID,
  HARVEST_ID,
  PRODUCER_ID,
  PURCHASE_ID,
  SOY_ID,
  aBoardPrice,
  aContract,
  aPurchase,
  sacks,
} from "../test/factories";
import {
  answerNote,
  renderPage,
  serveBoardPrices,
  serveContract,
  serveContracts,
  serveHarvests,
  servePartners,
  serveProducts,
} from "../test/helpers";
import { PurchaseFormPage } from "./purchase-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const TITLE = "O saldo do produtor vai ficar negativo";
const GRAIN = "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.";

const producer = aPartner({ id: PRODUCER_ID, name: "João da Silva", types: ["producer"] });
const fixation = aContract({
  partner_name: "Ana",
  pricing: "to_be_fixed",
  price_per_sack: null,
  premium: 100,
  payment_modality: "on_fixation",
  payment_term_days: 10,
});

type Sent = Record<string, unknown>;
type Answer = { status: 201 } | { status: 409 | 422; code: string; message: string };

const created: Answer = { status: 201 };

function setup({ confirmed = created, held }: { confirmed?: Answer; held?: Promise<void> } = {}) {
  servePartners([producer]);
  serveProducts([aProduct({ id: SOY_ID })]);
  serveHarvests([aHarvest({ id: HARVEST_ID })]);
  serveBoardPrices(() => [aBoardPrice({ effective_at: `${todayInBrasilia()}T11:00:00Z`, price_per_sack: 12_000 })]);
  serveContracts(() => [fixation]);
  serveContract((id) => (id === fixation.id ? fixation : null));
  const sent: Sent[] = [];
  server.use(
    http.get("/stock-balances", ({ response }) =>
      response(200).json({
        data: [aStockBalance({ owner_id: PRODUCER_ID, harvest_id: HARVEST_ID, quantity: sacks(10) })],
        meta: { page: 1, per_page: 100, total: 1 },
      }),
    ),
    http.post("/purchases", async ({ request, response }) => {
      const body = (await request.json()) as Sent;
      sent.push(body);
      if (body.confirm_negative_balance !== true) {
        return response(422).json(errorBody("negative_balance_unconfirmed", GRAIN));
      }
      if (held) await held;
      if (confirmed.status === 201) {
        return response(201).json({
          negative_balances: [],
          data: aPurchase({ stock_movement_id: null }),
        });
      }
      return response(confirmed.status).json(errorBody(confirmed.code, confirmed.message));
    }),
  );
  return sent;
}

const quantityBox = () => screen.getByRole("textbox", { name: "Quantidade" });
const dialog = () => screen.findByRole("alertdialog", { name: TITLE });

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

async function sendPurchase() {
  renderPage(<PurchaseFormPage />);
  await choose("Produtor", "João da Silva");
  await choose("Produto", "Soja");
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
  await userEvent.type(quantityBox(), "200");
  await screen.findByText(/^Lousa usada: R\$/);
  await answerNote();
  await userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));
}

describe("PurchaseFormPage — confirm before a producer's balance goes negative (AC-3, AC-3a)", () => {
  beforeEach(() => resetNavigation());

  it("asks with the API's message, focuses Voltar, and resends the same body confirmed", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const sent = setup();

    await sendPurchase();

    const confirm = await dialog();
    expect(within(confirm).getByText(GRAIN)).toBeInTheDocument();
    expect(within(confirm).getByText("Lançar assim? Depois, faça uma transferência para ele.")).toBeInTheDocument();
    await waitFor(() => expect(within(confirm).getByRole("button", { name: "Voltar" })).toHaveFocus());
    expect(sent).toHaveLength(1);
    expect(sent[0]).not.toHaveProperty("confirm_negative_balance");

    await userEvent.click(within(confirm).getByRole("button", { name: "Lançar assim" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/comercial/compras/${PURCHASE_ID}`));
    expect(sent).toHaveLength(2);
    expect(sent[1]).toEqual({ ...sent[0], confirm_negative_balance: true });
    expect(success).toHaveBeenCalledWith("Compra registrada.");
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it.each([
    ["Voltar", () => userEvent.click(screen.getByRole("button", { name: "Voltar" }))],
    ["Esc", () => userEvent.keyboard("{Escape}")],
  ])("%s closes, keeps the form as typed, sends nothing, and focuses Quantidade", async (_, close) => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const sent = setup();

    await sendPurchase();
    await dialog();
    await close();

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(quantityBox()).toHaveFocus());
    expect(quantityBox()).toHaveValue("200");
    expect(quantityBox()).not.toHaveAttribute("aria-invalid", "true");
    expect(screen.queryByText(GRAIN)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Registrar compra" })).toBeEnabled();
    expect(sent).toHaveLength(1);
    expect(error).not.toHaveBeenCalled();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows Lançando… with both buttons disabled while the confirmed request runs, and sends it once", async () => {
    let release = () => {};
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    const sent = setup({ held });

    await sendPurchase();
    const confirm = await dialog();
    await userEvent.click(within(confirm).getByRole("button", { name: "Lançar assim" }));

    expect(await within(confirm).findByRole("button", { name: /Lançando…/ })).toBeDisabled();
    expect(within(confirm).getByRole("button", { name: "Voltar" })).toBeDisabled();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("alertdialog", { name: TITLE })).toBeInTheDocument();
    release();

    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/comercial/compras/${PURCHASE_ID}`));
    expect(sent).toHaveLength(2);
  });

  it("closes the dialog on another error of the confirmed request and shows it where the form does", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    setup({ confirmed: { status: 409, code: "conflict", message: "Dois registros ao mesmo tempo. Tente de novo." } });

    await sendPurchase();
    await userEvent.click(within(await dialog()).getByRole("button", { name: "Lançar assim" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Dois registros ao mesmo tempo. Tente de novo."));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(quantityBox()).toHaveValue("200");
    expect(screen.getByRole("button", { name: "Registrar compra" })).toBeEnabled();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("puts a confirmed request's insufficient_stock under Quantidade", async () => {
    setup({ confirmed: { status: 422, code: "insufficient_stock", message: "Saldo insuficiente." } });

    await sendPurchase();
    await userEvent.click(within(await dialog()).getByRole("button", { name: "Lançar assim" }));

    expect(await screen.findByText("Saldo insuficiente.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await waitFor(() => expect(quantityBox()).toHaveFocus());
  });

  it("leaves other 422s as they were, with no dialog", async () => {
    setup();
    server.use(
      http.post("/purchases", ({ response }) =>
        response(422).json(errorBody("insufficient_stock", "Saldo insuficiente.")),
      ),
    );

    await sendPurchase();

    expect(await screen.findByText("Saldo insuficiente.")).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("confirms a fixation of a purchase contract the same way", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const sent = setup();
    renderPage(<PurchaseFormPage />, { searchParams: `?contrato=${CONTRACT_ID}` });
    await waitFor(() => expect(quantityBox()).toHaveFocus());
    await userEvent.type(quantityBox(), "200");
    await screen.findByText(/^Lousa usada: R\$/);
    await answerNote();
    await userEvent.click(screen.getByRole("button", { name: "Registrar fixação" }));

    await userEvent.click(within(await dialog()).getByRole("button", { name: "Lançar assim" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Fixação registrada."));
    expect(sent).toHaveLength(2);
    expect(sent[0]).toMatchObject({ contract: { contract_id: CONTRACT_ID } });
    expect(sent[1]).toEqual({ ...sent[0], confirm_negative_balance: true });
  });
});
