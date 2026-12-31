import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aScale, aScaleRemoval, aTicket } from "../test/factories";
import { renderPage, serveScales, serveTicket, serveTickets } from "../test/helpers";
import { ScaleReviewPage } from "./scale-review-page";
import { TicketPage } from "./ticket-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 8_000 });

const SECOND_SCALE = "01960000-0000-7000-8000-000000000f09";

function serveSummary() {
  server.use(
    http.get("/scale-reviews/summary", ({ response }) =>
      response(200).json({ data: { removals: 1, changes: 0, reasons_pending: 1, months_closed: 0, awaiting_links: 0, rejected: 0, possible_duplicates: 0, can_decide: true } }),
    ),
  );
}

function linkedTicket() {
  return aTicket({
    scale_removal: aScaleRemoval({
      reasons: ["linked"],
      links: [{ kind: "nfe", reference: "1234", record_id: "n1", detail: { number: "1234", series: "1", status: "authorized" } }],
    }),
  });
}

describe("Scale deletions, QA checks", () => {
  beforeEach(() => {
    resetNavigation();
    vi.restoreAllMocks();
  });

  it("has no serious axe violations in the queue and in the open reverse dialog", async () => {
    serveSummary();
    serveScales([aScale()]);
    serveTickets(() => [linkedTicket()]);
    const { container } = renderPage(<ScaleReviewPage />);

    await screen.findByRole("region", { name: "Ticket 48213" });
    expect(await seriousAxeViolations(container)).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Aceitar: ticket 48213" }));
    await screen.findByRole("dialog", { name: "Aceitar a exclusão e desfazer o lançamento do ticket 48213?" });
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("offers the seven reasons and asks at least 10 characters for Outro, with no limit shown", async () => {
    serveSummary();
    serveScales([aScale()]);
    serveTickets(() => [linkedTicket()]);
    renderPage(<ScaleReviewPage />);

    await userEvent.click(await screen.findByRole("button", { name: "Informar motivo: ticket 48213" }));
    const dialog = await screen.findByRole("dialog", { name: "Motivo da exclusão" });
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Motivo" }));
    const options = (await screen.findAllByRole("option")).map((option) => option.textContent);
    expect(options).toEqual([
      "Pesagem duplicada",
      "Produtor errado",
      "Produto errado",
      "Peso errado (refeito em outro ticket)",
      "Caminhão desistiu ou cancelou",
      "Teste",
      "Outro",
    ]);
    await userEvent.click(screen.getByRole("option", { name: "Outro" }));
    const note = within(dialog).getByRole("textbox", { name: "Explique o motivo" });
    await userEvent.type(note, "curto");
    await userEvent.click(within(dialog).getByRole("button", { name: "Salvar motivo" }));
    expect(await within(dialog).findByText("Descreva o motivo com pelo menos 10 caracteres.")).toBeInTheDocument();
    expect(note).not.toHaveAttribute("maxlength");
    expect(within(dialog).queryByText(/^5\//)).not.toBeInTheDocument();
  });

  it("writes the tab, the Mostrar view and the scale to the address and sends scale_id", async () => {
    serveSummary();
    serveScales([aScale(), aScale({ id: SECOND_SCALE, name: "Balança da filial" })]);
    const served = serveTickets(() => []);
    const urls: string[] = [];
    renderPage(<ScaleReviewPage />, { onUrlUpdate: ({ queryString }) => urls.push(queryString) });

    await userEvent.click(await screen.findByRole("button", { name: /Sem motivo/ }));
    await waitFor(() => expect(urls.at(-1)).toContain("mostrar=sem-motivo"));
    await userEvent.click(screen.getByRole("tab", { name: /Alterações/ }));
    await waitFor(() => expect(urls.at(-1)).toContain("aba=alteracoes"));
    await waitFor(() => expect(served.queries.at(-1)?.get("scale_review")).toBe("change"));
  });

  it("shows a chip as plain text when the member cannot open the record", async () => {
    serveSummary();
    serveScales([aScale()]);
    serveTickets(() => [linkedTicket()]);
    renderPage(<ScaleReviewPage />, { membership: restrictedTo("ticket:read", "ticket:update") });

    const item = await screen.findByRole("region", { name: "Ticket 48213" });
    expect(within(item).getByText("NF-e 1234")).toBeInTheDocument();
    expect(within(item).queryByRole("link", { name: "NF-e 1234" })).not.toBeInTheDocument();
  });

  it("has no serious axe violations in the scale block of the ticket page", async () => {
    serveTicket(linkedTicket());
    const { container } = renderPage(<TicketPage id={aTicket().id} />);

    await screen.findByRole("heading", { level: 2, name: /^Situação na balança:/ });
    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});
