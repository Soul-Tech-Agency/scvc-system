import { act, configure, screen } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { resetNavigation } from "@/test/navigation";

import type { Ticket } from "../api/tickets";
import { aScaleRemoval, aTicket, aTicketDiscount } from "../test/factories";
import { renderPage, serveTicket } from "../test/helpers";
import { aManualTicket } from "../test/manual";
import { TicketPage } from "./ticket-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 8_000 });

const MARKS = [
  { paper: "Ticket lançado manualmente", page: /^Manual$/ },
  { paper: "Ticket corrigido", page: /^Corrigido$/ },
  { paper: "Ticket excluído na balança", page: /^Excluído na balança(?! em )/ },
  { paper: "Ticket excluído na balança, mantido no sistema", page: /^Mantido no sistema/ },
];

const removal = (status: "excluded" | "kept" | "returned") => aScaleRemoval({ status, outcome: "not_in_stock", reasons: [] });

describe("the printed ticket and the page agree", () => {
  beforeEach(() => resetNavigation());

  it.each<[string, () => Ticket, string[]]>([
    ["normal", () => aTicket({ discounts: [aTicketDiscount()] }) as Ticket, []],
    ["manual", () => aManualTicket() as Ticket, ["Ticket lançado manualmente"]],
    ["corrected", () => aTicket({ corrected: true }) as Ticket, ["Ticket corrigido"]],
    ["removed at the scale", () => aTicket({ scale_removal: removal("excluded") }) as Ticket, ["Ticket excluído na balança"]],
    [
      "kept",
      () => aTicket({ scale_removal: removal("kept") }) as Ticket,
      ["Ticket excluído na balança, mantido no sistema"],
    ],
    ["returned", () => aTicket({ scale_removal: removal("returned") }) as Ticket, []],
  ])("on a %s ticket", async (_name, build, expected) => {
    const ticket = build();
    serveTicket(ticket);
    renderPage(<TicketPage id={ticket.id} />);
    await screen.findByRole("heading", { level: 1, name: `Ticket ${ticket.scale_code}` });
    const onPage = MARKS.filter((mark) => screen.queryAllByText(mark.page).length > 0).map((mark) => mark.paper);

    act(() => void window.dispatchEvent(new Event("beforeprint")));
    const paper = document.querySelector<HTMLElement>("[data-ticket-print]");

    expect(onPage).toEqual(expected);
    expect(MARKS.map((mark) => mark.paper).filter((text) => [...(paper?.querySelectorAll("p") ?? [])].some((line) => line.textContent === text))).toEqual(expected);
  });
});
