import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { resetNavigation, setLocation } from "@/test/navigation";

import { aChoice, aListItem, anApproval, aRequest, quoting } from "../test/factories";
import { http as mswHttp, HttpResponse } from "msw";

import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import {
  BUYER,
  errorJson,
  member,
  renderPage,
  serveList,
  serveMe,
  serveNames,
  servePost,
  serveRequest,
  serveSettings,
} from "../test/helpers";
import { EditPurchaseRequestPage } from "./purchase-request-form";
import { PurchaseRequestPage } from "./purchase-request-page";
import { PurchaseRequestsPage } from "./purchase-requests-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const OWNER_LIKE = member([
  ...BUYER.permissions,
  "purchase_approval:create",
]);

async function expectDialogClean(name: string | RegExp, role: "dialog" | "alertdialog" = "dialog") {
  const dialog = await screen.findByRole(role, { name });
  expect(dialog).toContainElement(document.activeElement as HTMLElement);
  expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  return dialog;
}

async function openOnPage(request: ReturnType<typeof aRequest>, approval: boolean, button: string) {
  serveSettings(approval);
  serveRequest(request);
  const user = userEvent.setup();
  renderPage(<PurchaseRequestPage id="request-12" />, { membership: OWNER_LIKE });
  await user.click(await screen.findByRole("button", { name: button }));
  return user;
}

