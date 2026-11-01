import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";

import { addDays, todayInBrasilia } from "@/lib/period";
import { aPartner, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { CARRIER_ID, aFreight } from "../test/factories";
import { lastQuery, renderPage, servePartners, serveFreights } from "../test/helpers";
import { FreightsPage } from "./freights-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const paid = aFreight();

describe("FreightsPage: dates and periods", () => {
  it("writes the registration date in Brasília time, not in UTC", async () => {
    serveFreights(() => [
      aFreight({ created_at: "2026-10-14T01:30:00Z" }),
      aFreight({ id: "f2", carrier_name: "Transp. Beta", created_at: "2026-10-14T02:59:59Z" }),
      aFreight({ id: "f3", carrier_name: "Transp. Gama", created_at: "2026-10-14T03:00:00Z" }),
    ]);
    renderPage(<FreightsPage />);

    const table = await screen.findByRole("table", { name: "Lista de fretes" });
    const rowOf = (name: string) => within(table).getByRole("link", { name }).closest("tr");
    expect(rowOf("Transp. Alfa")?.textContent).toContain("Registrado em 13/10/2026");
    expect(rowOf("Transp. Beta")?.textContent).toContain("Registrado em 13/10/2026");
    expect(rowOf("Transp. Gama")?.textContent).toContain("Registrado em 14/10/2026");
  });

  it("sends the last 30 days as dates by default, and only the day", async () => {
    const freights = serveFreights(() => [paid]);
    renderPage(<FreightsPage />);
    await screen.findByRole("table");

    const today = todayInBrasilia();
    expect(lastQuery(freights).get("from")).toBe(addDays(today, -29));
    expect(lastQuery(freights).get("to")).toBe(today);
    expect(screen.getByRole("button", { name: /Período: Últimos 30 dias/ })).toBeInTheDocument();
  });

  it("offers the whole history as a period and sends no dates for it", async () => {
    const freights = serveFreights(() => [paid]);
    renderPage(<FreightsPage />);
    await screen.findByRole("table");

    await userEvent.click(screen.getByRole("button", { name: /Últimos 30 dias/ }));
    expect(screen.getAllByRole("radio").map((option) => option.textContent)).toEqual([
      "Hoje",
      "Ontem",
      "Últimos 7 dias",
      "Últimos 30 dias",
      "Este mês",
      "Mês passado",
      "Todo o período",
      "Personalizado",
    ]);
    await userEvent.click(screen.getByRole("radio", { name: "Todo o período" }));
    await waitFor(() => expect(lastQuery(freights).has("from")).toBe(false));
    expect(lastQuery(freights).has("to")).toBe(false);
  });

  it("goes back to the first page when a filter changes", async () => {
    const freights = serveFreights(() => [paid]);
    renderPage(<FreightsPage />, { searchParams: "?pagina=2" });
    await screen.findByRole("table");

    await userEvent.click(screen.getByRole("combobox", { name: "Quem paga: Todos" }));
    await userEvent.click(screen.getByRole("option", { name: "A companhia paga" }));
    await waitFor(() => expect(lastQuery(freights).get("company_pays")).toBe("true"));
    expect(lastQuery(freights).get("page")).toBe("1");
  });
});

describe("FreightsPage: states", () => {
  it("shows a network failure with a retry that loads the list", async () => {
    let failing = true;
    server.use(
      http.get("/freights", ({ response }) =>
        failing
          ? HttpResponse.error()
          : response(200).json({ data: [paid], meta: { page: 1, per_page: 20, total: 1 } }),
      ),
    );
    renderPage(<FreightsPage />);

    expect(
      await screen.findByText("Sem conexão com o servidor. Confira a internet e tente de novo."),
    ).toBeInTheDocument();
    failing = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("link", { name: "Transp. Alfa" })).toBeInTheDocument();
  });

  it("shows a 500 with the API's message", async () => {
    server.use(
      http.get("/freights", ({ response }) => response(500).json(errorBody("internal", "Erro interno. Tente novamente."))),
    );
    renderPage(<FreightsPage />);

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });

  it("shows the forbidden state when the API answers 403", async () => {
    server.use(
      http.get("/freights", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<FreightsPage />);

    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("replaces the carrier filter the member may not read and keeps the others", async () => {
    serveFreights(() => [paid]);
    renderPage(<FreightsPage />, { membership: restrictedTo("freight:read") });
    await screen.findByRole("table");

    expect(screen.getByText("Você não tem permissão para ver os parceiros.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Quem paga: Todos" })).toBeInTheDocument();
  });

  it("filters by a carrier chosen from the partners", async () => {
    const freights = serveFreights(() => [paid]);
    servePartners([aPartner({ id: CARRIER_ID, name: "Transp. Alfa", types: ["carrier"] })]);
    renderPage(<FreightsPage />);
    await screen.findByRole("table");

    await userEvent.click(screen.getByRole("combobox", { name: "Transportadora: Todas" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Transp\. Alfa/ }));
    await waitFor(() => expect(lastQuery(freights).get("carrier_id")).toBe(CARRIER_ID));
  });

  it("offers a reader only Ver and no create button", async () => {
    serveFreights(() => [paid]);
    renderPage(<FreightsPage />, { membership: restrictedTo("freight:read") });

    await userEvent.click(await screen.findByRole("button", { name: "Ações do frete de Transp. Alfa" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual(["Ver"]);
    expect(screen.queryByRole("link", { name: "Registrar frete" })).not.toBeInTheDocument();
  });

  it("shows a dash with a hidden reason for a freight with no informed value", async () => {
    serveFreights(() => [
      aFreight({ company_pays: false, payment: null, informed_value: null, title_id: null, title_next_due_on: null }),
    ]);
    renderPage(<FreightsPage />);

    const table = await screen.findByRole("table", { name: "Lista de fretes" });
    expect(within(table).getAllByText("não informado").length).toBeGreaterThan(0);
    expect(within(table).getAllByText("não se aplica").length).toBeGreaterThan(0);
  });

  it("shows the removed carrier and the freight without a ticket", async () => {
    serveFreights(() => [aFreight({ carrier_name: null, ticket_id: null, ticket_scale_code: null })]);
    renderPage(<FreightsPage />);

    const table = await screen.findByRole("table", { name: "Lista de fretes" });
    expect(within(table).getByRole("link", { name: "Transportadora removida" })).toBeInTheDocument();
    expect(within(table).queryByRole("link", { name: /^Ticket/ })).not.toBeInTheDocument();
  });

  it("lists each freight as a block on a phone with the due date last", async () => {
    setViewportWidth(360);
    serveFreights(() => [paid]);
    renderPage(<FreightsPage />);

    expect(await screen.findByRole("link", { name: "Transp. Alfa" })).toBeInTheDocument();
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(screen.getByText(/^Vence/)).toHaveTextContent("Vence 20/11/2026");
    expect(screen.queryByRole("combobox", { name: "Quem paga: Todos" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Filtros" }));
    const sheet = await screen.findByRole("dialog", { name: "Filtros" });
    expect(within(sheet).getByRole("button", { name: /^Período:/ })).toBeInTheDocument();
    expect(within(sheet).getByRole("combobox", { name: "Quem paga: Todos" })).toBeInTheDocument();
  });
});
