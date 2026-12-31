import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { ScaleChange } from "../api/scale-changes";
import { TICKET_ID, aScale, aScaleRemoval, aTicket } from "../test/factories";
import { renderPage, serveScales, serveTicket, serveTickets } from "../test/helpers";
import { aB3Ticket, aScaleChange } from "../test/scale-b3";
import { ScaleReviewPage } from "./scale-review-page";
import { TicketPage } from "./ticket-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 8_000 });

const WAITING =
  "Este ticket é de 10/2026, que está fechado. Nada foi lançado no estoque nem na venda. Quando o mês for reaberto, ele entra sozinho.";
const HELD =
  "Este ticket pode ser o refeito do ticket 48210, excluído na balança. Enquanto ninguém decidir o 48210 em “Exclusões”, este não entra no estoque.";
const CLERK = { membership: restrictedTo("ticket:read", "ticket:update") };

const waiting = () =>
  aTicket({ stock_status: "rejected", stock_rejection: "period_closed", closed_month: "2026-10" });

const maybeRedone = (closed_month: string | null) => ({
  ...waiting(),
  closed_month,
  old_ticket_in_review: { ticket_id: "01960000-0000-7000-8000-000000000e01", scale_code: "48210" },
});

const held = (overrides: Partial<ScaleChange> = {}) =>
  aB3Ticket({
    stock_status: "posted",
    gross_weight_kg: 34_300,
    tare_weight_kg: 14_300,
    scale_change: aScaleChange({
      reasons: ["month_closed"],
      changes: [{ field: "gross_weight_kg", before: "34300", after: "34180" }],
      closed_month: "2026-10",
      ...overrides,
    }),
  });

function serveSummary() {
  server.use(
    http.get("/scale-reviews/summary", ({ response }) =>
      response(200).json({
        data: {
          removals: 1,
          changes: 1,
          reasons_pending: 0,
          months_closed: 2,
          awaiting_links: 0,
          rejected: 0,
          possible_duplicates: 0,
          can_decide: true,
        },
      }),
    ),
  );
}

beforeEach(() => {
  resetNavigation();
  vi.restoreAllMocks();
});

describe("a ticket of a closed month", () => {
  it("tells the owner to reopen it, and anyone else who can", async () => {
    serveTicket(waiting());
    const page = renderPage(<TicketPage id={TICKET_ID} />);
    expect(await screen.findByText(WAITING)).toBeInTheDocument();
    expect(screen.getByText("Reabra o mês para lançar.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Relançar no estoque" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
    page.unmount();

    serveTicket(waiting());
    renderPage(<TicketPage id={TICKET_ID} />, CLERK);
    expect(await screen.findByText("Só um dono pode reabrir o mês.")).toBeInTheDocument();
    expect(screen.queryByText("Reabra o mês para lançar.")).not.toBeInTheDocument();
  });

  it("says it is about to enter once the month is open again", async () => {
    serveTicket({ ...waiting(), closed_month: null });
    renderPage(<TicketPage id={TICKET_ID} />);
    expect(
      await screen.findByText(
        "Este ticket entra no estoque em instantes. Se ele pode ser o refeito de um ticket excluído na balança, entra depois que o antigo for revisado.",
      ),
    ).toBeInTheDocument();
  });

  it.each([
    ["open", null, HELD, false],
    ["closed", "2026-10", `${HELD} O mês 10/2026 também está fechado.`, true],
  ])("names the old ticket that holds it, with the month %s, and leads to its review", async (_state, month, text, closed) => {
    serveTicket(maybeRedone(month));
    renderPage(<TicketPage id={TICKET_ID} />);
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Abrir Exclusões" })).toHaveAttribute("href", "/balanca/revisao?aba=exclusoes");
    expect(screen.queryByText("Reabra o mês para lançar.") !== null).toBe(closed);
    expect(screen.queryByText(/entra sozinho|em instantes/)).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("names the old ticket in the review too", async () => {
    serveSummary();
    serveScales([aScale()]);
    serveTickets(() => [maybeRedone("2026-10")]);
    renderPage(<ScaleReviewPage />, { searchParams: "?aba=mes-fechado" });

    const item = await screen.findByRole("region", { name: "Ticket 48213" });
    expect(within(item).getByText(`${HELD} O mês 10/2026 também está fechado.`)).toBeInTheDocument();
    expect(within(item).getByRole("link", { name: "Abrir Exclusões" })).toHaveAttribute(
      "href",
      "/balanca/revisao?aba=exclusoes",
    );
  });

  it("is listed in the review with the count of the ones waiting", async () => {
    serveSummary();
    serveScales([aScale()]);
    const served = serveTickets(() => [waiting()]);
    renderPage(<ScaleReviewPage />, { searchParams: "?aba=mes-fechado" });

    const item = await screen.findByRole("region", { name: "Ticket 48213" });
    expect(served.queries.at(-1)?.get("scale_review")).toBe("month_closed");
    expect(within(item).getByText(WAITING)).toBeInTheDocument();
    expect(await screen.findByRole("tab", { name: "Mês fechado, 2 esperando" })).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it.each([
    ["2026-10", true],
    [null, false],
  ])("warns before undoing when its month is %s", async (month, warned) => {
    serveTicket(aTicket({ stock_status: "posted", closed_month: month }));
    renderPage(<TicketPage id={TICKET_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Desfazer lançamento" }));
    const dialog = await screen.findByRole("alertdialog");
    const warning = within(dialog).queryByText(
      "O mês 10/2026 está fechado. O estorno leva a data do lançamento, então um dono precisa reabrir o mês antes.",
    );
    expect(warning !== null).toBe(warned);
  });
});

describe("a correction from the scale in a closed month", () => {
  const TEXT =
    "A balança corrigiu o peso deste ticket de 20.000 kg para 19.880 kg, mas o mês 10/2026 está fechado. Nada mudou no estoque nem na venda.";

  it("shows both weights on the ticket and who can go on", async () => {
    serveTicket(held());
    const page = renderPage(<TicketPage id={TICKET_ID} />);
    expect(await screen.findByText(TEXT)).toBeInTheDocument();
    expect(screen.getByText("Reabra o mês para aplicar a correção.")).toBeInTheDocument();
    page.unmount();

    serveTicket(held());
    renderPage(<TicketPage id={TICKET_ID} />, CLERK);
    expect(
      await screen.findByText("Um dono precisa reabrir o mês para aplicar a correção."),
    ).toBeInTheDocument();
  });

  it("can only be applied in the review once the month is open again", async () => {
    serveSummary();
    serveScales([aScale()]);
    serveTickets(() => [held()]);
    const page = renderPage(<ScaleReviewPage />, { searchParams: "?aba=alteracoes" });
    expect(await screen.findByText(TEXT)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Aceitar/ })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Manter como está/ })).toBeInTheDocument();
    page.unmount();

    serveTickets(() => [held({ closed_month: null })]);
    renderPage(<ScaleReviewPage />, { searchParams: "?aba=alteracoes" });
    expect(await screen.findByText("Já dá para aplicar a correção.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /^Aceitar/ })).toBeInTheDocument();
  });

  it("says why a deletion at the scale undid nothing", async () => {
    serveSummary();
    serveScales([aScale()]);
    serveTickets(() => [
      aTicket({ stock_status: "posted", scale_removal: aScaleRemoval({ reasons: ["month_closed"] }) }),
    ]);
    renderPage(<ScaleReviewPage />);
    expect(
      await screen.findByText("O mês deste ticket estava fechado, então o sistema não desfez nada sozinho."),
    ).toBeInTheDocument();
  });
});
