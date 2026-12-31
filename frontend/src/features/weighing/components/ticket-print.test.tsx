import { act, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Activity, useState } from "react";
import { describe, expect, it } from "vitest";

import { renderInCompany } from "@/test/render";

import { aTicket, aTicketDiscount, aTicketParticipant } from "../test/factories";
import { TicketPrint } from "./ticket-print";

function KeptTicket() {
  const [shown, setShown] = useState(true);
  return (
    <>
      <button type="button" onClick={() => setShown((visible) => !visible)}>
        Trocar de página
      </button>
      <Activity mode={shown ? "visible" : "hidden"}>
        <TicketPrint ticket={aTicket()} />
      </Activity>
    </>
  );
}

function paperRules() {
  return [...document.querySelectorAll("style")].filter(
    (style) => style.textContent?.includes("@page") && style.media !== "not all",
  );
}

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

  it.each([
    ["the registered name", { name: "TRANSP EX", partner_name: "Transportadora Exemplo" }, "Transportadora Exemplo"],
    ["the name of the scale, without a link", { name: "TRANSP EX", partner_id: null, partner_name: null }, "TRANSP EX"],
    ["the code, without a name", { name: null, external_id: "7", partner_id: null, partner_name: null }, "7"],
  ])("prints the carrier right after the driver: %s", (_, carrier, printed) => {
    const participants = [aTicketParticipant({ partner_type: "carrier", ...carrier })];
    renderInCompany(<TicketPrint ticket={aTicket({ participants })} />);
    act(() => void window.dispatchEvent(new Event("beforeprint")));

    const driver = screen.getByText("Motorista").parentElement;
    expect(driver).toHaveTextContent("Motorista—");
    expect(driver?.nextElementSibling).toHaveTextContent(`Transportadora${printed}`);
  });

  it("sets the paper only while this ticket prints, and leaves the next page printed its own margins", async () => {
    renderInCompany(<KeptTicket />);
    expect(paperRules()).toHaveLength(0);
    act(() => void window.dispatchEvent(new Event("beforeprint")));
    expect(paperRules()).toHaveLength(1);
    act(() => void window.dispatchEvent(new Event("afterprint")));
    expect(paperRules()).toHaveLength(0);

    act(() => void window.dispatchEvent(new Event("beforeprint")));
    await userEvent.click(screen.getByRole("button", { name: "Trocar de página" }));
    act(() => void window.dispatchEvent(new Event("beforeprint")));
    expect(paperRules()).toHaveLength(0);
  });

  it("has no line for the carrier when the ticket has none", () => {
    renderInCompany(<TicketPrint ticket={aTicket({ participants: [aTicketParticipant()] })} />);
    act(() => void window.dispatchEvent(new Event("beforeprint")));

    expect(screen.getByText("Motorista")).toBeInTheDocument();
    expect(screen.queryByText("Transportadora")).not.toBeInTheDocument();
  });
});
