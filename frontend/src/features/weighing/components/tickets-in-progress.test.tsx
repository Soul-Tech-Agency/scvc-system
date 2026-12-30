import { focusManager } from "@tanstack/react-query";
import { act, configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aScale, aTicket, anOpenTicket } from "../test/factories";
import { renderPage, serveScales, serveTickets } from "../test/helpers";
import {
  IN_PROGRESS_DESCRIPTION,
  LOAD_FAILED_TEXT,
  NONE_TEXT,
  REFRESH_FAILED_TEXT,
  TicketsInProgress,
} from "./tickets-in-progress";
import { TicketsPage } from "./tickets-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type OpenTicketData = components["schemas"]["OpenTicketData"];

const MINUTE = 60_000;

function serveOpenTickets(
  rows: OpenTicketData[],
  { total = rows.length, lastReportedAt = new Date().toISOString() }: { total?: number; lastReportedAt?: string | null } = {},
) {
  const queries: string[] = [];
  server.use(
    http.get("/open-tickets", ({ request, response }) => {
      queries.push(new URL(request.url).searchParams.toString());
      return response(200).json({ data: rows, meta: { page: 1, per_page: 100, total }, last_reported_at: lastReportedAt });
    }),
  );
  return queries;
}

function failOpenTickets() {
  server.use(
    http.get("/open-tickets", ({ response }) => response(500).json(errorBody("internal", "Erro interno."))),
  );
}

function returnToTheWindow() {
  act(() => {
    focusManager.setFocused(false);
    focusManager.setFocused(true);
  });
}

const block = () => screen.findByRole("region", { name: /^Em andamento na balança/ });

