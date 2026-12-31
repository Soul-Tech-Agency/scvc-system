import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { rememberedParamsOf, rememberedValuesIn } from "@/lib/remembered-screens";
import { setViewportWidth } from "@/test/match-media";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { TICKET_ID, aTicket } from "../test/factories";
import { lastQuery, renderPage, serveTicket, serveTickets } from "../test/helpers";
import { TicketPage } from "./ticket-page";
import { TicketsPage } from "./tickets-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });

const MARK = "Saldo negativo";
const LIST = "Lista de tickets da balança";
const negative = aTicket({
  direction: "outbound",
  stock_negative_balance: { harvest_id: null, harvest_name: null, quantity_kg: null },
});
const other = aTicket({ id: "t2", scale_code: "48300" });

describe("a ticket that left a balance negative", () => {
  beforeEach(() => resetNavigation());

  it("is the only one marked in the list, also for who cannot read the balance", async () => {
    serveTickets(() => [negative, other]);
    renderPage(<TicketsPage />, { membership: restrictedTo("ticket:read") });

    const rows = within(await screen.findByRole("table", { name: LIST })).getAllByRole("row");
    expect(within(rows[1]).getByText(MARK)).toBeInTheDocument();
    expect(within(rows[2]).queryByText(MARK)).not.toBeInTheDocument();
  });

  it("is marked on a phone too", async () => {
    setViewportWidth(360);
    serveTickets(() => [negative]);
    renderPage(<TicketsPage />);

    expect(within(await screen.findByRole("list", { name: LIST })).getByText(MARK)).toBeInTheDocument();
  });

  it("has no mark on its own page, where the notice says how the balance is today", async () => {
    serveTicket(negative);
    renderPage(<TicketPage id={TICKET_ID} />, { membership: restrictedTo("ticket:read") });

    expect(await screen.findByText("O saldo do produtor ficou negativo")).toBeInTheDocument();
    expect(screen.queryByText(MARK)).not.toBeInTheDocument();
  });

  it("is found by the filter, kept in the address", async () => {
    const served = serveTickets(() => [negative]);
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    renderPage(<TicketsPage />, { onUrlUpdate });

    await screen.findByRole("table", { name: LIST });
    expect(lastQuery(served).has("negative_balance")).toBe(false);
    await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
    await userEvent.click(screen.getByRole("combobox", { name: "Saldo negativo: Todos" }));
    const options = within(await screen.findByRole("listbox")).getAllByRole("option");
    expect(options.map((option) => option.textContent)).toEqual([
      "Todos",
      "Só com saldo negativo",
      "Sem saldo negativo",
    ]);
    await userEvent.click(options[1]);

    await waitFor(() => expect(lastQuery(served).get("negative_balance")).toBe("true"));
    expect(onUrlUpdate.mock.calls.at(-1)?.[0].searchParams.get("negativo")).toBe("true");
  });

  it("is left out by the other choice until its chip is removed", async () => {
    const served = serveTickets(() => [other]);
    renderPage(<TicketsPage />, { searchParams: "?negativo=false" });

    await waitFor(() => expect(lastQuery(served).get("negative_balance")).toBe("false"));
    await userEvent.click(
      await screen.findByRole("button", { name: "Saldo negativo: Sem saldo negativo (remover filtro)" }),
    );
    await waitFor(() => expect(lastQuery(served).has("negative_balance")).toBe(false));
  });

  it("has its filter remembered with the others of the list", () => {
    const params = rememberedParamsOf("/balanca/tickets");

    expect(params && rememberedValuesIn(params, new URLSearchParams("negativo=true"))).toEqual({ negativo: "true" });
  });
});
