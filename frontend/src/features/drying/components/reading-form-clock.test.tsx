import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";

import { aReading, aShift, aSilo } from "../test/factories";
import { errorJson, renderPage, serveShift, serveSilos } from "../test/helpers";
import { ReadingFormPage } from "./reading-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type ShiftData = components["schemas"]["ShiftData"];
type ReadingBody = components["schemas"]["ReadingBody"];

const NIGHT_START = Date.parse("2026-03-15T19:00:00-03:00");

function nightReadings(count: number) {
  return Array.from({ length: count }, (_, index) => {
    const at = new Date(NIGHT_START + index * 30 * 60_000);
    return aReading({ id: `n${index}`, read_at: at.toISOString().replace(".000Z", "Z"), silo_id: "silo-3", silo_name: "Silo 3" });
  });
}

function nightShift(count: number): ShiftData {
  return aShift({
    period: "night",
    starts_at: "2026-03-15T19:00:00-03:00",
    ends_at: "2026-03-16T07:00:00-03:00",
    readings: nightReadings(count),
    reading_count: count,
  });
}

function dayShift(times: string[]): ShiftData {
  return aShift({
    readings: times.map((time) => aReading({ id: `d${time}`, read_at: `2026-03-15T${time}:00-03:00` })),
    reading_count: times.length,
  });
}

function capturePost(shift: () => ShiftData) {
  const bodies: ReadingBody[] = [];
  server.use(
    http.post("/drying-shifts/{id}/readings", async ({ request, response }) => {
      const body = await request.json();
      bodies.push(body);
      return response(200).json({ data: { ...shift(), readings: [...shift().readings, aReading({ id: "r-new", read_at: body.read_at })] } });
    }),
  );
  return bodies;
}

function hora() {
  return screen.getByRole("combobox", { name: "Hora" });
}

async function moistureIn() {
  return screen.findByRole("textbox", { name: /Umidade de entrada/ });
}

