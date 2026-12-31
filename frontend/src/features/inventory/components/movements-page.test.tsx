import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { delay } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { aCompany, aMovement, aMovementLine, errorBody, aPartnerDetail } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { lastQuery, renderPage, serveMovements } from "../test/helpers";
import { MovementsPage } from "./movements-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const purchase = aMovement({ id: "m1" });
const dieselExit = aMovement({
  id: "m2",
  kind: "exit",
  origin: "manual",
  origin_id: null,
  transfer_purpose: null,
  used_in_harvest_id: "h1",
  used_in_harvest_name: "Soja 2025/26",
  occurred_at: "2026-10-14T17:30:00Z",
  lines: [
    aMovementLine({
      product_name: "Diesel S10",
      category: "fuel",
      subcategory: "diesel_s10",
      unit: "liter",
      harvest_id: null,
      harvest_name: null,
      quantity: -1_200_000,
      cost: -732_000,
    }),
  ],
});
const ticketEntry = aMovement({
  id: "m3",
  kind: "entry",
  origin: "ticket",
  origin_id: "t1",
  transfer_purpose: null,
  reversed_by_id: "m9",
  lines: [aMovementLine({ owner_id: "p1", owner_name: "João da Silva", quantity: 12_500_000 })],
});

describe("MovementsPage", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-15T15:00:00Z"));
  });

  afterEach(() => vi.useRealTimers());

  it("lists the movements with kind, owners, harvest, origin, signed quantity, and date", async () => {
    serveMovements(() => [purchase, dieselExit, ticketEntry], 87);
    renderPage(<MovementsPage />);

    const table = await screen.findByRole("table", { name: "Movimentos de estoque" });
    const rows = within(table).getAllByRole("row");
    expect(within(rows[1]).getByRole("link", { name: "Soja" })).toHaveAttribute("href", "/estoque/movimentos/m1");
    expect(rows[1]).toHaveTextContent("Transferência");
    expect(rows[1]).toHaveTextContent("João da Silva → Estoque da companhia");
    expect(rows[1]).toHaveTextContent("12.000 kg");
    expect(rows[1]).not.toHaveTextContent("+12.000");
    expect(within(rows[1]).getAllByRole("link", { name: "Compra" })[0]).toHaveAttribute(
      "href",
      "/comercial/compras/01960000-0000-7000-8000-000000000201",
    );
    expect(rows[2]).toHaveTextContent("Saída");
    expect(rows[2]).toHaveTextContent("Usado em Soja 2025/26");
    expect(rows[2]).toHaveTextContent("−1.200 L");
    expect(rows[2]).toHaveTextContent("14/10/2026 14:30");
    expect(rows[2]).toHaveTextContent("Manual");
    expect(rows[3]).toHaveTextContent("Entrada");
    expect(rows[3]).toHaveTextContent("Estornado");
    expect(rows[3]).toHaveTextContent("+12.500 kg");
    expect(within(rows[3]).getAllByRole("link", { name: "Ticket" })[0]).toHaveAttribute("href", "/balanca/tickets/t1");
    expect(screen.getByText("87 movimentos")).toBeInTheDocument();
  });

  it("asks for the last 30 days by default, in Brasília time", async () => {
    const served = serveMovements(() => [purchase]);
    renderPage(<MovementsPage />);

    await screen.findByRole("table", { name: "Movimentos de estoque" });
    const query = lastQuery(served);
    expect(query.get("from")).toBe("2026-09-16T00:00:00.000-03:00");
    expect(query.get("to")).toBe("2026-10-15T23:59:59.999-03:00");
    expect(screen.getByRole("button", { name: "Período: Últimos 30 dias" })).toBeInTheDocument();
  });

  it("maps the URL filters to the API, one parameter or the other", async () => {
    const served = serveMovements(() => [purchase]);
    renderPage(<MovementsPage />, {
      searchParams: "?tipo=exit&produto=d1&dono=companhia&safra=sem-safra&usada_na_safra=h1",
    });

    await screen.findByRole("table", { name: "Movimentos de estoque" });
    const query = lastQuery(served);
    expect(query.get("kind")).toBe("exit");
    expect(query.get("product_id")).toBe("d1");
    expect(query.get("company_stock")).toBe("true");
    expect(query.get("without_harvest")).toBe("true");
    expect(query.get("used_in_harvest_id")).toBe("h1");
    expect(query.has("owner_id")).toBe(false);
    expect(query.has("harvest_id")).toBe(false);
  });

  it("shows a loading text in the owner chip until the name arrives, then the name", async () => {
    server.use(
      http.get("/partners/{id}", async ({ response }) => {
        await delay(300);
        return response(200).json({ data: aPartnerDetail({ id: "p9", name: "Maria Souza" }) });
      }),
    );
    serveMovements(() => [ticketEntry]);
    renderPage(<MovementsPage />, { searchParams: "?dono=p9" });

    expect(await screen.findByRole("button", { name: "Dono: … (remover filtro)" })).toBeInTheDocument();
    expect(screen.queryByText(/não encontrado/)).not.toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Dono: Maria Souza (remover filtro)" })).toBeInTheDocument();
  });

  it("opens a record's movements with no period and a removable origin chip", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveMovements(() => [ticketEntry]);
    renderPage(<MovementsPage />, { searchParams: "?origem=ticket&origem_id=t1", onUrlUpdate });

    await screen.findByRole("table", { name: "Movimentos de estoque" });
    let query = lastQuery(served);
    expect(query.get("origin")).toBe("ticket");
    expect(query.get("origin_id")).toBe("t1");
    expect(query.has("from")).toBe(false);
    expect(screen.getByText("Origem: Ticket")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Origem: Ticket (remover filtro)" }));

    await waitFor(() => expect(lastQuery(served).has("origin")).toBe(false));
    query = lastQuery(served);
    expect(query.get("from")).toBe("2026-09-16T00:00:00.000-03:00");
    expect(screen.getByRole("button", { name: /^Mais filtros/ })).toHaveFocus();
  });

  it("opens a harvest closing's movements", async () => {
    const served = serveMovements(() => [ticketEntry]);
    renderPage(<MovementsPage />, { searchParams: "?origem=harvest_closing&origem_id=f1" });

    await screen.findByRole("table", { name: "Movimentos de estoque" });
    expect(lastQuery(served).get("origin")).toBe("harvest_closing");
    expect(lastQuery(served).get("origin_id")).toBe("f1");
    expect(screen.getByText("Origem: Fechamento de safra")).toBeInTheDocument();
  });

  it("filters by kind and goes back to page 1", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    const served = serveMovements(() => [dieselExit]);
    renderPage(<MovementsPage />, { searchParams: "?pagina=3", onUrlUpdate });

    await screen.findByRole("table", { name: "Movimentos de estoque" });
    await userEvent.click(screen.getByRole("combobox", { name: "Tipo: Todos" }));
    await userEvent.click(await screen.findByRole("option", { name: "Perda" }));

    await waitFor(() => expect(lastQuery(served).get("kind")).toBe("loss"));
    expect(lastQuery(served).get("page")).toBe("1");
    expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe("?tipo=loss");
  });

  it("invites to change the period when the default view is empty", async () => {
    serveMovements(() => []);
    renderPage(<MovementsPage />);

    expect(await screen.findByRole("heading", { name: "Nenhum movimento neste período" })).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Registrar movimento" })).toHaveLength(2);
    await userEvent.click(screen.getByRole("button", { name: "Mudar o período" }));

    expect(await screen.findByRole("radio", { name: "Últimos 7 dias" })).toBeInTheDocument();
  });

  it("says nothing was found under filters and clears them back to 30 days", async () => {
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    serveMovements(() => []);
    renderPage(<MovementsPage />, { searchParams: "?tipo=loss&periodo=7d", onUrlUpdate });

    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
    await userEvent.click(screen.getAllByRole("button", { name: "Limpar filtros" })[0]);

    await waitFor(() => expect(onUrlUpdate.mock.lastCall?.[0].queryString).toBe(""));
  });

  it("reads a transfer between companies from the active company's line", async () => {
    const between = aMovement({
      id: "m5",
      origin: "manual",
      origin_id: null,
      transfer_purpose: null,
      lines: [
        aMovementLine({ line: 1, company_id: "c9", company_name: "Cerealista Filial", product_id: null, product_name: null, category: null, subcategory: null, unit: null, harvest_id: null, harvest_name: null, quantity: -5_000_000 }),
        aMovementLine({ line: 2, quantity: 5_000_000 }),
      ],
    });
    serveMovements(() => [between]);
    const { unmount } = renderPage(<MovementsPage />);

    const row = within(await screen.findByRole("table", { name: "Movimentos de estoque" })).getAllByRole("row")[1];
    expect(row).toHaveTextContent("Cerealista Filial → Estoque da companhia");
    expect(within(row).getByRole("cell", { name: "não informado → Soja 2025/26" })).toHaveTextContent("—não informado → Soja 2025/26");
    expect(within(row).getByRole("link", { name: "Soja" })).toBeInTheDocument();
    unmount();

    setViewportWidth(360);
    renderPage(<MovementsPage />);
    expect(await screen.findByRole("list", { name: "Movimentos de estoque" })).toHaveTextContent(
      "Cerealista Filial → Estoque da companhia · —não informado → Soja 2025/26",
    );
  });

  it("keeps origins as text without permission, and tickets plain for a farm", async () => {
    serveMovements(() => [purchase, ticketEntry]);
    renderInCompanyWithFarm();

    const table = await screen.findByRole("table", { name: "Movimentos de estoque" });
    expect(within(table).queryByRole("link", { name: "Compra" })).toBeNull();
    expect(within(table).queryByRole("link", { name: "Ticket" })).toBeNull();
    expect(screen.queryByRole("link", { name: "Registrar movimento" })).toBeNull();
  });

  it("shows the API's error and the forbidden state", async () => {
    server.use(
      http.get("/movements", ({ response }) =>
        response(400).json(errorBody("bad_request", "Parâmetro inválido.")),
      ),
    );
    const { unmount } = renderPage(<MovementsPage />);
    expect(await screen.findByText("Parâmetro inválido.")).toBeInTheDocument();
    unmount();

    renderPage(<MovementsPage />, { membership: restrictedTo("product:read") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it.each([
    [1280, "table"],
    [360, "list"],
  ] as const)("shows the reason at %i px, with the full text, and nothing when there is none", async (width, role) => {
    setViewportWidth(width);
    const reason = "Contagem do barracão feita pela equipe da tarde, com diferença na segunda baia depois da limpeza";
    serveMovements(() => [
      { ...dieselExit, kind: "adjustment", reason },
      { ...ticketEntry, reason: null },
    ]);
    renderPage(<MovementsPage />, { membership: restrictedTo("movement:read") });

    const list = await screen.findByRole(role, { name: "Movimentos de estoque" });
    const shown = within(list).getAllByText(/^Motivo: /);
    expect(shown).toHaveLength(1);
    expect(shown[0]).toHaveTextContent(`Motivo: ${reason}`);
    expect(shown[0]).toHaveAttribute("title", reason);
  });

  it("shows list rows on a phone", async () => {
    setViewportWidth(360);
    serveMovements(() => [dieselExit]);
    renderPage(<MovementsPage />);

    const list = await screen.findByRole("list", { name: "Movimentos de estoque" });
    expect(list).toHaveTextContent("Diesel S10");
    expect(list).toHaveTextContent("Estoque da companhia · Usado em Soja 2025/26");
    expect(list).toHaveTextContent("−1.200 L");
    expect(screen.getByRole("button", { name: "Filtros" })).toBeInTheDocument();
  });
});

function renderInCompanyWithFarm() {
  return renderPage(<MovementsPage />, {
    company: aCompany({ kind: "farm" }),
    membership: restrictedTo("movement:read", "ticket:read"),
  });
}
