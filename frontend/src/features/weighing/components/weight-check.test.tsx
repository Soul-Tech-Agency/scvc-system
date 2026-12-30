import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { TICKET_ID, aTicket } from "../test/factories";
import { renderPage, serveTicket, serveTickets } from "../test/helpers";
import { WEIGHT_TO_CHECK } from "./ticket-badges";
import { TicketPage } from "./ticket-page";
import { TicketsPage } from "./tickets-page";
import { WEIGHT_IS_RIGHT, heavyWeightText } from "./weight-check";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });

const waiting = aTicket({ gross_weight_kg: 62_000, weight_check: { checked: null } });
const checked = aTicket({
  gross_weight_kg: 62_000,
  weight_check: {
    checked: {
      checked_at: "2026-12-29T13:00:00Z",
      user_id: "01960000-0000-7000-8000-000000000002",
      user_name: "Ana Souza",
    },
  },
});

describe("a ticket with a very heavy gross weight", () => {
  beforeEach(() => resetNavigation());

  it("waits until a person says the weight is right", async () => {
    let current = waiting;
    const sent: unknown[] = [];
    serveTicket(() => current);
    server.use(
      http.post("/tickets/{id}/weight-check", async ({ request, response }) => {
        sent.push(await request.json());
        current = checked;
        return response(200).json({ data: checked });
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    expect(await screen.findByText(heavyWeightText(62_000))).toBeInTheDocument();
    expect(screen.getByText(WEIGHT_TO_CHECK)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: WEIGHT_IS_RIGHT }));
    const dialog = await screen.findByRole("alertdialog", {
      name: /^O peso bruto de 62\.000\skg do ticket 48213 está certo\?$/,
    });
    expect(sent).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: WEIGHT_IS_RIGHT }));

    const line = await screen.findByText(/^Peso conferido por Ana Souza em /);
    expect(sent).toEqual([{ gross_weight_kg: 62_000 }]);
    await waitFor(() => expect(line.closest("[role='note']")).toHaveFocus());
    expect(screen.queryByText(WEIGHT_TO_CHECK)).not.toBeInTheDocument();
  });

  it("shows the new weight when it changed meanwhile and does not check the old one", async () => {
    let current = waiting;
    serveTicket(() => current);
    server.use(
      http.post("/tickets/{id}/weight-check", ({ response }) => {
        current = aTicket({ gross_weight_kg: 72_000, weight_check: { checked: null } });
        return response(422).json(errorBody("weight_changed", "O peso deste ticket mudou. Confira o novo peso."));
      }),
    );
    renderPage(<TicketPage id={TICKET_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: WEIGHT_IS_RIGHT }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.click(within(dialog).getByRole("button", { name: WEIGHT_IS_RIGHT }));

    expect(await screen.findByText("O peso deste ticket mudou. Confira o novo peso.")).toBeInTheDocument();
    expect(
      await screen.findByRole("alertdialog", { name: /^O peso bruto de 72\.000\skg do ticket 48213 está certo\?$/ }),
    ).toBeInTheDocument();
  });

  it("shows the warning without the button to who cannot change tickets", async () => {
    serveTicket(waiting);
    renderPage(<TicketPage id={TICKET_ID} />, { membership: restrictedTo("ticket:read") });

    expect(await screen.findByText(heavyWeightText(62_000))).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: WEIGHT_IS_RIGHT })).not.toBeInTheDocument();
  });

  it("is marked in the list and found by the filter", async () => {
    const served = serveTickets(() => [waiting]);
    renderPage(<TicketsPage />, { searchParams: "?peso=conferir" });

    expect((await screen.findAllByText(WEIGHT_TO_CHECK)).length).toBeGreaterThan(0);
    expect(served.queries.at(-1)?.get("weight_check_waiting")).toBe("true");
  });

  it("says when the weight passes 100.000 kg", () => {
    expect(heavyWeightText(100_000)).toContain("60.000 kg ou mais");
    expect(heavyWeightText(100_001)).toContain("passa de 100.000 kg");
  });
});
