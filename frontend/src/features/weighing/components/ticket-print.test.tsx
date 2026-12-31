import { act, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { renderInCompany } from "@/test/render";

import { aTicket, aTicketDiscount } from "../test/factories";
import { TicketPrint } from "./ticket-print";

describe("TicketPrint", () => {
  it("is on the page only while printing, with the marks and the weights", () => {
    renderInCompany(<TicketPrint ticket={aTicket({ corrected: true, discounts: [aTicketDiscount()] })} />);
    expect(screen.queryByText("Ticket 48213")).not.toBeInTheDocument();

    act(() => void window.dispatchEvent(new Event("beforeprint")));

    expect(screen.getByRole("heading", { name: "Ticket 48213" })).toBeInTheDocument();
    expect(screen.getByText("Ticket corrigido")).toBeInTheDocument();
    expect(screen.getByText("Desconto: Umidade")).toBeInTheDocument();
    expect(screen.getByText("Peso final")).toBeInTheDocument();

    act(() => void window.dispatchEvent(new Event("afterprint")));
    expect(screen.queryByText("Ticket 48213")).not.toBeInTheDocument();
  });
});
