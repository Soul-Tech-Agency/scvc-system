import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aScale, aTicket } from "../test/factories";
import { lastQuery, renderPage, serveScales, serveTickets } from "../test/helpers";
import { aManualTicket } from "../test/manual";
import { TicketsPage } from "./tickets-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const manual = aManualTicket({}, { source_document: "DOC-12345678901234567890-extra" });

describe("TicketsPage with manual tickets", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-12-15T15:00:00Z"));
    serveScales([aScale(), aScale({ id: "s2", name: "Balança da filial" })]);
  });

  afterEach(() => vi.useRealTimers());

  it("shows the Manual mark and the document in place of the scale, and the registry names", async () => {
    serveTickets(() => [manual, aTicket({ id: "t2" })]);
    renderPage(<TicketsPage />);

    const table = await screen.findByRole("table");
    const row = within(table).getByRole("link", { name: "M-12" }).closest("tr");
    if (!row) throw new Error("row not found");
    expect(within(row).getByText("Manual")).toHaveAttribute("title", "Ticket lançado manualmente, sem balança.");
    expect(within(row).getByText("Doc. DOC-1234567890123456…")).toHaveAttribute(
      "title",
      "DOC-12345678901234567890-extra",
    );
    expect(within(row).getAllByText("Soja").length).toBeGreaterThan(0);
    expect(within(row).queryByText(/Código/)).not.toBeInTheDocument();
    expect(within(row).queryByText("Balança da matriz")).not.toBeInTheDocument();
  });

  it("offers Novo ticket manual only to who may create one", async () => {
    serveTickets(() => [manual]);
    const { unmount } = renderPage(<TicketsPage />);
    await screen.findByRole("table");
    expect(screen.getByRole("link", { name: "Novo ticket manual" })).toHaveAttribute("href", "/balanca/tickets/novo");
    expect(screen.getByText(/Para a carga que a balança não registrou, use Novo ticket manual./)).toBeInTheDocument();
    unmount();

    renderPage(<TicketsPage />, { membership: restrictedTo("ticket:read") });
    await screen.findByRole("table");
    expect(screen.queryByRole("link", { name: "Novo ticket manual" })).not.toBeInTheDocument();
  });

  it("filters by origin in Mais filtros and disables Balança and Na balança for Manual", async () => {
    const served = serveTickets(() => [manual]);
    renderPage(<TicketsPage />, { searchParams: "?balanca=s2" });

    await screen.findByRole("table");
    await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
    await userEvent.click(await screen.findByRole("combobox", { name: "Origem: Todas" }));
    expect(
      within(await screen.findByRole("listbox")).getAllByRole("option").map((option) => option.textContent),
    ).toEqual(["Todas", "Balança", "Manual"]);
    await userEvent.click(screen.getByRole("option", { name: "Manual" }));

    await waitFor(() => expect(lastQuery(served).get("origin")).toBe("manual"));
    expect(lastQuery(served).get("scale_id")).toBeNull();
    expect(screen.getByRole("combobox", { name: /^Balança/ })).toBeDisabled();
    expect(screen.getAllByText("Tickets manuais não têm balança.").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: /Origem: Manual/ })).toBeInTheDocument();
  });

  it("shows the empty state for manual tickets in the period", async () => {
    serveTickets(() => []);
    renderPage(<TicketsPage />, { searchParams: "?origem=manual" });
    expect(await screen.findByText("Nenhum ticket manual neste período")).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Novo ticket manual" }).length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Mudar o período" })).toBeInTheDocument();
  });

  it("offers a manual ticket when the company has no scale", async () => {
    serveScales([]);
    serveTickets(() => []);
    renderPage(<TicketsPage />);
    expect(
      await screen.findByText("Cadastre a balança e ligue a automação a ela, ou digite um ticket manual."),
    ).toBeInTheDocument();
  });

  it("never offers Marcar como avulsa on a manual ticket", async () => {
    serveTickets(() => [manual]);
    renderPage(<TicketsPage />);
    await screen.findByRole("table");
    await userEvent.click(screen.getByRole("button", { name: "Ações do ticket M-12" }));
    expect(await screen.findByRole("menuitem", { name: "Ver ticket" })).toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: "Marcar como avulsa" })).not.toBeInTheDocument();
  });
});
