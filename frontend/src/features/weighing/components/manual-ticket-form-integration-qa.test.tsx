import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  aManualTicket,
  reachReview,
  renderManual,
  serveManual,
  serveRecords,
  stepHeading,
} from "../test/manual";
import { ManualTicketPage } from "./manual-ticket-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 8_000 });

const MATCH = { id: "t-1", code: "48213", origin: "scale" as const, second_weighing_at: "2026-12-15T12:00:00Z" };
const CLOSED = "A safra Soja 2025/26 está fechada. Reabra a safra para lançar um ticket nela.";

describe("ManualTicketPage with the shared review slot", () => {
  beforeEach(() => {
    resetNavigation();
    serveRecords();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-12-15T15:00:00Z"));
    sessionStorage.clear();
  });

  afterEach(() => vi.useRealTimers());

  it("draws the duplicate warning inside the review, after its description and before the first group", async () => {
    serveManual({ duplicates: () => ({ count: 1, matches: [MATCH] }) });
    renderManual(<ManualTicketPage />);
    await reachReview({ plate: "ABC1D23" });
    const warning = await screen.findByText(/Já existe o ticket 48213/);
    const description = screen.getByText("Confira os dados. Ainda não foi salvo nada.");
    const group = screen.getByRole("heading", { level: 3, name: /O ticket/ });
    expect(description.compareDocumentPosition(warning) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(warning.compareDocumentPosition(group) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("shows the closed harvest alert in the review, moves to the 2ª pesagem date, and has no serious axe violation", async () => {
    serveManual({ answer: () => ({ status: 422, code: "manual_ticket_harvest_closed", message: CLOSED }) });
    renderManual(<ManualTicketPage />);
    await reachReview();
    await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent(CLOSED);
    const group = screen.getByRole("heading", { level: 3, name: /O ticket/ });
    expect(alert.compareDocumentPosition(group) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(await seriousAxeViolations()).toEqual([]);
    await userEvent.click(within(alert).getByRole("button", { name: "Mudar a data" }));
    await stepHeading("As pesagens");
    await waitFor(() => expect(screen.getByRole("textbox", { name: /^2ª pesagem/ })).toHaveFocus());
    expect(screen.queryByText(CLOSED)).not.toBeInTheDocument();
  });

  it("drops the closed harvest alert once a later save succeeds", async () => {
    serveManual({
      answer: (_body, call) =>
        call === 1
          ? { status: 422, code: "manual_ticket_harvest_closed", message: CLOSED }
          : { status: 201, ticket: aManualTicket() },
    });
    renderManual(<ManualTicketPage />);
    await reachReview();
    await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
    await screen.findByText(CLOSED);
    await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
    await waitFor(() => expect(router.push).toHaveBeenCalled());
  });

  it("restarts a clerk without ticket:read on step 1 after the weight confirmation", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const served = serveManual();
    renderManual(<ManualTicketPage />, {
      membership: restrictedTo("manual_ticket:create", "product:read", "partner:read"),
    });
    await reachReview({ gross: "62300" });
    await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: "Confirmar e registrar" }));
    await stepHeading("O ticket");
    expect(served.created[0]).toMatchObject({ gross_weight_kg: 62300, weight_confirmed: true });
    expect(success).toHaveBeenCalledWith("Ticket manual M-12 registrado. Formulário limpo.");
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("keeps the producer out of the live regions and the toast of the clerk's restart", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveManual();
    renderManual(<ManualTicketPage />, {
      membership: restrictedTo("manual_ticket:create", "product:read", "partner:read"),
    });
    await reachReview({ plate: "ABC1D23" });
    await userEvent.click(screen.getByRole("button", { name: "Registrar ticket" }));
    await stepHeading("O ticket");
    for (const region of document.querySelectorAll('[role="status"], [aria-live]')) {
      expect(region.textContent).not.toContain("ABC1D23");
      expect(region.textContent).not.toContain("João da Silva");
    }
    for (const call of success.mock.calls) expect(String(call[0])).not.toContain("ABC1D23");
  });
});
