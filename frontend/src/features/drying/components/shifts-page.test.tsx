import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aDryer, aShiftSummary } from "../test/factories";
import { lastQuery, renderPage, serveDryers, serveMe, serveMemberNames, serveShifts } from "../test/helpers";
import { ShiftsPage } from "./shifts-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const RUNNING = aShiftSummary({
  id: "shift-1",
  reading_count: 3,
  helper_name: "José",
  product_id: "soja",
  product_name: "Soja",
  avg_moisture_in: "18.2",
  avg_moisture_out: "13.4",
  points_removed: "4.8",
});
const YESTERDAY = aShiftSummary({
  id: "shift-0",
  date: "2026-03-14",
  period: "night",
  starts_at: "2026-03-14T19:00:00-03:00",
  ends_at: "2026-03-15T07:00:00-03:00",
  dryer_name: null,
  operator_name: null,
});

describe("ShiftsPage", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-03-15T09:12:00-03:00"));
    serveMemberNames();
    serveMe();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("shows the shift in progress first and the list with averages and points", async () => {
    serveDryers([aDryer()]);
    const served = serveShifts([RUNNING, YESTERDAY]);
    renderPage(<ShiftsPage />);

    const title = await screen.findByText("Turno em andamento");
    const strip = title.closest<HTMLElement>("[role='status']");
    if (!strip) throw new Error("No strip");
    expect(within(strip).getByText("15/03/2026, 07:00 às 19:00")).toBeInTheDocument();
    expect(within(strip).getByRole("link", { name: "Adicionar leitura ao turno do Secador 1" })).toHaveAttribute(
      "href",
      "/secagem/turnos/shift-1/leituras/nova",
    );
    expect(screen.getByRole("link", { name: "Abrir turno" })).toHaveAttribute("href", "/secagem/turnos/novo");

    const table = await screen.findByRole("table", { name: "Lista de turnos de secagem" });
    expect(within(table).getByRole("link", { name: "15/03/2026" })).toHaveAttribute("href", "/secagem/turnos/shift-1");
    expect(within(table).getByText("Em andamento")).toBeInTheDocument();
    expect(within(table).getByText("Ajudante: José")).toBeInTheDocument();
    expect(within(table).getByText("18,2% → 13,4%")).toBeInTheDocument();
    expect(within(table).getByText("4,8")).toBeInTheDocument();
    expect(within(table).getByText("Secador removido")).toBeInTheDocument();
    expect(within(table).getByText("Pessoa removida")).toBeInTheDocument();
    expect(within(table).getAllByText("sem leituras")).toHaveLength(2);

    const list = served.queries.find((query) => query.get("per_page") === "20" && query.get("page") === "1");
    expect(list?.get("from")).toBe("2026-03-09");
    expect(list?.get("to")).toBe("2026-03-15");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("filters by turno and shows the dryer filter only with two dryers", async () => {
    serveDryers([aDryer(), aDryer({ id: "dryer-2", name: "Secador 2" })]);
    const served = serveShifts([YESTERDAY]);
    const user = userEvent.setup();
    renderPage(<ShiftsPage />, { searchParams: "turno=night&secador=dryer-2" });

    await screen.findByRole("table", { name: "Lista de turnos de secagem" });
    await waitFor(() => expect(lastQuery(served).get("period")).toBe("night"));
    expect(lastQuery(served).get("dryer_id")).toBe("dryer-2");
    expect(screen.queryByText("Turno em andamento")).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Abrir turno" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: /Secador/ })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Limpar filtros" }));
    await waitFor(() => expect(lastQuery(served).get("period")).toBeNull());
  });

  it("shows the first-use empty state and the filtered one", async () => {
    serveDryers([aDryer()]);
    serveShifts([]);
    renderPage(<ShiftsPage />);
    expect(await screen.findByRole("heading", { name: "Nenhum turno aberto ainda" })).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: /Secador/ })).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("says nothing matched when filtered", async () => {
    serveDryers([aDryer()]);
    serveShifts([]);
    renderPage(<ShiftsPage />, { searchParams: "turno=day" });
    expect(await screen.findByRole("heading", { name: "Nada encontrado" })).toBeInTheDocument();
  });

  it("removes a shift from the row menu", async () => {
    serveDryers([aDryer()]);
    serveShifts([RUNNING]);
    const removed: string[] = [];
    server.use(
      http.delete("/drying-shifts/{id}", ({ params, response }) => {
        removed.push(String(params.id));
        return response(200).json({ data: { ...RUNNING, temperature_names: null, readings: [] } });
      }),
    );
    const user = userEvent.setup();
    renderPage(<ShiftsPage />);

    await user.click(await screen.findByRole("button", { name: "Ações do turno Dia de 15/03/2026, Secador 1" }));
    await user.click(screen.getByRole("menuitem", { name: "Remover turno" }));
    const dialog = screen.getByRole("alertdialog", { name: "Remover o turno Dia de 15/03/2026 no Secador 1?" });
    expect(within(dialog).getByText("O turno e as 3 leituras dele saem da lista. Esta ação não pode ser desfeita.")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(removed).toEqual(["shift-1"]));
  });

  it("hides creation for a member who only reads, and blocks one without permission", async () => {
    serveDryers([aDryer()]);
    serveShifts([RUNNING]);
    const { unmount } = renderPage(<ShiftsPage />, { membership: restrictedTo("drying_shift:read") });
    expect(await screen.findByText("Turno em andamento")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /Adicionar leitura/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Abrir turno" })).not.toBeInTheDocument();
    unmount();

    renderPage(<ShiftsPage />, { membership: restrictedTo() });
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });
});