describe("ReadingFormPage with a fixed clock", () => {
  beforeEach(() => {
    resetNavigation();
    vi.restoreAllMocks();
    setLocation("/secagem/turnos/shift-1/leituras/nova");
    vi.useFakeTimers({ toFake: ["Date"] });
    serveSilos([aSilo()]);
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("offers the night slot after midnight on the next date and saves it with that date", async () => {
    vi.setSystemTime(new Date("2026-03-15T23:50:00-03:00"));
    const shift = nightShift(10);
    serveShift(shift);
    const bodies = capturePost(() => shift);
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" />);

    await waitFor(() => expect(hora()).toHaveTextContent("00:00 · 16/03"));
    expect(screen.getByText("Turno Noite: das 19:00 às 07:00.")).toBeInTheDocument();
    expect(screen.getByText("Próxima hora sem leitura.")).toBeInTheDocument();
    expect(screen.getByText("19:00 às 07:00 do dia seguinte")).toBeInTheDocument();

    await user.click(hora());
    expect(await screen.findAllByRole("option")).toHaveLength(25);
    expect(screen.getByRole("option", { name: /^23:30,\s*Já tem leitura$/ })).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("option", { name: "00:00 · 16/03" })).not.toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("option", { name: /^00:30 · 16\/03,\s*Ainda não chegou$/ })).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("option", { name: /^07:00 · 16\/03,\s*Ainda não chegou$/ })).toHaveAttribute("aria-disabled", "true");
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
    await user.keyboard("{Escape}");

    await user.type(await moistureIn(), "18,5");
    await user.click(screen.getByRole("button", { name: "Salvar leitura" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0].read_at).toBe("2026-03-16T00:00:00-03:00");
  });

  it("lets a reading after midnight take the next slot early, and only that one", async () => {
    vi.setSystemTime(new Date("2026-03-16T00:48:00-03:00"));
    const shift = nightShift(11);
    serveShift(shift);
    const bodies = capturePost(() => shift);
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" />);

    await waitFor(() => expect(hora()).toHaveTextContent("00:30 · 16/03"));
    await user.click(hora());
    expect(screen.getByRole("option", { name: /^00:00 · 16\/03,\s*Já tem leitura$/ })).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("option", { name: /^01:30 · 16\/03,\s*Ainda não chegou$/ })).toHaveAttribute("aria-disabled", "true");
    await user.click(screen.getByRole("option", { name: "01:00 · 16/03" }));
    await waitFor(() => expect(hora()).toHaveTextContent("01:00 · 16/03"));
    expect(screen.queryByText("Próxima hora sem leitura.")).not.toBeInTheDocument();
    expect(screen.getByText(/^Leitura anterior, às 00:00:/)).toBeInTheDocument();

    await user.type(await moistureIn(), "17");
    await user.click(screen.getByRole("button", { name: "Salvar leitura" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0].read_at).toBe("2026-03-16T01:00:00-03:00");
  });

  it("frees the next slot exactly when the current one arrives", async () => {
    vi.setSystemTime(new Date("2026-03-15T08:00:00-03:00"));
    serveShift(dayShift(["07:00", "07:30"]));
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" />);

    await waitFor(() => expect(hora()).toHaveTextContent("08:00"));
    await user.click(hora());
    expect(screen.getByRole("option", { name: "08:30" })).not.toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("option", { name: /^09:00,\s*Ainda não chegou$/ })).toHaveAttribute("aria-disabled", "true");
  });

  it("suggests nothing when every slot up to now has a reading, and names the next one", async () => {
    vi.setSystemTime(new Date("2026-03-15T07:48:00-03:00"));
    serveShift(dayShift(["07:00", "07:30", "08:00"]));
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" />);

    expect(await screen.findByText("As leituras até agora já foram registradas. A próxima é às 08:30.")).toBeInTheDocument();
    expect(hora()).toHaveTextContent("Escolha a hora");
    await user.type(await moistureIn(), "18");
    await user.click(screen.getByRole("button", { name: "Salvar leitura" }));
    expect(await screen.findByText("Escolha a hora.")).toBeInTheDocument();
  });

  it("ignores a ?hora= that has not arrived yet or is already taken", async () => {
    vi.setSystemTime(new Date("2026-03-15T08:12:00-03:00"));
    serveShift(dayShift(["07:00", "07:30"]));
    setLocation("/secagem/turnos/shift-1/leituras/nova", "hora=09:00");
    const first = renderPage(<ReadingFormPage shiftId="shift-1" />);

    await waitFor(() => expect(hora()).toHaveTextContent("08:00"));
    expect(screen.getByText("Próxima hora sem leitura.")).toBeInTheDocument();
    first.unmount();

    setLocation("/secagem/turnos/shift-1/leituras/nova", "hora=07:30");
    renderPage(<ReadingFormPage shiftId="shift-1" />);
    await waitFor(() => expect(hora()).toHaveTextContent("08:00"));
  });

  it("moves to the next field on Enter without saving a half reading", async () => {
    vi.setSystemTime(new Date("2026-03-15T08:12:00-03:00"));
    serveShift(dayShift(["07:00", "07:30"]));
    const bodies = capturePost(() => dayShift(["07:00", "07:30"]));
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" />);

    await user.type(await moistureIn(), "18{Enter}");
    expect(screen.getByRole("textbox", { name: /Umidade de saída/ })).toHaveFocus();
    await user.keyboard("13{Enter}85{Enter}42{Enter}38{Enter}");
    await waitFor(() => expect(screen.getByRole("combobox", { name: /Silo/ })).toHaveFocus());
    expect(bodies).toEqual([]);
  });

  it("puts the focus on Umidade de entrada after Salvar e adicionar outra", async () => {
    vi.setSystemTime(new Date("2026-03-15T08:12:00-03:00"));
    let shift = dayShift(["07:00", "07:30"]);
    serveShift(() => shift);
    server.use(
      http.post("/drying-shifts/{id}/readings", async ({ request, response }) => {
        const body = await request.json();
        shift = { ...shift, readings: [...shift.readings, aReading({ id: "r-new", read_at: body.read_at })] };
        return response(200).json({ data: shift });
      }),
    );
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" />);

    await user.type(await moistureIn(), "18");
    await user.click(screen.getAllByRole("button", { name: "Salvar e adicionar outra" })[0]);
    await waitFor(() => expect(hora()).toHaveTextContent("08:30"));
    await waitFor(() => expect(screen.getByRole("textbox", { name: /Umidade de entrada/ })).toHaveFocus());
  });

  it("keeps what was typed and shows a toast when the network fails", async () => {
    vi.setSystemTime(new Date("2026-03-15T08:12:00-03:00"));
    serveShift(dayShift(["07:00", "07:30"]));
    server.use(http.post("/drying-shifts/{id}/readings", () => HttpResponse.error()));
    const error = vi.spyOn(notify, "error");
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" />);

    await user.type(await moistureIn(), "18,5");
    await user.click(screen.getByRole("button", { name: "Salvar leitura" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Sem conexão com o servidor. Confira a internet e tente de novo."));
    expect(screen.getByRole("textbox", { name: /Umidade de entrada/ })).toHaveValue("18,5");
    expect(hora()).toHaveTextContent("08:00");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("reads the slots again after reading_exists, so the taken slot shows disabled", async () => {
    vi.setSystemTime(new Date("2026-03-15T08:12:00-03:00"));
    let shift = dayShift(["07:00", "07:30"]);
    serveShift(() => shift);
    server.use(
      http.post("/drying-shifts/{id}/readings", ({ response }) => {
        shift = dayShift(["07:00", "07:30", "08:00"]);
        return response(409).json(errorJson("reading_exists", "Já há uma leitura neste horário."));
      }),
    );
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" />);

    await user.type(await moistureIn(), "18");
    await user.click(screen.getByRole("button", { name: "Salvar leitura" }));
    expect(await screen.findByText("Já há uma leitura neste horário.")).toBeInTheDocument();
    expect(hora()).toHaveAttribute("aria-invalid", "true");
    await user.click(hora());
    expect(await screen.findByRole("option", { name: /^08:00,\s*Já tem leitura$/ })).toHaveAttribute("aria-disabled", "true");
  });

  it("puts the focus on Hora after reading_exists", async () => {
    vi.setSystemTime(new Date("2026-03-15T08:12:00-03:00"));
    serveShift(dayShift(["07:00", "07:30"]));
    server.use(http.post("/drying-shifts/{id}/readings", ({ response }) => response(409).json(errorJson("reading_exists", "Já há uma leitura neste horário."))));
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" />);
    await user.type(await moistureIn(), "18");
    await user.click(screen.getByRole("button", { name: "Salvar leitura" }));
    await screen.findByText("Já há uma leitura neste horário.");
    await waitFor(() => expect(hora()).toHaveFocus());
  });
  it("marks and focuses Umidade de entrada when no value was typed", async () => {
    vi.setSystemTime(new Date("2026-03-15T08:12:00-03:00"));
    serveShift(dayShift(["07:00", "07:30"]));
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" />);
    await moistureIn();
    await user.click(screen.getByRole("button", { name: "Salvar leitura" }));
    await screen.findByText("Informe ao menos um valor da leitura.");
    await waitFor(() => expect(screen.getByRole("textbox", { name: /Umidade de entrada/ })).toHaveFocus());
    expect(screen.getByRole("textbox", { name: /Umidade de entrada/ })).toHaveAttribute("aria-invalid", "true");
  });
  it("asks before discarding what was typed", async () => {
    vi.setSystemTime(new Date("2026-03-15T08:12:00-03:00"));
    serveShift(dayShift(["07:00", "07:30"]));
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" />);
    await user.type(await moistureIn(), "18");
    await user.click(screen.getByRole("button", { name: "Cancelar" }));
    await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });
  it("shows a 404 at the top with Atualizar listas", async () => {
    vi.setSystemTime(new Date("2026-03-15T08:12:00-03:00"));
    serveShift(dayShift(["07:00", "07:30"]));
    server.use(http.post("/drying-shifts/{id}/readings", ({ response }) => response(404).json(errorJson("not_found", "Silo não encontrado."))));
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" />);
    await user.type(await moistureIn(), "18");
    await user.click(screen.getByRole("button", { name: "Salvar leitura" }));
    await screen.findByText("Silo não encontrado.");
    expect(screen.getByRole("button", { name: "Atualizar listas" })).toBeInTheDocument();
  });
});
