import { configure, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { TICKET_ID, aScale, aScaleRemoval } from "../test/factories";
import { renderPage, serveScales, serveTicket, serveTickets } from "../test/helpers";
import { aB3Ticket, aScaleChange, aScaleRedo } from "../test/scale-b3";
import { ScaleReviewPage } from "./scale-review-page";
import { TicketPage } from "./ticket-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 8_000 });

function serveSummary() {
  server.use(
    http.get("/scale-reviews/summary", ({ response }) =>
      response(200).json({ data: { removals: 1, changes: 1, reasons_pending: 0, months_closed: 0, awaiting_links: 0, rejected: 0, possible_duplicates: 0, can_decide: true } }),
    ),
  );
}

describe("Scale B3 accessibility", () => {
  beforeEach(() => {
    resetNavigation();
    vi.restoreAllMocks();
  });

  it("has no serious axe violations in the Alterações tab and its open dialog", async () => {
    serveSummary();
    serveScales([aScale()]);
    serveTickets(() => [aB3Ticket({ scale_change: aScaleChange() })]);
    const { container } = renderPage(<ScaleReviewPage />, { searchParams: "?aba=alteracoes" });

    await screen.findByRole("region", { name: "Ticket 48213" });
    expect(await seriousAxeViolations(container)).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Aceitar: ticket 48213" }));
    await screen.findByRole("alertdialog", { name: "Aceitar a alteração da balança no ticket 48213?" });
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("has no serious axe violations in the redo notice and the reason dialog with the picker", async () => {
    serveSummary();
    serveScales([aScale()]);
    serveTickets(() => [aB3Ticket({ scale_removal: aScaleRemoval({ reasons: ["auto_off"] }), scale_redos: [aScaleRedo()] })]);
    const { container } = renderPage(<ScaleReviewPage />);

    await screen.findByRole("region", { name: "Ticket 48213" });
    expect(await seriousAxeViolations(container)).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Confirmar: ticket 48214" }));
    await screen.findByRole("dialog", { name: "Motivo da exclusão" });
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("has no serious axe violations in the ticket page with Histórico and Transporte", async () => {
    serveTicket(
      aB3Ticket({
        corrected: true,
        scale_redos: [aScaleRedo({ role: "new", status: "confirmed" })],
        corrections: [
          {
            corrected_at: "2026-12-01T13:00:00Z",
            fields: ["gross_weight_kg"],
            reason: "Corrigido pela balança",
            user_id: null,
            user_name: null,
            source: "scale",
            changes: [{ field: "gross_weight_kg", before: "34300", after: "34200" }],
          },
        ],
      }),
    );
    const { container } = renderPage(<TicketPage id={TICKET_ID} />);

    await screen.findByRole("heading", { level: 2, name: /Histórico/ });
    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});
