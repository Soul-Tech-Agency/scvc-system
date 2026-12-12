import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { router } from "@/test/navigation";

import { TICKET_ID } from "../../test/factories";
import { farmCompany, renderPage } from "../../test/helpers";
import { CONTRACT_A, CONTRACT_B, aCandidate, aPurchaseSplitView, sc } from "../test/factories";
import { servePurchaseSplit, serveRegisterSplit } from "../test/serve";
import { PurchaseSplitPage } from "./purchase-split-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

function summary(): string {
  const node = document.querySelector<HTMLElement>("[data-split-summary]");
  if (!node) throw new Error("no summary");
  return plain(node);
}

const FIXED = aCandidate({
  contract_id: CONTRACT_A,
  number: "003/2026",
  partner_name: "Ana",
  delivered: sc(900),
  remaining: sc(100),
  price_per_sack: 11_800,
});
const TO_FIX = aCandidate({
  contract_id: CONTRACT_B,
  number: "004/2026",
  partner_name: "Ana",
  delivery_from: "2026-03-01",
  pricing: "to_be_fixed",
  price_per_sack: null,
  premium: 100,
});

function example() {
  return aPurchaseSplitView({
    candidates: [FIXED, TO_FIX],
    suggestion: {
      lines: [
        { contract_id: CONTRACT_A, quantity: sc(100) },
        { contract_id: CONTRACT_B, quantity: sc(300) },
      ],
    },
  });
}

function quantityInput(line: number): HTMLInputElement {
  return screen.getByRole("textbox", { name: `Quantidade da linha ${line}, em kg` });
}

async function typeQuantity(line: number, kg: string) {
  await userEvent.clear(quantityInput(line));
  await userEvent.type(quantityInput(line), kg);
}