describe("TicketsInProgress", () => {
  beforeEach(() => resetNavigation());

  afterEach(() => {
    vi.useRealTimers();
    focusManager.setFocused(undefined);
    setViewportWidth(1280);
  });

  it("shows what the scale knows of each ticket, in the order of the answer", async () => {
    const queries = serveOpenTickets([
      anOpenTicket(),
      anOpenTicket({
        external_id: "9102",
        scale_code: "48301",
        direction: "outbound",
        situation: "awaiting_final_weight",
        product_name: "MILHO",
        producer_name: null,
        customer_name: "Cliente Um",
        tractor_plate: "DEF2G34",
        gross_weight_kg: 41_200,
        tare_weight_kg: 15_000,
      }),
    ]);
    renderPage(<TicketsInProgress showScale={false} />);

    expect(await screen.findByRole("heading", { level: 2, name: "Em andamento na balança (2)" })).toBeInTheDocument();
    expect(screen.getByText(IN_PROGRESS_DESCRIPTION)).toBeInTheDocument();
    const [first, second] = screen.getAllByRole("listitem");
    expect(first).toHaveTextContent(/48300.*Entrada.*SOJA.*Produtor Um.*ABC1D23.*Bruto 33\.000\skg/);
    expect(first).toHaveTextContent(/Pesando · primeira pesagem 13\/10\/2026 14:20/);
    expect(first).not.toHaveTextContent("Tara");
    expect(first).not.toHaveTextContent("Balança da matriz");
    expect(first).not.toHaveTextContent("Atualizado pela balança");
    expect(second).toHaveTextContent(/48301.*Saída.*MILHO.*Cliente Um.*DEF2G34.*Bruto 41\.200\skg.*Tara 15\.000\skg/);
    expect(second).toHaveTextContent("Aguardando o peso final");
    expect(within(await block()).queryByRole("link")).not.toBeInTheDocument();
    expect(queries).toEqual(["per_page=100"]);
  });

  it("leaves out what the scale does not know yet, and names the scale when there are several", async () => {
    serveOpenTickets([
      anOpenTicket({
        scale_code: null,
        direction: null,
        product_name: null,
        producer_name: null,
        tractor_plate: null,
        gross_weight_kg: null,
        first_weighing_at: null,
      }),
    ]);
    renderPage(<TicketsInProgress showScale />);

    expect((await screen.findByRole("listitem")).textContent).toBe("Sem númeroPesando · Balança da matriz");
  });

  it("says when the scale last reported an old list", async () => {
    serveOpenTickets([
      anOpenTicket({ reported_at: new Date(Date.now() - 11 * MINUTE).toISOString() }),
      anOpenTicket({ external_id: "9102", reported_at: new Date(Date.now() - 9 * MINUTE).toISOString() }),
    ]);
    renderPage(<TicketsInProgress showScale={false} />);

    const [old, recent] = await screen.findAllByRole("listitem");
    expect(old).toHaveTextContent(/Atualizado pela balança em \d{2}\/\d{2}\/\d{4} \d{2}:\d{2}/);
    expect(recent).not.toHaveTextContent("Atualizado pela balança");
  });

  it("says how many it shows when there are more", async () => {
    serveOpenTickets([anOpenTicket()], { total: 120 });
    renderPage(<TicketsInProgress showScale={false} />);

    expect(await screen.findByText("Mostrando 1 de 120.")).toBeInTheDocument();
  });

  it("draws nothing until a scale reported once, then shows by itself", async () => {
    const queries = serveOpenTickets([], { lastReportedAt: null });
    renderPage(<TicketsInProgress showScale={false} />);

    expect(screen.queryByRole("region")).not.toBeInTheDocument();
    await vi.waitFor(() => expect(queries).toHaveLength(1));
    expect(screen.queryByRole("region")).not.toBeInTheDocument();

    serveOpenTickets([anOpenTicket()]);
    returnToTheWindow();

    expect(await block()).toBeInTheDocument();
  });

  it("says there is none when the scale reported an empty list", async () => {
    serveOpenTickets([]);
    renderPage(<TicketsInProgress showScale={false} />);

    expect(await screen.findByText(NONE_TEXT)).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2 })).toHaveTextContent(/^Em andamento na balança$/);
    expect(screen.queryByRole("list")).not.toBeInTheDocument();
  });

  it("does not say there is none when the empty list is old", async () => {
    serveOpenTickets([], { lastReportedAt: new Date(Date.now() - 11 * MINUTE).toISOString() });
    renderPage(<TicketsInProgress showScale={false} />);

    expect(await block()).toHaveTextContent(/Atualizado pela balança em \d{2}\/\d{2}\/\d{4} \d{2}:\d{2}/);
    expect(screen.queryByText(NONE_TEXT)).not.toBeInTheDocument();
  });

  it("reads again every 30 seconds, and stops while the window is hidden", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const queries = serveOpenTickets([anOpenTicket()]);
    renderPage(<TicketsInProgress showScale={false} />);
    await screen.findByRole("listitem");
    expect(queries).toHaveLength(1);

    await act(() => vi.advanceTimersByTimeAsync(30_000));
    await vi.waitFor(() => expect(queries).toHaveLength(2));

    act(() => focusManager.setFocused(false));
    await act(() => vi.advanceTimersByTimeAsync(120_000));
    expect(queries).toHaveLength(2);
  });

  it("shows the first three on a phone, and all of them on request", async () => {
    setViewportWidth(390);
    serveOpenTickets(["9101", "9102", "9103", "9104"].map((id) => anOpenTicket({ external_id: id, scale_code: id })));
    renderPage(<TicketsInProgress showScale={false} />);

    expect(await screen.findAllByRole("listitem")).toHaveLength(3);
    const button = screen.getByRole("button", { name: "Ver todos (4)" });
    expect(button).toHaveAttribute("aria-expanded", "false");
    await userEvent.click(button);

    expect(screen.getAllByRole("listitem")).toHaveLength(4);
    expect(screen.getByRole("button", { name: "Ver menos" })).toHaveFocus();
  });

  it("shows all of them on a wide screen, without the button", async () => {
    serveOpenTickets(["9101", "9102", "9103", "9104"].map((id) => anOpenTicket({ external_id: id })));
    renderPage(<TicketsInProgress showScale={false} />);

    expect(await screen.findAllByRole("listitem")).toHaveLength(4);
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });

  it("shows a failure to load with a retry that recovers", async () => {
    failOpenTickets();
    renderPage(<TicketsInProgress showScale={false} />);

    expect(await screen.findByText(LOAD_FAILED_TEXT)).toBeInTheDocument();
    expect(screen.queryByText(NONE_TEXT)).not.toBeInTheDocument();

    serveOpenTickets([anOpenTicket()]);
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(await screen.findByRole("listitem")).toBeInTheDocument();
    expect(screen.queryByText(LOAD_FAILED_TEXT)).not.toBeInTheDocument();
  });

  it("reads again on returning to the window, and keeps the last answer when that fails", async () => {
    serveOpenTickets([anOpenTicket()]);
    renderPage(<TicketsInProgress showScale={false} />);
    await screen.findByRole("listitem");

    failOpenTickets();
    returnToTheWindow();

    expect(await screen.findByText(REFRESH_FAILED_TEXT)).toBeInTheDocument();
    expect(screen.getByRole("listitem")).toHaveTextContent("48300");
  });

  it("draws nothing when the API forbids it", async () => {
    let asked = 0;
    server.use(
      http.get("/open-tickets", ({ response }) => {
        asked += 1;
        return response(403).json(errorBody("forbidden", "Sem permissão."));
      }),
    );
    renderPage(<TicketsInProgress showScale={false} />);
    await vi.waitFor(() => expect(asked).toBeGreaterThan(0));
    await expect(screen.findByRole("region", undefined, { timeout: 300 })).rejects.toThrow();
  });
});

describe("TicketsPage with the tickets in progress", () => {
  beforeEach(() => {
    resetNavigation();
    serveScales([aScale()]);
  });

  it("keeps the tickets list working when they fail to load", async () => {
    failOpenTickets();
    serveTickets(() => [aTicket()]);
    renderPage(<TicketsPage />);

    expect(await screen.findByText(LOAD_FAILED_TEXT)).toBeInTheDocument();
    expect(await screen.findByRole("table", { name: "Lista de tickets da balança" })).toBeInTheDocument();
  });

  it("does not ask for them without ticket:read", async () => {
    const queries = serveOpenTickets([anOpenTicket()]);
    renderPage(<TicketsPage />, { membership: restrictedTo("scale:read") });

    expect(screen.queryByRole("region", { name: /Em andamento/ })).not.toBeInTheDocument();
    expect(queries).toEqual([]);
  });
});
