import { configure, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aTicket } from "@/features/weighing/test/factories";
import { RevertTicketDialog } from "@/features/weighing/components/stock-dialogs";

import { TICKET_ID } from "../../test/factories";
import { renderPage } from "../../test/helpers";
import { aPurchaseSplitView, aTicketPurchase } from "../test/factories";
import { servePurchaseSplit } from "../test/serve";
import { TicketRevertPurchases } from "./ticket-revert-purchases";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

describe("QA: undo dialog with the purchases paragraph", () => {
  it("is an accessible dialog that says how many purchases stay valid", async () => {
    servePurchaseSplit(() => ({ ...aPurchaseSplitView({ purchases: [aTicketPurchase()] }), active_purchase_count: 3 }));
    renderPage(
      <RevertTicketDialog
        ticket={aTicket({ id: TICKET_ID, direction: "inbound", stock_status: "posted" })}
        open
        onOpenChange={() => undefined}
        onRefresh={() => undefined}
        inboundFinance={<TicketRevertPurchases ticketId={TICKET_ID} fallback="A entrada não gera cobrança, então o financeiro não muda." />}
      />,
    );
    expect(await screen.findByText(/^As 3 compras deste ticket continuam valendo/)).toBeVisible();
    expect(screen.getByRole("alertdialog")).toContainElement(document.activeElement as HTMLElement);
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });
});
