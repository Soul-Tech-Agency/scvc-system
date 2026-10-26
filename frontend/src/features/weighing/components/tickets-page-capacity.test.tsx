import { configure, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { aCompany } from "@/test/factories";
import { restrictedTo } from "@/test/render";

import { aScale, aTicket } from "../test/factories";
import { renderPage, serveScales, serveTickets } from "../test/helpers";
import { TicketsPage } from "./tickets-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

describe("TicketsPage: the receiving capacity link", () => {
  it("links the person at the scale to the panel", async () => {
    serveScales([aScale()]);
    serveTickets(() => [aTicket()]);
    renderPage(<TicketsPage />, { membership: restrictedTo("ticket:read", "receiving_capacity:read") });

    expect(await screen.findByRole("link", { name: "Ver capacidade de recebimento" })).toHaveAttribute(
      "href",
      "/comercial/capacidade-de-recebimento",
    );
  });

  it("leaves the link out without the permission", async () => {
    serveScales([aScale()]);
    serveTickets(() => [aTicket()]);
    renderPage(<TicketsPage />, { membership: restrictedTo("ticket:read") });

    expect(await screen.findByRole("heading", { level: 1, name: /Tickets/ })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver capacidade de recebimento" })).not.toBeInTheDocument();
  });

  it("leaves the link out on a farm", async () => {
    serveScales([aScale()]);
    serveTickets(() => [aTicket()]);
    renderPage(<TicketsPage />, { membership: restrictedTo("ticket:read", "receiving_capacity:read"), company: aCompany({ kind: "farm" }) });

    expect(await screen.findByRole("heading", { level: 1, name: /Tickets/ })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver capacidade de recebimento" })).not.toBeInTheDocument();
  });
});