describe("Dividir a entrega entre contratos (#130)", () => {
  beforeEach(() => {
    vi.spyOn(notify, "success").mockImplementation(() => "");
    vi.spyOn(notify, "error").mockImplementation(() => "");
  });

  it("opens with the suggestion (AC-2), enters the part a fixar with no price (AC-3a) and registers all lines at once (AC-1, AC-3)", async () => {
    servePurchaseSplit(example);
    const post = serveRegisterSplit(() => example());
    renderPage(<PurchaseSplitPage ticketId={TICKET_ID} />);

    expect(await screen.findByText(/Sugestão pronta/)).toBeVisible();
    expect(plain(document.body)).toContain("Peso do ticket 24.000 kg (400,00 sc) · livre 24.000 kg (400,00 sc)");
    expect(quantityInput(1)).toHaveValue("6000");
    expect(quantityInput(2)).toHaveValue("18000");
    expect(screen.getByText("Esta parte entra a fixar: o preço vem na fixação.")).toBeVisible();
    expect(screen.getByText("Contrato completo ao confirmar")).toBeVisible();
    expect(summary()).toContain("Comprado 24.000 kg (400,00 sc) de 24.000 kg · Nada em depósito");
    expect(screen.getByText("2 compras, uma por linha, ligadas ao ticket 48213.")).toBeVisible();
    expect(screen.getByText("1 parte entra a fixar: sem preço e sem conta a pagar até a fixação.")).toBeVisible();

    await userEvent.click(screen.getByRole("button", { name: "Confirmar compras" }));
    await waitFor(() => expect(post.bodies).toHaveLength(1));
    expect(post.bodies[0]).toEqual({
      ticket_id: TICKET_ID,
      purchased_on: todayInBrasilia(),
      expected_in_deposit: sc(400),
      lines: [
        { contract_id: CONTRACT_A, quantity: sc(100) },
        { contract_id: CONTRACT_B, quantity: sc(300) },
      ],
    });
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Compras registradas."));
    expect(router.push).toHaveBeenCalledWith(`/balanca/tickets/${TICKET_ID}`);
  });

  it("leaves what no line takes in deposit and blocks confirming over the free weight (AC-4)", async () => {
    servePurchaseSplit(example);
    renderPage(<PurchaseSplitPage ticketId={TICKET_ID} />);
    await screen.findByText(/Sugestão pronta/);

    await typeQuantity(2, "6000");
    await waitFor(() => expect(summary()).toContain("Em depósito 12.000 kg (200,00 sc)"));
    expect(screen.getByText(/12\.000\skg \(200,00\ssc\) ficam em depósito, no saldo do produtor\./)).toBeVisible();
    await typeQuantity(2, "18001");
    await waitFor(() => expect(summary()).toContain("A soma passa do peso do ticket em 1 kg."));
    expect(screen.getByRole("button", { name: "Confirmar compras" })).toBeDisabled();
  });

  it("confirms a line above its contract (AC-6) and shows the conflict when the free weight changed", async () => {
    servePurchaseSplit(example);
    const post = serveRegisterSplit(() => ({ status: 409, code: "conflict", message: "Conflito." }));
    renderPage(<PurchaseSplitPage ticketId={TICKET_ID} />);
    await screen.findByText(/Sugestão pronta/);

    await typeQuantity(1, "7000");
    await typeQuantity(2, "17000");
    expect(await screen.findByText(/O contrato 003\/2026 fica 1\.000\skg \(16,67\ssc\) acima da quantidade contratada\./)).toBeVisible();
    await userEvent.click(screen.getByRole("button", { name: "Confirmar compras" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Registrar acima do contrato?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar acima do contrato" }));
    await waitFor(() => expect(post.bodies).toHaveLength(1));
    expect(post.bodies[0]).toMatchObject({ confirm_over_contract: true });
    expect(await screen.findByText("Este ticket mudou desde que a página abriu: outra compra foi registrada.")).toBeVisible();
  });

  it("opens the over-contract confirmation from the API's over_contract, even with a line path, and registers it confirmed", async () => {
    servePurchaseSplit(example);
    const post = serveRegisterSplit((_body, call) =>
      call <= 2
        ? {
            status: 422,
            code: "purchase_over_contract",
            message: "Esta compra passa a quantidade do contrato 003/2026 em 600 kg (10,00 sc). Confirme para registrar assim.",
            field: "lines[0].quantity",
            details: { over_contract: [{ contract_id: CONTRACT_A, number: "003/2026", excess: sc(10) }] },
          }
        : example(),
    );
    renderPage(<PurchaseSplitPage ticketId={TICKET_ID} />);
    await screen.findByText(/Sugestão pronta/);

    await userEvent.click(screen.getByRole("button", { name: "Confirmar compras" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Registrar acima do contrato?" });
    expect(plain(dialog)).toContain("O contrato 003/2026 fica 600 kg (10,00 sc) acima da quantidade contratada.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(quantityInput(1)).toHaveFocus());
    expect(screen.queryByText("Nenhuma compra foi registrada.")).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Confirmar compras" }));
    await waitFor(() => expect(post.bodies).toHaveLength(2));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Registrar acima do contrato" }));
    await waitFor(() => expect(post.bodies).toHaveLength(3));
    expect(post.bodies[2]).toMatchObject({ confirm_over_contract: true });
  });

  it("puts a contract error under its line and says nothing was registered (AC-5)", async () => {
    servePurchaseSplit(example);
    serveRegisterSplit(() => ({ status: 422, code: "contract_closed", message: "Este contrato foi encerrado.", field: "lines[1].contract_id" }));
    renderPage(<PurchaseSplitPage ticketId={TICKET_ID} />);
    await screen.findByText(/Sugestão pronta/);
    await userEvent.click(screen.getByRole("button", { name: "Confirmar compras" }));
    expect(await screen.findByText("Este contrato foi encerrado.")).toBeVisible();
    expect(screen.getByText("Nenhuma compra foi registrada.")).toBeVisible();
  });

  it("offers «Pela lousa do dia» and says when nothing can be suggested", async () => {
    servePurchaseSplit(() => aPurchaseSplitView({ candidates: [] }));
    renderPage(<PurchaseSplitPage ticketId={TICKET_ID} />);
    expect(await screen.findByText(/Ana não tem contrato de compra aberto para a safra Soja 2025\/26/)).toBeVisible();
    expect(screen.getByText(/O peso fica em depósito; você pode escolher um contrato completo, acima do contrato, ou «Pela lousa do dia»\./)).toBeVisible();
    expect(screen.getByRole("button", { name: "Confirmar compras" })).toBeDisabled();
    await userEvent.click(screen.getByRole("button", { name: "Adicionar contrato ou lousa" }));
    await userEvent.click(screen.getByRole("combobox", { name: "Contrato da linha 1" }));
    expect(await screen.findByRole("option", { name: "Pela lousa do dia" })).toBeVisible();
  });

  it("warns a ticket reversed at the scale and blocks the table (AC-9a)", async () => {
    servePurchaseSplit(() => {
      const view = example();
      return { ...view, ticket: { ...view.ticket, ticket_alert: "ticket_reverted" } };
    });
    renderPage(<PurchaseSplitPage ticketId={TICKET_ID} />);
    expect(await screen.findByText("Ticket estornado na balança: confira as compras deste ticket.")).toBeVisible();
    expect(screen.getByRole("button", { name: "Confirmar compras" })).toBeDisabled();
  });

  it("shows the blocking notice for a ticket that can't receive purchases", async () => {
    servePurchaseSplit(() => ({
      status: 422,
      code: "ticket_not_purchasable",
      message: "Este ticket não pode receber compras.",
    }));
    renderPage(<PurchaseSplitPage ticketId={TICKET_ID} />);
    expect(
      await screen.findByText("Este ticket não pode receber compras: precisa ser uma entrada de produtor lançada no estoque."),
    ).toBeVisible();
  });

  it("is not available on a farm (AC-14)", () => {
    const record = servePurchaseSplit(example);
    renderPage(<PurchaseSplitPage ticketId={TICKET_ID} />, { company: farmCompany });
    expect(screen.queryByRole("heading", { name: "Dividir a entrega entre contratos" })).not.toBeInTheDocument();
    expect(record.calls).toBe(0);
  });
});