describe("procurement dialogs, accessibility", () => {
  beforeEach(() => {
    resetNavigation();
    setViewportWidth(1280);
    serveMe();
    serveNames();
  });

  it("face Marcar compra (not the cheapest) has no serious axe violation and focuses the reason", async () => {
    await openOnPage(quoting(), false, "Marcar compra na Loja C");
    const dialog = await expectDialogClean("Marcar compra na Loja C?");
    expect(within(dialog).getByRole("textbox", { name: "Por que não escolheu o menor preço?" })).toHaveFocus();
    expect(within(dialog).getByRole("textbox", { name: "Por que não escolheu o menor preço?" })).toHaveAccessibleDescription(
      /Esta não é a loja de menor preço/,
    );
  });

  it("face Escolher loja (cheapest) has no serious axe violation and focuses the confirm button", async () => {
    await openOnPage(quoting(), true, "Escolher a Loja B");
    const dialog = await expectDialogClean("Escolher a Loja B?");
    expect(within(dialog).getByRole("button", { name: "Escolher loja" })).toHaveFocus();
    expect(within(dialog).queryByRole("textbox")).not.toBeInTheDocument();
  });

  it("face Marcar compra, loja aprovada has no serious axe violation", async () => {
    await openOnPage(quoting({ status: "approved", choice: aChoice(), approval: anApproval() }), true, "Marcar compra");
    const dialog = await expectDialogClean("Marcar compra na Loja C?");
    expect(within(dialog).getByText(/Aprovada por Marco em/)).toBeInTheDocument();
    expect(within(dialog).queryByRole("textbox", { name: /menor preço/ })).not.toBeInTheDocument();
  });

  it("face Marcar compra sem cotação has no serious axe violation and ties the value helper", async () => {
    await openOnPage(aRequest(), false, "Marcar compra sem cotação");
    const dialog = await expectDialogClean("Marcar compra sem cotação");
    expect(within(dialog).getByRole("combobox", { name: "Loja" })).toHaveFocus();
    expect(within(dialog).getByRole("textbox", { name: "Valor da compra" })).toHaveAccessibleDescription(
      "O valor de toda a compra, não o preço de uma unidade.",
    );
  });

  it("face Escolher loja sem cotação has no serious axe violation", async () => {
    await openOnPage(aRequest(), true, "Escolher loja sem cotação");
    const dialog = await expectDialogClean("Escolher loja sem cotação");
    expect(within(dialog).queryByRole("textbox", { name: "Data da compra" })).not.toBeInTheDocument();
    expect(within(dialog).getByText(/Os outros que aprovam vão receber um aviso\./)).toBeInTheDocument();
  });

  it("returns focus to the opening button when the dialog closes", async () => {
    const user = await openOnPage(quoting(), false, "Marcar compra na Loja B");
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Marcar compra na Loja B" })).toHaveFocus());
  });

  it("quote dialog has no serious axe violation", async () => {
    await openOnPage(quoting(), false, "Adicionar cotação");
    await expectDialogClean("Adicionar cotação");
  });

  it("approval dialogs have no serious axe violation", async () => {
    const user = await openOnPage(quoting({ status: "awaiting_approval", choice: aChoice() }), true, "Aprovar");
    const approve = await expectDialogClean(/Aprovar a compra na Loja C/);
    await user.click(within(approve).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await user.click(screen.getByRole("button", { name: "Não aprovar" }));
    await expectDialogClean("Não aprovar a compra na Loja C?");
  });

  it("cancel, undo choice and undo purchase confirmations have no serious axe violation", async () => {
    const user = await openOnPage(quoting({ status: "awaiting_approval", choice: aChoice() }), true, "Mais ações do pedido 012/2026");
    await user.click(screen.getByRole("menuitem", { name: "Desfazer escolha" }));
    const undo = await expectDialogClean(/Desfazer a escolha/, "alertdialog");
    await user.click(within(undo).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    await user.click(screen.getByRole("button", { name: "Mais ações do pedido 012/2026" }));
    await user.click(screen.getByRole("menuitem", { name: /Cancelar pedido/ }));
    await expectDialogClean(/Cancelar o pedido/);
  });

  it("undo purchase and remove quote confirmations have no serious axe violation", async () => {
    const user = await openOnPage(
      quoting({ status: "bought", choice: aChoice(), bought: { bought_on: "2026-10-14", bought_by: "Marquinho" } }),
      false,
      "Mais ações do pedido 012/2026",
    );
    await user.click(screen.getByRole("menuitem", { name: "Desfazer compra" }));
    await expectDialogClean(/Desfazer a compra/, "alertdialog");
  });

  it("remove quote confirmation has no serious axe violation", async () => {
    const user = await openOnPage(quoting(), false, "Ações da cotação Loja C");
    await user.click(screen.getByRole("menuitem", { name: "Remover cotação" }));
    await expectDialogClean(/Remover a cotação/, "alertdialog");
  });

  it("row dialogs from the list have no serious axe violation", async () => {
    setLocation("/comercial/compras/pedidos");
    serveSettings(false);
    const waiting = aRequest({ id: "r13", number: "013/2026" });
    serveRequest(waiting);
    serveList([aListItem({ id: "r13", number: "013/2026" })]);
    const user = userEvent.setup();
    renderPage(<PurchaseRequestsPage />, { membership: OWNER_LIKE });

    await user.click(await screen.findByRole("button", { name: "Ações do pedido 013/2026" }));
    await user.click(screen.getByRole("menuitem", { name: "Marcar compra sem cotação" }));
    const dialog = await expectDialogClean("Marcar compra sem cotação");
    await user.click(within(dialog).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    await user.click(screen.getByRole("button", { name: "Ações do pedido 013/2026" }));
    await user.click(screen.getByRole("menuitem", { name: "Adicionar cotação" }));
    await expectDialogClean("Adicionar cotação");
  });

  it("puts a 422 invalid on amount under the field", async () => {
    servePost("buy", { status: 422, body: errorJson("invalid", "Informe o valor da compra.", "amount") });
    const user = await openOnPage(aRequest(), false, "Marcar compra sem cotação");
    const dialog = await screen.findByRole("dialog", { name: "Marcar compra sem cotação" });
    await user.type(within(dialog).getByRole("combobox", { name: "Loja" }), "Mercado Z");
    await user.type(within(dialog).getByRole("textbox", { name: "Valor da compra" }), "8500");
    await user.click(within(dialog).getByRole("button", { name: "Marcar compra" }));
    expect(await within(dialog).findByText("Informe o valor da compra.")).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox", { name: "Valor da compra" })).toHaveAttribute("aria-invalid", "true");
  });

  it("shows a removed quote (404) with Atualizar inside the dialog", async () => {
    servePost("buy", { status: 404, body: errorJson("not_found", "Cotação não encontrada.") });
    const user = await openOnPage(quoting(), false, "Marcar compra na Loja B");
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Marcar compra" }));
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("Cotação não encontrada.");
    expect(within(dialog).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("keeps what was typed on a network failure", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    server.use(mswHttp.post(`${API_URL}/purchase-requests/:id/buy`, () => HttpResponse.error()));
    const user = await openOnPage(aRequest(), false, "Marcar compra sem cotação");
    const dialog = await screen.findByRole("dialog", { name: "Marcar compra sem cotação" });
    await user.type(within(dialog).getByRole("combobox", { name: "Loja" }), "Mercado Z");
    await user.type(within(dialog).getByRole("textbox", { name: "Valor da compra" }), "8500");
    await user.click(within(dialog).getByRole("button", { name: "Marcar compra" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Sem conexão com o servidor. Confira a internet e tente de novo."));
    expect(screen.getByRole("dialog", { name: "Marcar compra sem cotação" })).toBeInTheDocument();
    expect(within(dialog).getByRole("combobox", { name: "Loja" })).toHaveValue("Mercado Z");
  });

  it("chooses a store with its reason and no purchase fields (AC-9)", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const recorded = servePost("choose", quoting({ status: "awaiting_approval", choice: aChoice() }));
    const user = await openOnPage(quoting(), true, "Escolher a Loja C");
    const dialog = await screen.findByRole("dialog", { name: "Escolher a Loja C?" });
    await user.type(within(dialog).getByRole("textbox", { name: "Por que não escolheu o menor preço?" }), "Entrega no mesmo dia");
    await user.click(within(dialog).getByRole("button", { name: "Escolher loja" }));
    await waitFor(() => expect(recorded.bodies[0]).toEqual({ quote_id: "quote-c", reason: "Entrega no mesmo dia", version: 3 }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Loja escolhida. Os outros que aprovam vão receber um aviso."));
  });

  it("edit page has no serious axe violation", async () => {
    serveRequest(quoting());
    renderPage(<EditPurchaseRequestPage id="request-12" />, { membership: BUYER });
    expect(await screen.findByRole("textbox", { name: /Item/ })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });
});
