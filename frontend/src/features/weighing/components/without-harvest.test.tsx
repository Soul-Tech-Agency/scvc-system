import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aScale, aTicket } from "../test/factories";
import { renderPage, serveScales, serveTickets } from "../test/helpers";
import { aManualTicket } from "../test/manual";
import { TicketsPage } from "./tickets-page";
import {
  ASKS_APPROVAL_AGAIN,
  LEAVE_WITHOUT_HARVEST,
  NOTHING_TO_CHANGE,
  SELECT_TICKETS_HELP,
  UNDO_WITHOUT_HARVEST,
} from "./without-harvest";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
const flag = vi.hoisted(() => ({ active: true, approval: true }));
vi.mock("../lib/without-harvest", () => ({
  get WITHOUT_HARVEST_ACTIVE() {
    return flag.active;
  },
}));
vi.mock("../lib/manual-ticket", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../lib/manual-ticket")>()),
  get MANUAL_APPROVAL_OFFERED() {
    return flag.approval;
  },
}));

vi.setConfig({ testTimeout: 30_000 });

const waiting = aTicket({ id: "t1", scale_code: "48211", stock_status: "awaiting_links" });
const rejected = aTicket({ id: "t2", scale_code: "48212", stock_status: "rejected", stock_rejection: "insufficient_stock" });
const posted = aTicket({ id: "t3", scale_code: "48213" });
const without = aTicket({ id: "t4", scale_code: "48214", stock_status: "reverted", without_harvest: true });

