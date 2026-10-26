import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aReading, aShift, aSilo } from "../test/factories";
import { errorJson, renderPage, serveShift, serveSilos } from "../test/helpers";
import { ReadingFormPage } from "./reading-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type ReadingBody = components["schemas"]["ReadingBody"];
type UpdateReadingBody = components["schemas"]["UpdateReadingBody"];

const R0700 = aReading({ id: "r1", read_at: "2026-03-15T07:00:00-03:00", silo_id: "silo-1", silo_name: "Silo 1" });
const R0730 = aReading({
  id: "r2",
  read_at: "2026-03-15T07:30:00-03:00",
  moisture_in: "18.2",
  moisture_out: "13.4",
  temperatures: ["85", "42", null],
  silo_id: "silo-3",
  silo_name: "Silo 3",
});
const SHIFT = aShift({
  readings: [R0700, R0730],
  reading_count: 2,
  temperature_names: ["Entrada do ar", "Massa", "Saída"],
});
const SILOS = [aSilo({ id: "silo-1", name: "Silo 1" }), aSilo({ id: "silo-3", name: "Silo 3" })];

function hora() {
  return screen.getByRole("combobox", { name: "Hora" });
}

async function field(name: RegExp) {
  return screen.findByRole("textbox", { name });
}

describe("ReadingFormPage", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/secagem/turnos/shift-1/leituras/nova");
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-03-15T08:12:00-03:00"));
    serveSilos(SILOS);
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("suggests the next empty half hour, keeps the last silo and uses the dryer's temperature names", async () => {
    serveShift(SHIFT);
    renderPage(<ReadingFormPage shiftId="shift-1" />);

    expect(await screen.findByRole("heading", { name: "Nova leitura" })).toBeInTheDocument();
    expect(await screen.findByRole("combobox", { name: "Hora" })).toHaveTextContent("08:00");
    expect(screen.getByText("Próxima hora sem leitura.")).toBeInTheDocument();
    expect(screen.getByText("Turno Dia: das 07:00 às 19:00.")).toBeInTheDocument();
    expect(await field(/Entrada do ar/)).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: /Massa/ })).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: /Saída, em graus/ })).toBeInTheDocument();
    expect(screen.getByText("Leitura anterior, às 07:30: entrada 18,2%, saída 13,4%, Entrada do ar 85,0 · Massa 42,0 °C.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("combobox", { name: /Silo/ })).toHaveTextContent("Silo 3"));
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("disables the times already taken and the ones that did not arrive yet", async () => {
    serveShift(SHIFT);
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" />);

    await user.click(await screen.findByRole("combobox", { name: "Hora" }));
    expect(await screen.findByRole("option", { name: /^07:00,\s*Já tem leitura$/ })).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("option", { name: "08:30" })).not.toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("option", { name: /^09:00,\s*Ainda não chegou$/ })).toHaveAttribute("aria-disabled", "true");
  });

  it("takes the time from the link when it is free", async () => {
    serveShift(SHIFT);
    setLocation("/secagem/turnos/shift-1/leituras/nova", "hora=08:30");
    renderPage(<ReadingFormPage shiftId="shift-1" />);

    await waitFor(() => expect(hora()).toHaveTextContent("08:30"));
    expect(screen.queryByText("Próxima hora sem leitura.")).not.toBeInTheDocument();
  });

  it("asks for at least one value and checks the numbers", async () => {
    serveShift(SHIFT);
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" />);

    await field(/Umidade de entrada/);
    await user.click(screen.getByRole("button", { name: "Salvar leitura" }));
    expect(await screen.findByText("Informe ao menos um valor da leitura.")).toBeInTheDocument();

    await user.type(screen.getByRole("textbox", { name: /Umidade de entrada/ }), "18,55");
    await user.type(screen.getByRole("textbox", { name: /Umidade de saída/ }), "101");
    await user.type(screen.getByRole("textbox", { name: /Massa/ }), "40,25");
    await user.click(screen.getByRole("button", { name: "Salvar leitura" }));
    expect(await screen.findAllByText("Informe a umidade entre 0 e 100, com até uma casa decimal.")).toHaveLength(2);
    expect(screen.getByText("Informe a temperatura em °C, com até uma casa decimal.")).toBeInTheDocument();
    expect(screen.queryByText("Informe ao menos um valor da leitura.")).not.toBeInTheDocument();
  });

  it("saves the reading on the chosen half hour and opens the sheet on it", async () => {
    serveShift(SHIFT);
    const bodies: ReadingBody[] = [];
    server.use(
      http.post("/drying-shifts/{id}/readings", async ({ request, response }) => {
        const body = await request.json();
        bodies.push(body);
        const created = aReading({ id: "r-new", read_at: body.read_at });
        return response(200).json({ data: { ...SHIFT, readings: [...SHIFT.readings, created] } });
      }),
    );
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" />);

    await user.type(await field(/Umidade de entrada/), "18,5");
    await user.type(screen.getByRole("textbox", { name: /Umidade de saída/ }), "13");
    await user.type(screen.getByRole("textbox", { name: /Entrada do ar/ }), "85");
    await user.type(screen.getByRole("textbox", { name: /Saída, em graus/ }), "-2,5");
    await waitFor(() => expect(screen.getByRole("combobox", { name: /Silo/ })).toHaveTextContent("Silo 3"));
    await user.click(screen.getByRole("button", { name: "Salvar leitura" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/secagem/turnos/shift-1?salva=r-new"));
    expect(bodies).toEqual([
      {
        read_at: "2026-03-15T08:00:00-03:00",
        moisture_in: "18.5",
        moisture_out: "13",
        temperatures: ["85", null, "-2.5"],
        silo_id: "silo-3",
      },
    ]);
  });

  it("keeps the silo, clears the values and moves to the next half hour with Salvar e adicionar outra", async () => {
    let shift = SHIFT;
    serveShift(() => shift);
    server.use(
      http.post("/drying-shifts/{id}/readings", async ({ request, response }) => {
        const body = await request.json();
        shift = { ...shift, readings: [...shift.readings, aReading({ id: "r-new", read_at: body.read_at, silo_id: body.silo_id ?? null })] };
        return response(200).json({ data: shift });
      }),
    );
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" />);

    await user.type(await field(/Umidade de entrada/), "18");
    await waitFor(() => expect(screen.getByRole("combobox", { name: /Silo/ })).toHaveTextContent("Silo 3"));
    await user.click(screen.getAllByRole("button", { name: "Salvar e adicionar outra" })[0]);

    expect(await screen.findByText("Leitura das 08:00 salva. Próxima hora sem leitura: 08:30.")).toBeInTheDocument();
    await waitFor(() => expect(hora()).toHaveTextContent("08:30"));
    expect(screen.getByRole("textbox", { name: /Umidade de entrada/ })).toHaveValue("");
    expect(screen.getByRole("combobox", { name: /Silo/ })).toHaveTextContent("Silo 3");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows a reading already on that time under Hora", async () => {
    serveShift(SHIFT);
    server.use(
      http.post("/drying-shifts/{id}/readings", ({ response }) =>
        response(409).json(errorJson("reading_exists", "Já existe uma leitura neste horário. Escolha outro horário ou edite a leitura.", "read_at")),
      ),
    );
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" />);

    await user.type(await field(/Umidade de entrada/), "18");
    await user.click(screen.getByRole("button", { name: "Salvar leitura" }));
    expect(await screen.findByText("Já existe uma leitura neste horário. Escolha outro horário ou edite a leitura.")).toBeInTheDocument();
    expect(hora()).toHaveAttribute("aria-invalid", "true");
  });

  it("puts a 422 on read_at under Hora", async () => {
    serveShift(SHIFT);
    server.use(
      http.post("/drying-shifts/{id}/readings", ({ response }) =>
        response(422).json(errorJson("invalid", "O horário ainda não chegou: registre até as 08:30.", "read_at")),
      ),
    );
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" />);

    await user.type(await field(/Umidade de entrada/), "18");
    await user.click(screen.getByRole("button", { name: "Salvar leitura" }));
    expect(await screen.findByText("O horário ainda não chegou: registre até as 08:30.")).toBeInTheDocument();
    expect(hora()).toHaveAttribute("aria-invalid", "true");
  });

  it("edits a reading sending only what changed", async () => {
    serveShift(SHIFT);
    const bodies: UpdateReadingBody[] = [];
    server.use(
      http.patch("/drying-shifts/{id}/readings/{reading_id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: SHIFT });
      }),
    );
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" readingId="r2" />);

    expect(await screen.findByRole("heading", { name: "Editar leitura das 07:30" })).toBeInTheDocument();
    expect(hora()).toHaveTextContent("07:30");
    const moistureIn = screen.getByRole("textbox", { name: /Umidade de entrada/ });
    expect(moistureIn).toHaveValue("18,2");
    await user.clear(moistureIn);
    await user.clear(screen.getByRole("textbox", { name: /Massa/ }));
    await user.type(screen.getByRole("textbox", { name: /Massa/ }), "43");
    await user.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/secagem/turnos/shift-1?salva=r2"));
    expect(bodies).toEqual([{ moisture_in: null, temperatures: ["85", "43", null] }]);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("removes the reading after confirming", async () => {
    serveShift(SHIFT);
    let removed = "";
    server.use(
      http.delete("/drying-shifts/{id}/readings/{reading_id}", ({ params, response }) => {
        removed = String(params.reading_id);
        return response(200).json({ data: { ...SHIFT, readings: [R0700] } });
      }),
    );
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" readingId="r2" />);

    await user.click(await screen.findByRole("button", { name: "Remover leitura" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover a leitura das 07:30?" });
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/secagem/turnos/shift-1"));
    expect(removed).toBe("r2");
  });

  it("shows the reading read-only without drying_shift:update", async () => {
    serveShift(SHIFT);
    renderPage(<ReadingFormPage shiftId="shift-1" readingId="r2" />, { membership: restrictedTo("drying_shift:read") });

    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.getByText("85,0 °C")).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Remover leitura" })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar" })).toHaveAttribute("href", "/secagem/turnos/shift-1");
  });

  it("says when the reading is not on the shift", async () => {
    serveShift(SHIFT);
    renderPage(<ReadingFormPage shiftId="shift-1" readingId="gone" />);

    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
  });

  it("blocks a member who cannot add readings", async () => {
    serveShift(SHIFT);
    renderPage(<ReadingFormPage shiftId="shift-1" />, { membership: restrictedTo("drying_shift:read") });

    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });

  it("submits with Enter on the silo, the last control", async () => {
    serveShift(SHIFT);
    const bodies: ReadingBody[] = [];
    server.use(
      http.post("/drying-shifts/{id}/readings", async ({ request, response }) => {
        const body = await request.json();
        bodies.push(body);
        return response(200).json({ data: { ...SHIFT, readings: [...SHIFT.readings, aReading({ id: "r-new", read_at: body.read_at })] } });
      }),
    );
    const user = userEvent.setup();
    renderPage(<ReadingFormPage shiftId="shift-1" />);

    await user.type(await field(/Umidade de entrada/), "18,5");
    await waitFor(() => expect(screen.getByRole("combobox", { name: /Silo/ })).toHaveTextContent("Silo 3"));
    screen.getByRole("combobox", { name: /Silo/ }).focus();
    await user.keyboard("{Enter}");

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/secagem/turnos/shift-1?salva=r-new"));
    expect(bodies).toHaveLength(1);
    expect(screen.queryByRole("option")).not.toBeInTheDocument();
  });

  it("picks the only silo when the shift has no reading yet", async () => {
    serveShift(aShift({ readings: [], reading_count: 0 }));
    serveSilos([aSilo({ id: "silo-9", name: "Silo 9" })]);
    renderPage(<ReadingFormPage shiftId="shift-1" />);

    await waitFor(() => expect(screen.getByRole("combobox", { name: /Silo/ })).toHaveTextContent("Silo 9"));
  });

  it("leaves the silo empty when there is no reading and more than one silo", async () => {
    serveShift(aShift({ readings: [], reading_count: 0 }));
    renderPage(<ReadingFormPage shiftId="shift-1" />);

    await field(/Umidade de entrada/);
    await waitFor(() => expect(screen.getByRole("combobox", { name: /Silo/ })).toBeInTheDocument());
    expect(screen.getByRole("combobox", { name: /Silo/ })).toHaveTextContent("Escolha o silo");
  });
});
