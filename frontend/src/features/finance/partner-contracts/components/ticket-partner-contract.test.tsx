import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany } from "@/test/render";

import { aWithdrawal } from "../../test/factories";
import { TicketPartnerContract } from "./ticket-partner-contract";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

function serveWithdrawals(extra: Record<string, unknown>) {
  const queries: URLSearchParams[] = [];
  server.use(
    http.get("/withdrawals", ({ request, response }) => {
      queries.push(new URL(request.url).searchParams);
      return response(200).json(pageOf([{ ...aWithdrawal({ producer_name: "Marco" }), ...extra }]) as never);
    }),
  );
  return queries;
}

const POSTED_OUT = { id: "t1", direction: "outbound", stock_status: "posted" };

describe("TicketPartnerContract", () => {
  it("offers to link a linkable withdrawal of the ticket", async () => {
    const queries = serveWithdrawals({ partner_contract: null, partner_contract_linkable: true });
    renderInCompany(<TicketPartnerContract ticket={POSTED_OUT} />);
    expect(await screen.findByText("Esta saída é uma retirada de Marco.")).toBeVisible();
    expect(screen.getByRole("button", { name: "Ligar a carga de Marco a contrato de sócio" })).toBeVisible();
    expect(queries[0]?.get("ticket_id")).toBe("t1");
  });

  it("names the contract and offers Trocar and Desligar when linked", async () => {
    serveWithdrawals({ partner_contract: { id: "pc1", number: "004/2026", label: "Contrato de sócio" } });
    renderInCompany(<TicketPartnerContract ticket={POSTED_OUT} />);
    expect(await screen.findByText(/Carga do contrato de sócio/)).toHaveTextContent("Carga do contrato de sócio 004/2026.");
    expect(screen.getByRole("button", { name: "Trocar o contrato de sócio da carga de Marco" })).toBeVisible();
    expect(screen.getByRole("button", { name: /^Desligar a carga de Marco/ })).toBeVisible();
  });

  it("opens the unlink confirmation naming the contract (R-1)", async () => {
    serveWithdrawals({ partner_contract: { id: "pc1", number: "004/2026", label: "Contrato de sócio" } });
    renderInCompany(<TicketPartnerContract ticket={POSTED_OUT} />);
    await userEvent.click(await screen.findByRole("button", { name: /^Desligar a carga de Marco/ }));
    expect(await screen.findByText("Desligar a carga do contrato de sócio 004/2026?")).toBeVisible();
  });

  it("opens the link dialog from Trocar", async () => {
    serveWithdrawals({ partner_contract: { id: "pc1", number: "004/2026", label: "Contrato de sócio" } });
    renderInCompany(<TicketPartnerContract ticket={POSTED_OUT} />);
    await userEvent.click(await screen.findByRole("button", { name: /^Trocar o contrato de sócio/ }));
    expect(await screen.findByRole("dialog")).toBeVisible();
  });

  it("reads nothing for an inbound ticket", () => {
    const queries = serveWithdrawals({ partner_contract_linkable: true });
    renderInCompany(<TicketPartnerContract ticket={{ ...POSTED_OUT, direction: "inbound" }} />);
    expect(queries).toHaveLength(0);
  });
});
