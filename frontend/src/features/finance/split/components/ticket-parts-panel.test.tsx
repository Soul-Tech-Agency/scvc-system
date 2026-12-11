import { configure, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { restrictedTo } from "@/test/render";

import { PRODUCER_ID, SALE_ID, TICKET_ID } from "../../test/factories";
import { farmCompany, renderPage, serveSales } from "../../test/helpers";
import { CONTRACT_A, aNote, aPurchaseSplitView, aSplitSale, aTicketPurchase, anAllocation, sc } from "../test/factories";
import { servePurchaseSplit } from "../test/serve";
import { TicketPartsPanel, type PanelTicket } from "./ticket-parts-panel";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

const inbound: PanelTicket = {
  id: TICKET_ID,
  direction: "inbound",
  stock_status: "posted",
  participants: [{ partner_type: "producer", partner_id: PRODUCER_ID, partner_name: "Ana" }],
};

const outbound: PanelTicket = { id: TICKET_ID, direction: "outbound", stock_status: "posted", participants: [] };

describe("Para onde foram as sacas (#130 AC-7, AC-9a; #121 AC-21b, AC-24)", () => {
  it("lists the ticket's purchases, the part a fixar and what stayed in deposit", async () => {
    servePurchaseSplit(() =>
      aPurchaseSplitView({
        purchases: [
          aTicketPurchase({ note: aNote({ number: "5531" }) }),
          aTicketPurchase({
            id: "p2",
            contract_id: CONTRACT_A,
            contract_number: "004/2026",
            quantity: sc(250),
            price_per_sack: null,
            awaiting_fixation: true,
            status: "pending",
          }),
        ],
        purchased_quantity: sc(350),
        in_deposit_quantity: sc(50),
      }),
    );
    renderPage(<TicketPartsPanel ticket={inbound} />);
    const table = await screen.findByRole("table", { name: "Compras do ticket" });
    const rows = within(table).getAllByRole("row");
    expect(plain(rows[1])).toContain("Compra 003/2026");
    expect(plain(rows[1])).toContain("NF 5531 · por sacas");
    expect(plain(rows[2])).toContain("A fixar");
    expect(plain(rows[2])).toContain("Sem nota");
    expect(plain(rows[3])).toContain("Em depósito");
    expect(plain(rows[3])).toContain("50,00 sc · Fica no saldo do produtor.");
    expect(screen.getByText(/Peso final 24\.000\skg · comprado 21\.000\skg · em depósito 3\.000\skg\./)).toBeVisible();
    expect(screen.getByRole("link", { name: "Dividir entre contratos" })).toHaveAttribute(
      "href",
      `/comercial/compras/dividir?ticket=${TICKET_ID}`,
    );
  });

  it("shows the scale alert on a reversed ticket and keeps the purchases (AC-9a)", async () => {
    servePurchaseSplit(() => {
      const view = aPurchaseSplitView({ purchases: [aTicketPurchase()], purchased_quantity: sc(100), in_deposit_quantity: sc(300) });
      return { ...view, ticket: { ...view.ticket, ticket_alert: "ticket_reverted" } };
    });
    renderPage(<TicketPartsPanel ticket={{ ...inbound, stock_status: "reverted" }} />);
    expect(await screen.findByText("Ticket estornado na balança: confira as compras deste ticket.")).toBeVisible();
    expect(screen.queryByRole("link", { name: "Dividir entre contratos" })).not.toBeInTheDocument();
  });

  it("says the whole weight is in deposit when nothing was bought", async () => {
    servePurchaseSplit(() => aPurchaseSplitView());
    renderPage(<TicketPartsPanel ticket={inbound} />);
    expect(await screen.findByText("Nenhuma compra neste ticket. O peso todo está em depósito no saldo de Ana.")).toBeVisible();
    expect(screen.getByRole("link", { name: "Registrar compra" })).toBeVisible();
  });

  it("shows the sale of an outbound ticket with each part's note", async () => {
    const record = serveSales(() => [
      aSplitSale({
        status: "priced",
        allocations: [anAllocation({ contract_number: "007/2026", quantity: 19_819_800, value: 3_963_960, note: aNote() })],
        unallocated_quantity: 0,
      }),
    ]);
    renderPage(<TicketPartsPanel ticket={outbound} />);
    const table = await screen.findByRole("table", { name: "Venda do ticket" });
    expect(plain(table)).toContain("19.819,8 kg (330,33 sc)");
    expect(plain(table)).toContain("NF 1201 · por sacas");
    expect(plain(table)).toContain("Alocada");
    expect(screen.getByRole("link", { name: "Ver a venda" })).toHaveAttribute("href", `/comercial/vendas/${SALE_ID}`);
    await waitFor(() => expect(record.queries[0]?.get("ticket_id")).toBe(TICKET_ID));
  });

  it("is absent without permission, on a farm, and while the ticket waits for the stock", () => {
    const record = servePurchaseSplit(() => aPurchaseSplitView());
    const first = renderPage(<TicketPartsPanel ticket={inbound} />, { membership: restrictedTo("ticket:read") });
    expect(screen.queryByRole("heading", { name: "Compras deste ticket" })).not.toBeInTheDocument();
    first.unmount();
    const second = renderPage(<TicketPartsPanel ticket={inbound} />, { company: farmCompany });
    expect(screen.queryByRole("heading", { name: "Compras deste ticket" })).not.toBeInTheDocument();
    second.unmount();
    renderPage(<TicketPartsPanel ticket={{ ...inbound, stock_status: "requested" }} />);
    expect(screen.queryByRole("heading", { name: "Compras deste ticket" })).not.toBeInTheDocument();
    expect(record.calls).toBe(0);
  });
});
