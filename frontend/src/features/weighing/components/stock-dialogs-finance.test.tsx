import { screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { renderInCompany } from "@/test/render";

import { aTicket } from "../test/factories";
import { INBOUND_FINANCE, RevertTicketDialog } from "./stock-dialogs";

describe("RevertTicketDialog's financial paragraph", () => {
  it("shows the paragraph the page gives an inbound ticket in place of the default one", () => {
    renderInCompany(
      <RevertTicketDialog
        ticket={aTicket({ direction: "inbound", stock_status: "posted" })}
        open
        onOpenChange={() => undefined}
        onRefresh={() => undefined}
        inboundFinance="As 2 compras deste ticket continuam valendo."
      />,
    );
    expect(screen.getByText("As 2 compras deste ticket continuam valendo.")).toBeInTheDocument();
    expect(screen.queryByText(INBOUND_FINANCE)).not.toBeInTheDocument();
  });

  it("keeps the default inbound sentence without it", () => {
    renderInCompany(
      <RevertTicketDialog
        ticket={aTicket({ direction: "inbound", stock_status: "posted" })}
        open
        onOpenChange={() => undefined}
        onRefresh={() => undefined}
      />,
    );
    expect(screen.getByText(INBOUND_FINANCE)).toBeInTheDocument();
  });
});