describe("tickets left without a harvest", () => {
  beforeEach(() => {
    resetNavigation();
    flag.active = true;
    flag.approval = true;
    serveScales([aScale()]);
  });

  const mark = async (code: string) => userEvent.click(await screen.findByRole("checkbox", { name: `Marcar o ticket ${code}` }));

  it("sends only the tickets out of the stock and shows one answer for each refused one", async () => {
    serveTickets(() => [waiting, rejected, posted]);
    const bodies: unknown[] = [];
    server.use(
      http.post("/tickets/without-harvest", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({
          data: [
            { ticket_id: "t1", scale_code: "48211", ok: true, code: null, message: null },
            {
              ticket_id: "t2",
              scale_code: "48212",
              ok: false,
              code: "manual_ticket_harvest_closed",
              message: "A safra Soja 2024/25 está fechada.",
            },
          ],
        });
      }),
    );
    renderPage(<TicketsPage />);

    await userEvent.click(await screen.findByRole("checkbox", { name: "Marcar todos os tickets desta página" }));
    expect(screen.getByText("3 tickets marcados")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: LEAVE_WITHOUT_HARVEST }));
    const dialog = await screen.findByRole("alertdialog", { name: "Deixar 2 tickets sem safra?" });
    expect(dialog).toHaveTextContent("Ficam como estão, porque já foram para o estoque: 48213.");
    await userEvent.click(within(dialog).getByRole("button", { name: LEAVE_WITHOUT_HARVEST }));

    const refused = await screen.findByText("48212: A safra Soja 2024/25 está fechada.");
    expect(refused.closest("[role='alert']")).toHaveTextContent("1 ticket não mudou:");
    expect(bodies).toEqual([{ ticket_ids: ["t1", "t2"], without_harvest: true }]);
    expect(screen.getByText("1 ticket marcado")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("region", { name: "Tickets marcados" })).toHaveFocus());
  });

  it("says that the manual tickets wait for approval again only while the approval is on", async () => {
    serveTickets(() => [waiting, aManualTicket({ id: "t5", stock_status: "reverted" })]);
    renderPage(<TicketsPage />);

    await mark("48211");
    await userEvent.click(screen.getByRole("button", { name: LEAVE_WITHOUT_HARVEST }));
    const dialog = await screen.findByRole("alertdialog", { name: "Deixar 1 ticket sem safra?" });
    expect(dialog).not.toHaveTextContent(ASKS_APPROVAL_AGAIN);
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));

    await mark("M-12");
    await userEvent.click(screen.getByRole("button", { name: LEAVE_WITHOUT_HARVEST }));
    const both = await screen.findByRole("alertdialog", { name: "Deixar 2 tickets sem safra?" });
    expect(both).toHaveTextContent(ASKS_APPROVAL_AGAIN);
    await userEvent.click(within(both).getByRole("button", { name: "Cancelar" }));

    flag.approval = false;
    await userEvent.click(await screen.findByRole("button", { name: LEAVE_WITHOUT_HARVEST }));
    expect(await screen.findByRole("alertdialog", { name: "Deixar 2 tickets sem safra?" })).not.toHaveTextContent(
      ASKS_APPROVAL_AGAIN,
    );
  });

  it("keeps the title while the list reloads after saving", async () => {
    let saved = false;
    serveTickets(() => [saved ? { ...waiting, without_harvest: true } : waiting]);
    server.use(
      http.post("/tickets/without-harvest", ({ response }) => {
        saved = true;
        return response(200).json({
          data: [{ ticket_id: "t1", scale_code: "48211", ok: true, code: null, message: null }],
        });
      }),
    );
    renderPage(<TicketsPage />);

    await mark("48211");
    await userEvent.click(screen.getByRole("button", { name: LEAVE_WITHOUT_HARVEST }));
    const dialog = await screen.findByRole("alertdialog", { name: "Deixar 1 ticket sem safra?" });
    const texts = new Set<string | null>();
    const observer = new MutationObserver(() => texts.add(dialog.textContent));
    observer.observe(dialog, { subtree: true, childList: true, characterData: true });
    await userEvent.click(within(dialog).getByRole("button", { name: LEAVE_WITHOUT_HARVEST }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    observer.disconnect();
    expect(await screen.findByText("Sem safra")).toBeInTheDocument();
    expect(texts.size).toBeGreaterThan(0);
    expect([...texts].filter((text) => !text?.includes("Deixar 1 ticket sem safra?"))).toEqual([]);
  });

  it("names each ticket the batch did not confirm", async () => {
    serveTickets(() => [waiting, rejected]);
    const message = "Algo deu errado antes de confirmar este ticket. Confira na lista e tente novamente.";
    server.use(
      http.post("/tickets/without-harvest", ({ response }) =>
        response(200).json({
          data: [
            { ticket_id: "t1", scale_code: "48211", ok: true, code: null, message: null },
            { ticket_id: "t2", scale_code: null, ok: false, code: "internal", message },
          ],
        }),
      ),
    );
    renderPage(<TicketsPage />);

    await mark("48211");
    await mark("48212");
    await userEvent.click(screen.getByRole("button", { name: LEAVE_WITHOUT_HARVEST }));
    const dialog = await screen.findByRole("alertdialog", { name: "Deixar 2 tickets sem safra?" });
    await userEvent.click(within(dialog).getByRole("button", { name: LEAVE_WITHOUT_HARVEST }));

    expect(await screen.findByText(`48212: ${message}`)).toBeInTheDocument();
  });

  it("undoes the choice of the tickets that have it", async () => {
    serveTickets(() => [waiting, without]);
    const bodies: unknown[] = [];
    server.use(
      http.post("/tickets/without-harvest", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({
          data: [{ ticket_id: "t4", scale_code: "48214", ok: true, code: null, message: null }],
        });
      }),
    );
    renderPage(<TicketsPage />);

    expect(await screen.findByText("Sem safra")).toBeInTheDocument();
    await mark("48211");
    expect(screen.queryByRole("button", { name: UNDO_WITHOUT_HARVEST })).not.toBeInTheDocument();
    await mark("48214");
    await userEvent.click(screen.getByRole("button", { name: UNDO_WITHOUT_HARVEST }));
    const dialog = await screen.findByRole("alertdialog", { name: "Desfazer “Sem safra” em 1 ticket?" });
    await userEvent.click(within(dialog).getByRole("button", { name: UNDO_WITHOUT_HARVEST }));

    await waitFor(() => expect(bodies).toEqual([{ ticket_ids: ["t4"], without_harvest: false }]));
  });

  it("has nothing to confirm when every marked ticket is in the stock", async () => {
    serveTickets(() => [posted]);
    renderPage(<TicketsPage />);

    await mark("48213");
    await userEvent.click(screen.getByRole("button", { name: LEAVE_WITHOUT_HARVEST }));
    const dialog = await screen.findByRole("alertdialog");
    expect(dialog).toHaveTextContent(NOTHING_TO_CHANGE);
    expect(within(dialog).getByRole("button", { name: LEAVE_WITHOUT_HARVEST })).toBeDisabled();
  });

  it("is hidden while it is off and from who cannot change tickets", async () => {
    serveTickets(() => [waiting]);
    const reader = renderPage(<TicketsPage />, { membership: restrictedTo("ticket:read") });
    await screen.findByRole("table", { name: "Lista de tickets da balança" });
    expect(screen.queryByText(SELECT_TICKETS_HELP)).not.toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    reader.unmount();

    flag.active = false;
    renderPage(<TicketsPage />);
    await screen.findByRole("table", { name: "Lista de tickets da balança" });
    expect(screen.queryByText(SELECT_TICKETS_HELP)).not.toBeInTheDocument();
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
  });
});
