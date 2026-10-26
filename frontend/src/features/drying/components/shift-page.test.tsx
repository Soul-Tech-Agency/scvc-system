import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aReading, aShift } from "../test/factories";
import { NOT_FOUND, renderPage, serveMemberNames, serveShift } from "../test/helpers";
import { ShiftPage } from "./shift-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const SEVEN = aReading({ id: "r-0700", read_at: "2026-03-15T07:00:00-03:00", moisture_in: "18.5", moisture_out: "13", temperatures: ["85", "42", null] });
const EIGHT = aReading({ id: "r-0800", read_at: "2026-03-15T08:00:00-03:00", moisture_in: "18", moisture_out: "13.4" });

const SHIFT = aShift({
  temperature_names: ["Entrada do ar", "Massa", "Saída"],
  readings: [SEVEN, EIGHT],
  reading_count: 2,
  helper_name: "José",
  avg_moisture_in: "18.25",
  avg_moisture_out: "13.2",
  points_removed: "5",
});

describe("ShiftPage", () => {
  beforeEach(() => {
    resetNavigation();
    vi.restoreAllMocks();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-03-15T08:12:00-03:00"));
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("draws the sheet on desktop with the half-hour grid, the data and the averages", async () => {
    serveShift(SHIFT);
    renderPage(<ShiftPage id="shift-1" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Secador 1 · Dia" })).toBeInTheDocument();
    expect(screen.getByText("Em andamento")).toBeInTheDocument();
    const data = screen.getByRole("region", { name: "Dados do turno" });
    expect(within(data).getByText("07:00 às 19:00")).toBeInTheDocument();
    expect(within(data).getByText("Carlos Souza")).toBeInTheDocument();
    expect(within(data).getByText("José")).toBeInTheDocument();
    const averages = screen.getByRole("region", { name: "Médias do turno" });
    expect(within(averages).getByText("18,3%")).toBeInTheDocument();
    expect(within(averages).getByText("13,2%")).toBeInTheDocument();
    expect(within(averages).getByText("5,0")).toBeInTheDocument();

    const table = screen.getByRole("table", { name: "Leituras do turno Dia de 15/03/2026 no Secador 1" });
    for (const name of ["Hora", "Umidade de entrada", "Umidade de saída", "Entrada do ar", "Massa", "Saída", "Silo"]) {
      expect(within(table).getByRole("columnheader", { name })).toBeInTheDocument();
    }
    const body = within(table).getAllByRole("rowgroup")[1];
    expect(within(body).getAllByRole("row")).toHaveLength(25);
    expect(within(table).getByText("18,5%")).toBeInTheDocument();
    expect(within(table).getByText("13,0%")).toBeInTheDocument();
    expect(within(table).getAllByText("85,0 °C")).toHaveLength(2);
    expect(within(table).getByText("Sem leitura")).toBeInTheDocument();
    expect(within(table).getByRole("link", { name: "Adicionar leitura das 07:30" })).toHaveAttribute(
      "href",
      "/secagem/turnos/shift-1/leituras/nova?hora=07:30",
    );
    expect(within(table).getAllByText("Ainda não chegou")).toHaveLength(22);
    expect(within(table).getByRole("rowheader", { name: "Média" })).toBeInTheDocument();
    expect(within(table).getByText(/Pontos retirados:/)).toHaveTextContent("Pontos retirados: 5,0");
    expect(screen.getByText("1 horário sem leitura.")).toBeInTheDocument();
    expect(within(table).getByRole("link", { name: "Editar a leitura das 07:00" })).toHaveAttribute(
      "href",
      "/secagem/turnos/shift-1/leituras/r-0700",
    );
    expect(screen.getByRole("link", { name: "Adicionar leitura" })).toHaveAttribute("href", "/secagem/turnos/shift-1/leituras/nova");
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("collapses the future slots on the phone", async () => {
    setViewportWidth(360);
    serveShift(SHIFT);
    renderPage(<ShiftPage id="shift-1" />);

    const list = await screen.findByRole("list", { name: "Leituras" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(3);
    expect(within(list).getByText("Umidade 18,0% → 13,4%")).toBeInTheDocument();
    expect(within(list).getByRole("link", { name: "Adicionar leitura das 07:30" })).toBeInTheDocument();
    expect(screen.getByText("Próximos horários: 08:30 às 19:00.")).toBeInTheDocument();
    expect(screen.queryByText("Ainda não chegou")).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("shows the next date on night readings after midnight", async () => {
    vi.setSystemTime(new Date("2026-03-16T09:00:00-03:00"));
    serveShift(
      aShift({
        period: "night",
        starts_at: "2026-03-15T19:00:00-03:00",
        ends_at: "2026-03-16T07:00:00-03:00",
        readings: [aReading({ id: "r-night", read_at: "2026-03-16T00:30:00-03:00" })],
      }),
    );
    renderPage(<ShiftPage id="shift-1" />);

    const table = await screen.findByRole("table", { name: /Noite de 15\/03\/2026/ });
    expect(within(table).getByRole("link", { name: "Editar a leitura das 00:30, 16/03" })).toBeInTheDocument();
    expect(screen.getByText("19:00 às 07:00 do dia seguinte")).toBeInTheDocument();
    expect(screen.queryByText("Em andamento")).not.toBeInTheDocument();
  });

  it("tells there is no reading yet and shows dashes for the averages", async () => {
    serveShift(aShift());
    renderPage(<ShiftPage id="shift-1" />);

    expect(await screen.findByText("Nenhuma leitura ainda. Registre a primeira no horário que chegou.")).toBeInTheDocument();
    const averages = screen.getByRole("region", { name: "Médias do turno" });
    expect(within(averages).getAllByText("sem leituras")).toHaveLength(3);
    expect(screen.getByRole("heading", { name: "Leituras (0)" })).toBeInTheDocument();
  });

  it("focuses and announces the reading just saved", async () => {
    setLocation("/secagem/turnos/shift-1", "salva=r-0700");
    serveShift(SHIFT);
    renderPage(<ShiftPage id="shift-1" />);

    const link = await screen.findByRole("link", { name: "Editar a leitura das 07:00" });
    await waitFor(() => expect(link).toHaveFocus());
    expect(screen.getByText("Leitura das 07:00 salva.")).toBeInTheDocument();
  });

  it("edits the shift data sending only what changed", async () => {
    serveShift(SHIFT);
    serveMemberNames();
    const bodies: unknown[] = [];
    server.use(
      http.patch("/drying-shifts/{id}", async ({ request, response }) => {
        const body = await request.json();
        bodies.push(body);
        return response(200).json({ data: { ...SHIFT, helper_name: body.helper_name ?? null } });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<ShiftPage id="shift-1" />);

    await user.click(await screen.findByRole("button", { name: "Mais ações do turno" }));
    await user.click(screen.getByRole("menuitem", { name: "Editar dados do turno" }));
    const dialog = await screen.findByRole("dialog", { name: "Editar o turno Dia de 15/03/2026" });
    const helper = within(dialog).getByRole("textbox", { name: /Ajudante/ });
    await user.clear(helper);
    await user.type(helper, "João");
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    await user.click(within(dialog).getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(bodies).toEqual([{ helper_name: "João" }]);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("removes the shift and goes back to the list", async () => {
    serveShift(SHIFT);
    let removed = false;
    server.use(
      http.delete("/drying-shifts/{id}", ({ response }) => {
        removed = true;
        return response(200).json({ data: SHIFT });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<ShiftPage id="shift-1" />);

    await user.click(await screen.findByRole("button", { name: "Mais ações do turno" }));
    await user.click(screen.getByRole("menuitem", { name: "Remover turno" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o turno Dia de 15/03/2026 no Secador 1?" });
    expect(within(dialog).getByText("O turno e as 2 leituras dele saem da lista. Esta ação não pode ser desfeita.")).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/secagem/turnos"));
    expect(removed).toBe(true);
    expect(success).toHaveBeenCalledWith("Turno removido.");
  });

  it("removes a reading from its menu", async () => {
    serveShift(SHIFT);
    const removed: string[] = [];
    server.use(
      http.delete("/drying-shifts/{id}/readings/{reading_id}", ({ params, response }) => {
        removed.push(String(params.reading_id));
        return response(200).json({ data: { ...SHIFT, readings: [EIGHT] } });
      }),
    );
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<ShiftPage id="shift-1" />);

    await user.click(await screen.findByRole("button", { name: "Ações da leitura das 07:00" }));
    await user.click(screen.getByRole("menuitem", { name: "Remover leitura" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover a leitura das 07:00?" });
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Leitura removida."));
    expect(removed).toEqual(["r-0700"]);
    await waitFor(() => expect(screen.queryByRole("link", { name: "Editar a leitura das 07:00" })).not.toBeInTheDocument());
  });

  it("shows the sheet read-only to a member who only reads", async () => {
    serveShift(SHIFT);
    renderPage(<ShiftPage id="shift-1" />, { membership: restrictedTo("drying_shift:read") });

    const table = await screen.findByRole("table");
    expect(within(table).queryByRole("link")).not.toBeInTheDocument();
    expect(within(table).queryByRole("button")).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Adicionar leitura" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Mais ações do turno" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("shows the not-found state for a shift that does not exist", async () => {
    server.use(http.get("/drying-shifts/{id}", ({ response }) => response(404).json(NOT_FOUND)));
    renderPage(<ShiftPage id="missing" />);

    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para turnos" })).toHaveAttribute("href", "/secagem/turnos");
  });
});
