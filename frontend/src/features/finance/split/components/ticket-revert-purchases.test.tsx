import { screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { restrictedTo } from "@/test/render";

import { TICKET_ID } from "../../test/factories";
import { farmCompany, renderPage } from "../../test/helpers";
import { aPurchaseSplitView, aTicketPurchase } from "../test/factories";
import { servePurchaseSplit, type ApiFailure } from "../test/serve";
import { TicketRevertPurchases } from "./ticket-revert-purchases";

const FALLBACK = "A entrada não gera cobrança, então o financeiro não muda.";

describe("The undo dialog's purchases paragraph (#130 AC-9a)", () => {
  it("says how many purchases stay valid", async () => {
    servePurchaseSplit(() => ({ ...aPurchaseSplitView({ purchases: [aTicketPurchase()] }), active_purchase_count: 2 }));
    renderPage(<TicketRevertPurchases ticketId={TICKET_ID} fallback={FALLBACK} />);
    expect(await screen.findByText(/^As 2 compras deste ticket continuam valendo/)).toBeInTheDocument();
  });

  it("says one purchase in the singular", async () => {
    servePurchaseSplit(() => ({ ...aPurchaseSplitView({ purchases: [aTicketPurchase()] }), active_purchase_count: 1 }));
    renderPage(<TicketRevertPurchases ticketId={TICKET_ID} fallback={FALLBACK} />);
    expect(await screen.findByText(/^A compra deste ticket continua valendo: ela saiu do saldo do produtor\./)).toBeInTheDocument();
  });

  it.each<ApiFailure>([
    { status: 422, code: "ticket_not_purchasable", message: "Este ticket não pode receber compras." },
    { status: 404, code: "not_found", message: "Registro não encontrado." },
  ])("keeps the inbound sentence when the ticket takes no purchase ($code)", async (error) => {
    servePurchaseSplit(() => error);
    renderPage(<TicketRevertPurchases ticketId={TICKET_ID} fallback={FALLBACK} />);
    expect(await screen.findByText(FALLBACK)).toBeInTheDocument();
    expect(screen.queryByText(/compras deste ticket continuam valendo/)).not.toBeInTheDocument();
  });

  it("keeps the inbound sentence when the ticket has no live purchase", async () => {
    servePurchaseSplit(() => ({ ...aPurchaseSplitView(), active_purchase_count: 0 }));
    renderPage(<TicketRevertPurchases ticketId={TICKET_ID} fallback={FALLBACK} />);
    expect(await screen.findByText(FALLBACK)).toBeInTheDocument();
  });

  it("says it without the number while loading, on failure, and without purchase:read", async () => {
    servePurchaseSplit(() => ({ status: 500, code: "internal", message: "Erro interno." }));
    const first = renderPage(<TicketRevertPurchases ticketId={TICKET_ID} fallback={FALLBACK} />);
    expect(screen.getByText(/^As compras deste ticket continuam valendo/)).toBeInTheDocument();
    expect(await screen.findByText(/^As compras deste ticket continuam valendo/)).toBeInTheDocument();
    first.unmount();
    renderPage(<TicketRevertPurchases ticketId={TICKET_ID} fallback={FALLBACK} />, { membership: restrictedTo("ticket:read") });
    expect(screen.getByText(/^As compras deste ticket continuam valendo/)).toBeInTheDocument();
  });

  it("is the plain inbound sentence on a farm", () => {
    renderPage(<TicketRevertPurchases ticketId={TICKET_ID} fallback={FALLBACK} />, { company: farmCompany });
    expect(screen.getByText(FALLBACK)).toBeInTheDocument();
  });
});
