import { focusManager } from "@tanstack/react-query";
import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aPartnerDetail, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { WorkSchedule } from "../api/time-clock";
import { PARTNER_ID, anEmployee } from "../test/factories";
import { NOT_FOUND, jsonOf, renderPage, serveEmployee } from "../test/helpers";
import { EmployeePage } from "./employee-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const UPDATED_AT = "2026-10-01T12:00:00.123456Z";
const SINCE_OCTOBER: WorkSchedule = {
  starts_on: "2026-10-01",
  minutes: [480, 480, 480, 480, 480, 240, 0],
  updated_at: UPDATED_AT,
};
const SINCE_MARCH: WorkSchedule = {
  starts_on: "2026-03-01",
  minutes: [540, 540, 540, 540, 480, 0, 0],
  updated_at: "2026-03-02T09:00:00.000001Z",
};
const BY_SOMEBODY_ELSE: WorkSchedule = {
  starts_on: "2026-10-01",
  minutes: [360, 360, 360, 360, 360, 0, 0],
  updated_at: "2026-10-16T14:59:00.654321Z",
};
const SAVED_AT = "2026-10-16T15:00:00.112233Z";
const MONTH_CLOSED =
  "O ponto de 09/2026 já está fechado, e este horário mudaria esse mês. Comece em 01/10/2026 ou peça ao dono para reabrir o mês.";
const EMPTY_DAY = "Informe as horas (use 0h00 para o dia sem trabalho).";
const OVERLAPS = "Já existe uma ausência em 19/10/2026. Remova a outra antes.";
const CONFLICT = "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.";
const REMOVED = "O horário desde 01/10/2026 foi removido por outra pessoa.";

function serveSchedules(initial: WorkSchedule[]) {
  const state = {
    schedules: initial,
    saved: [] as { starts_on: string; minutes: number[]; updated_at?: string | null }[],
    removed: [] as { starts_on: string; updated_at: string | null }[],
  };
  const versionOf = (day: string) => state.schedules.find(({ starts_on }) => starts_on === day)?.updated_at ?? null;
  const without = (day: string) => state.schedules.filter(({ starts_on }) => starts_on !== day);
  server.use(
    http.get("/employees/{id}/work-schedules", ({ response }) => response(200).json({ data: state.schedules })),
    http.put("/employees/{id}/work-schedules/{starts_on}", async ({ params, request, response }) => {
      const { minutes, updated_at } = await request.json();
      const starts_on = String(params.starts_on);
      state.saved.push({ starts_on, minutes, updated_at });
      if (updated_at !== versionOf(starts_on)) return response(409).json(errorBody("conflict", CONFLICT));
      const schedule = { starts_on, minutes, updated_at: SAVED_AT };
      state.schedules = [schedule, ...without(starts_on)];
      return response(200).json({ data: schedule });
    }),
    http.delete("/employees/{id}/work-schedules/{starts_on}", ({ params, request, response }) => {
      const starts_on = String(params.starts_on);
      const updated_at = new URL(request.url).searchParams.get("updated_at");
      state.removed.push({ starts_on, updated_at });
      const current = versionOf(starts_on);
      if (current === null) return response(404).json(NOT_FOUND);
      if (updated_at !== current) return response(409).json(errorBody("conflict", CONFLICT));
      state.schedules = without(starts_on);
      return response(204).empty();
    }),
  );
  return state;
}

function serveAbsences() {
  const bodies: Record<string, unknown>[] = [];
  server.use(
    http.post("/employees/{id}/absences", async ({ request, response }) => {
      bodies.push(await jsonOf(request));
      return response(201).json({ data: { id: "a1", kind: "vacation", starts_on: "2026-10-20", ends_on: "2026-10-30" } });
    }),
  );
  return bodies;
}

async function open(item: "Horário previsto" | "Registrar ausência") {
  renderPage(<EmployeePage id={anEmployee().id} />);
  const user = userEvent.setup();
  await user.click(await screen.findByRole("button", { name: "Mais ações" }));
  await user.click(screen.getByRole("menuitem", { name: item }));
  return { user, dialog: within(await screen.findByRole("dialog")) };
}

type Opened = Awaited<ReturnType<typeof open>>;

async function setDate({ user, dialog }: Opened, label: string, digits: string) {
  await user.clear(dialog.getByLabelText(label));
  await user.type(dialog.getByLabelText(label), digits);
}

const formAlert = () => document.querySelector("[data-form-alert]");

beforeEach(() => {
  resetNavigation();
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
  vi.spyOn(notify, "success");
  vi.spyOn(notify, "info");
  serveEmployee(anEmployee());
  server.use(
    http.get("/partners/{id}", ({ response }) =>
      response(200).json({ data: aPartnerDetail({ id: PARTNER_ID, name: "José da Silva", types: ["employee"] }) }),
    ),
  );
});
afterEach(() => vi.useRealTimers());

describe("the employee's menu", () => {
  const ITEMS = ["Horário previsto", "Registrar ausência"];

  it.each([
    ["registered", ["time_punch:read", "time_punch:update"], ITEMS],
    ["registered", ["time_punch:update"], ["Registrar ausência"]],
    ["registered", ["time_punch:read"], []],
    ["day_laborer", ["time_punch:read", "time_punch:update"], []],
    ["contractor", ["time_punch:read", "time_punch:update"], []],
  ] as const)("offers a %s with %j only %j", async (kind, permissions, expected) => {
    serveEmployee(anEmployee({ kind }));
    renderPage(<EmployeePage id={anEmployee().id} />, {
      membership: restrictedTo("employee:read", "employee:update", ...permissions),
    });
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    expect(screen.getByRole("menuitem", { name: "Desligar" })).toBeInTheDocument();
    expect(ITEMS.filter((name) => screen.queryByRole("menuitem", { name }))).toEqual(expected);
  });
});

describe("WorkScheduleDialog", () => {
  it("registers the first schedule, copying Monday until Friday and summing the week", async () => {
    const state = serveSchedules([]);
    const { user, dialog } = await open("Horário previsto");
    const startsOn = await dialog.findByLabelText("Vale a partir de");
    expect(screen.getByRole("dialog", { name: "Horário previsto de José da Silva" })).toBeInTheDocument();
    expect(startsOn).toHaveValue("01/10/2026");
    await waitFor(() => expect(startsOn).toHaveFocus());
    expect(dialog.getByText("Meses antes dessa data não mostram previsto.")).toBeInTheDocument();
    expect(dialog.queryByRole("heading", { name: "Horários já cadastrados" })).not.toBeInTheDocument();

    await user.type(dialog.getByLabelText("Segunda"), "730");
    await user.click(dialog.getByRole("button", { name: "Copiar segunda até sexta" }));
    for (const day of ["Segunda", "Terça", "Quarta", "Quinta", "Sexta"]) expect(dialog.getByLabelText(day)).toHaveValue("7h30");
    expect(dialog.getByLabelText("Sábado")).toHaveValue("");
    await user.type(dialog.getByLabelText("Sábado"), "4");
    await user.type(dialog.getByLabelText("Domingo"), "0");
    await user.tab();
    expect(dialog.getByLabelText("Sábado")).toHaveValue("4h00");
    expect(dialog.getByText("41h30")).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);

    await user.click(dialog.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(state.saved).toEqual([
      { starts_on: "2026-10-01", minutes: [450, 450, 450, 450, 450, 240, 0], updated_at: null },
    ]);
    expect(notify.success).toHaveBeenCalledWith("Horário salvo.");
  });

  it("asks for the hours of every day and says what it can't read", async () => {
    const state = serveSchedules([]);
    const opened = await open("Horário previsto");
    const { user, dialog } = opened;
    await dialog.findByLabelText("Segunda");
    await user.click(dialog.getByRole("button", { name: "Copiar segunda até sexta" }));
    await waitFor(() => expect(dialog.getByLabelText("Segunda")).toHaveFocus());
    expect(await dialog.findAllByText(EMPTY_DAY)).toHaveLength(1);

    await user.click(dialog.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(dialog.getAllByText(EMPTY_DAY)).toHaveLength(7));
    await user.type(dialog.getByLabelText("Segunda"), "7,5");
    await user.type(dialog.getByLabelText("Terça"), "25");
    await setDate(opened, "Vale a partir de", "0110");
    await user.click(dialog.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(dialog.getByLabelText("Segunda")).toHaveAccessibleDescription("Use horas e minutos, como 7h30."));
    expect(dialog.getByLabelText("Segunda")).toHaveValue("7,5");
    expect(dialog.getByLabelText("Terça")).toHaveAccessibleDescription("Informe de 0h00 a 24h00 em cada dia.");
    expect(dialog.getByLabelText("Vale a partir de")).toBeInvalid();
    expect(state.saved).toEqual([]);
  });

  it("copies the latest schedule, and says what the chosen date does", async () => {
    const state = serveSchedules([SINCE_OCTOBER, SINCE_MARCH]);
    const opened = await open("Horário previsto");
    const { user, dialog } = opened;
    expect(await dialog.findByText("Já existe um horário desde 01/10/2026. Salvar substitui esse.")).toBeInTheDocument();
    expect(dialog.getByLabelText("Sábado")).toHaveValue("4h00");
    expect(dialog.getByText("Desde 01/10/2026 · 44h00 por semana")).toBeInTheDocument();
    expect(dialog.getByText("Desde 01/03/2026 · 44h00 por semana")).toBeInTheDocument();

    await setDate(opened, "Vale a partir de", "01112026");
    expect(dialog.getByText("Começa a valer em 01/11/2026.")).toBeInTheDocument();

    await user.click(dialog.getByRole("button", { name: "Corrigir o horário desde 01/03/2026" }));
    await waitFor(() => expect(dialog.getByLabelText("Segunda")).toHaveFocus());
    expect(dialog.getByLabelText("Segunda")).toHaveValue("9h00");
    expect(dialog.getByLabelText("Sábado")).toHaveValue("0h00");
    expect(dialog.getByLabelText("Vale a partir de")).toHaveValue("01/03/2026");
    expect(dialog.getByText("Já existe um horário desde 01/03/2026. Salvar substitui esse.")).toBeInTheDocument();

    await setDate(opened, "Vale a partir de", "01042026");
    expect(
      dialog.getByText("O horário desde 01/03/2026 continua cadastrado. Para tirar, use Remover."),
    ).toBeInTheDocument();
    await user.click(dialog.getByRole("button", { name: "Salvar" }));
    await waitFor(() =>
      expect(state.saved).toEqual([{ starts_on: "2026-04-01", minutes: SINCE_MARCH.minutes, updated_at: null }]),
    );
  });

  it("sends the version of the date that was typed, not of the schedule being corrected", async () => {
    const state = serveSchedules([SINCE_OCTOBER, SINCE_MARCH]);
    const opened = await open("Horário previsto");
    const { user, dialog } = opened;
    await user.click(await dialog.findByRole("button", { name: "Corrigir o horário desde 01/10/2026" }));
    await setDate(opened, "Vale a partir de", "01032026");
    await user.click(dialog.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(state.saved).toEqual([{ ...SINCE_MARCH, minutes: SINCE_OCTOBER.minutes }]);
  });

  it("says that a schedule with every day at zero ends the expected hours", async () => {
    serveSchedules([{ starts_on: "2026-03-01", minutes: [480, 0, 0, 0, 0, 0, 0], updated_at: UPDATED_AT }]);
    const { user, dialog } = await open("Horário previsto");
    const ends = "Com tudo em 0h00, o previsto deixa de aparecer a partir dessa data.";
    const monday = await dialog.findByLabelText("Segunda");
    expect(dialog.queryByText(ends)).not.toBeInTheDocument();
    await user.clear(monday);
    expect(dialog.queryByText(ends)).not.toBeInTheDocument();
    await user.type(monday, "0");
    expect(dialog.getByText(ends)).toBeInTheDocument();
  });

  it("removes a schedule only after a second step, and keeps the hours already typed", async () => {
    const state = serveSchedules([SINCE_OCTOBER, SINCE_MARCH]);
    const { user, dialog } = await open("Horário previsto");
    const monday = await dialog.findByLabelText("Segunda");
    await user.clear(monday);
    await user.type(monday, "6");
    await user.click(dialog.getByRole("button", { name: "Remover o horário desde 01/10/2026" }));

    const question = await screen.findByRole("dialog", { name: "Remover o horário desde 01/10/2026?" });
    expect(question).toHaveAccessibleDescription("Os dias voltam a usar o horário anterior.");
    expect(dialog.getByRole("button", { name: "Voltar" })).toHaveFocus();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await user.click(dialog.getByRole("button", { name: "Voltar" }));
    expect(dialog.getByLabelText("Segunda")).toHaveValue("6h00");
    expect(state.removed).toEqual([]);

    await user.click(dialog.getByRole("button", { name: "Remover o horário desde 01/03/2026" }));
    expect(screen.getByRole("dialog")).toHaveAccessibleDescription("Os dias ficam sem previsto.");
    await user.click(dialog.getByRole("button", { name: "Remover" }));
    expect(await dialog.findByLabelText("Segunda")).toHaveValue("6h00");
    expect(state.removed).toEqual([{ starts_on: "2026-03-01", updated_at: SINCE_MARCH.updated_at }]);
    expect(notify.success).toHaveBeenCalledWith("Horário removido.");
    expect(dialog.queryByText("Desde 01/03/2026 · 44h00 por semana")).not.toBeInTheDocument();
  });

  it("still says, after “Voltar”, that the schedule being corrected stays, until it is removed", async () => {
    serveSchedules([SINCE_OCTOBER, SINCE_MARCH]);
    const opened = await open("Horário previsto");
    const { user, dialog } = opened;
    const stays = "O horário desde 01/03/2026 continua cadastrado. Para tirar, use Remover.";
    await user.click(await dialog.findByRole("button", { name: "Corrigir o horário desde 01/03/2026" }));
    await setDate(opened, "Vale a partir de", "01042026");
    expect(dialog.getByText(stays)).toBeInTheDocument();

    await user.click(dialog.getByRole("button", { name: "Remover o horário desde 01/03/2026" }));
    await user.click(dialog.getByRole("button", { name: "Voltar" }));
    expect(dialog.getByLabelText("Vale a partir de")).toHaveValue("01/04/2026");
    expect(dialog.getByText(stays)).toBeInTheDocument();

    await user.click(dialog.getByRole("button", { name: "Remover o horário desde 01/03/2026" }));
    await user.click(dialog.getByRole("button", { name: "Remover" }));
    expect(await dialog.findByLabelText("Segunda")).toHaveValue("9h00");
    expect(dialog.queryByText(stays)).not.toBeInTheDocument();
  });

  it("saves over somebody else's change only after “Atualizar” shows it", async () => {
    const state = serveSchedules([SINCE_OCTOBER]);
    const { user, dialog } = await open("Horário previsto");
    const typeMonday = async () => {
      await user.clear(await dialog.findByLabelText("Segunda"));
      await user.type(dialog.getByLabelText("Segunda"), "7");
      await user.click(dialog.getByRole("button", { name: "Salvar" }));
    };
    await dialog.findByLabelText("Segunda");
    state.schedules = [BY_SOMEBODY_ELSE];
    await typeMonday();
    expect(await dialog.findByText(CONFLICT)).toBeInTheDocument();
    await waitFor(() => expect(formAlert()).toHaveFocus());
    expect(dialog.getByLabelText("Segunda")).toHaveValue("7h00");
    expect(dialog.getByLabelText("Terça")).toHaveValue("8h00");
    await user.click(dialog.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(state.saved).toHaveLength(2));
    expect(await dialog.findByText(CONFLICT)).toBeInTheDocument();
    expect(state.saved.map(({ updated_at }) => updated_at)).toEqual([UPDATED_AT, UPDATED_AT]);

    await user.click(dialog.getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(dialog.getByLabelText("Segunda")).toHaveValue("6h00"));
    expect(dialog.getByLabelText("Sábado")).toHaveValue("0h00");
    expect(dialog.getByText("Desde 01/10/2026 · 30h00 por semana")).toBeInTheDocument();
    expect(dialog.queryByText(CONFLICT)).not.toBeInTheDocument();
    await waitFor(() => expect(dialog.getByLabelText("Vale a partir de")).toHaveFocus());
    await typeMonday();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(state.saved.at(-1)).toEqual({ ...BY_SOMEBODY_ELSE, minutes: [420, 360, 360, 360, 360, 0, 0] });
  });

  it("says that somebody else removed the schedule, before its hours are typed again", async () => {
    const state = serveSchedules([SINCE_OCTOBER, SINCE_MARCH]);
    const { user, dialog } = await open("Horário previsto");
    await user.clear(await dialog.findByLabelText("Segunda"));
    await user.type(dialog.getByLabelText("Segunda"), "7");
    state.schedules = [SINCE_MARCH];
    await user.click(dialog.getByRole("button", { name: "Salvar" }));
    await user.click(await dialog.findByRole("button", { name: "Atualizar" }));

    expect(await dialog.findByText(REMOVED)).toBeInTheDocument();
    await waitFor(() => expect(formAlert()).toHaveFocus());
    expect(dialog.getByLabelText("Vale a partir de")).not.toHaveFocus();
    expect(dialog.queryByText(CONFLICT)).not.toBeInTheDocument();
    expect(dialog.queryByRole("button", { name: "Atualizar" })).not.toBeInTheDocument();
    expect(dialog.queryByText("Desde 01/10/2026 · 44h00 por semana")).not.toBeInTheDocument();
    expect(dialog.getByLabelText("Segunda")).toHaveValue("9h00");
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);

    await user.click(dialog.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(state.saved.at(-1)).toEqual({ ...SINCE_MARCH, starts_on: "2026-10-01", updated_at: null });
  });

  it("says the same when the schedule it was removing is already gone", async () => {
    const state = serveSchedules([SINCE_OCTOBER, SINCE_MARCH]);
    const { user, dialog } = await open("Horário previsto");
    await user.click(await dialog.findByRole("button", { name: "Remover o horário desde 01/10/2026" }));
    state.schedules = [BY_SOMEBODY_ELSE, SINCE_MARCH];
    await user.click(dialog.getByRole("button", { name: "Remover" }));
    await dialog.findByText(CONFLICT);
    state.schedules = [SINCE_MARCH];
    await user.click(dialog.getByRole("button", { name: "Atualizar" }));

    expect(await dialog.findByText(REMOVED)).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Horário previsto de José da Silva" })).toBeInTheDocument();
    await waitFor(() => expect(formAlert()).toHaveFocus());
    expect(dialog.getByLabelText("Vale a partir de")).not.toHaveFocus();
  });

  it("holds the fields while “Atualizar” reads, so that nothing typed meanwhile is lost", async () => {
    const state = serveSchedules([SINCE_OCTOBER]);
    const { user, dialog } = await open("Horário previsto");
    await dialog.findByLabelText("Segunda");
    state.schedules = [BY_SOMEBODY_ELSE];
    await user.click(dialog.getByRole("button", { name: "Salvar" }));
    await dialog.findByText(CONFLICT);
    const answer = Promise.withResolvers<void>();
    server.use(
      http.get("/employees/{id}/work-schedules", async ({ response }) => {
        await answer.promise;
        return response(200).json({ data: state.schedules });
      }),
    );
    await user.click(dialog.getByRole("button", { name: "Atualizar" }));
    expect(await dialog.findByRole("button", { name: "Atualizando…" })).toBeDisabled();
    expect(dialog.getByLabelText("Segunda")).toBeDisabled();
    expect(dialog.getByRole("button", { name: "Salvar" })).toBeDisabled();

    answer.resolve();
    await waitFor(() => expect(dialog.getByLabelText("Segunda")).toHaveValue("6h00"));
    expect(dialog.getByLabelText("Segunda")).toBeEnabled();
    expect(dialog.getByRole("button", { name: "Salvar" })).toBeEnabled();
  });

  it("keeps the refusal and what was typed when “Atualizar” has no answer", async () => {
    vi.spyOn(notify, "error");
    const state = serveSchedules([SINCE_OCTOBER]);
    const { user, dialog } = await open("Horário previsto");
    await user.clear(await dialog.findByLabelText("Segunda"));
    await user.type(dialog.getByLabelText("Segunda"), "7");
    state.schedules = [BY_SOMEBODY_ELSE];
    await user.click(dialog.getByRole("button", { name: "Salvar" }));
    await dialog.findByText(CONFLICT);
    const answer = Promise.withResolvers<void>();
    server.use(
      http.get("/employees/{id}/work-schedules", async ({ response }) => {
        await answer.promise;
        return response.untyped(HttpResponse.error());
      }),
    );
    await user.click(dialog.getByRole("button", { name: "Atualizar" }));
    expect(await dialog.findByRole("button", { name: "Atualizando…" })).toBeDisabled();
    answer.resolve();
    await waitFor(() => expect(notify.error).toHaveBeenCalled());
    expect(dialog.getByText(CONFLICT)).toBeInTheDocument();
    await waitFor(() => expect(formAlert()).toHaveFocus());
    expect(dialog.getByLabelText("Segunda")).toHaveValue("7h00");
    expect(dialog.getByLabelText("Segunda")).toBeEnabled();
  });

  it("doesn't take somebody else's change for read after a failure, another window or another removal", async () => {
    const state = serveSchedules([SINCE_OCTOBER, SINCE_MARCH]);
    const { user, dialog } = await open("Horário previsto");
    await user.clear(await dialog.findByLabelText("Segunda"));
    await user.type(dialog.getByLabelText("Segunda"), "7");
    state.schedules = [BY_SOMEBODY_ELSE, SINCE_MARCH];

    server.use(
      http.put("/employees/{id}/work-schedules/{starts_on}", ({ response }) => response.untyped(HttpResponse.error()), {
        once: true,
      }),
    );
    await user.click(dialog.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(formAlert()).toHaveFocus());
    act(() => {
      focusManager.setFocused(false);
      focusManager.setFocused(true);
    });
    focusManager.setFocused(undefined);
    await user.click(dialog.getByRole("button", { name: "Remover o horário desde 01/03/2026" }));
    await user.click(dialog.getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Horário removido."));
    expect(await dialog.findByText("Desde 01/10/2026 · 44h00 por semana")).toBeInTheDocument();

    await user.click(dialog.getByRole("button", { name: "Salvar" }));
    expect(await dialog.findByText(CONFLICT)).toBeInTheDocument();
    expect(state.saved.map(({ updated_at }) => updated_at)).toEqual([UPDATED_AT]);
    expect(state.schedules).toEqual([BY_SOMEBODY_ELSE]);
  });

  it("removes a schedule that somebody else changed only after showing it", async () => {
    const state = serveSchedules([SINCE_OCTOBER, SINCE_MARCH]);
    const { user, dialog } = await open("Horário previsto");
    await user.click(await dialog.findByRole("button", { name: "Remover o horário desde 01/10/2026" }));
    state.schedules = [BY_SOMEBODY_ELSE, SINCE_MARCH];
    await user.click(dialog.getByRole("button", { name: "Remover" }));
    expect(await dialog.findByText(CONFLICT)).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Remover o horário desde 01/10/2026?" })).toBeInTheDocument();

    await user.click(dialog.getByRole("button", { name: "Atualizar" }));
    expect(await dialog.findByLabelText("Segunda")).toHaveValue("6h00");
    expect(dialog.getByText("Desde 01/10/2026 · 30h00 por semana")).toBeInTheDocument();
    await user.click(dialog.getByRole("button", { name: "Remover o horário desde 01/10/2026" }));
    await user.click(dialog.getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Horário removido."));
    expect(state.removed).toEqual([
      { starts_on: "2026-10-01", updated_at: UPDATED_AT },
      { starts_on: "2026-10-01", updated_at: BY_SOMEBODY_ELSE.updated_at },
    ]);
    expect(state.schedules).toEqual([SINCE_MARCH]);
  });

  it("fills the fields again from the list when the schedule being corrected is removed", async () => {
    serveSchedules([SINCE_OCTOBER, SINCE_MARCH]);
    const { user, dialog } = await open("Horário previsto");
    await user.click(await dialog.findByRole("button", { name: "Corrigir o horário desde 01/10/2026" }));
    await user.click(dialog.getByRole("button", { name: "Remover o horário desde 01/10/2026" }));
    await user.click(dialog.getByRole("button", { name: "Remover" }));
    expect(await dialog.findByLabelText("Segunda")).toHaveValue("9h00");
    expect(dialog.getByLabelText("Vale a partir de")).toHaveValue("01/10/2026");
  });

  it("goes back to the list when somebody else had already removed the schedule", async () => {
    const state = serveSchedules([SINCE_OCTOBER]);
    const { user, dialog } = await open("Horário previsto");
    await user.click(await dialog.findByRole("button", { name: "Remover o horário desde 01/10/2026" }));
    state.schedules = [];
    await user.click(dialog.getByRole("button", { name: "Remover" }));
    expect(await dialog.findByText("Meses antes dessa data não mostram previsto.")).toBeInTheDocument();
    expect(notify.info).toHaveBeenCalledWith("Esse horário já tinha sido removido.");
    expect(notify.success).not.toHaveBeenCalled();
  });

  it("shows why a closed month refuses it, with the hours still there", async () => {
    serveSchedules([SINCE_OCTOBER]);
    server.use(
      http.put("/employees/{id}/work-schedules/{starts_on}", ({ response }) =>
        response(422).json(errorBody("month_closed", MONTH_CLOSED)),
      ),
      http.delete("/employees/{id}/work-schedules/{starts_on}", ({ response }) =>
        response(422).json(errorBody("month_closed", MONTH_CLOSED)),
      ),
    );
    const opened = await open("Horário previsto");
    const { user, dialog } = opened;
    await dialog.findByLabelText("Segunda");
    await setDate(opened, "Vale a partir de", "01092026");
    await user.click(dialog.getByRole("button", { name: "Salvar" }));
    expect(await dialog.findByText(MONTH_CLOSED)).toBeInTheDocument();
    await waitFor(() => expect(formAlert()).toHaveFocus());
    expect(dialog.getByLabelText("Vale a partir de")).toHaveValue("01/09/2026");
    expect(dialog.getByLabelText("Segunda")).toHaveValue("8h00");

    await user.click(dialog.getByRole("button", { name: "Remover o horário desde 01/10/2026" }));
    expect(dialog.queryByText(MONTH_CLOSED)).not.toBeInTheDocument();
    await user.click(dialog.getByRole("button", { name: "Remover" }));
    expect(await dialog.findByText(MONTH_CLOSED)).toBeInTheDocument();
    expect(screen.getByRole("dialog", { name: "Remover o horário desde 01/10/2026?" })).toBeInTheDocument();
  });

  it("doesn't save over schedules that it couldn't read", async () => {
    server.use(
      http.get("/employees/{id}/work-schedules", ({ response }) =>
        response.untyped(HttpResponse.json(errorBody("internal", "Erro interno."), { status: 500 })),
      ),
    );
    const { user, dialog } = await open("Horário previsto");
    expect(await dialog.findByText("Não foi possível ver os horários.")).toBeInTheDocument();
    expect(dialog.getByRole("button", { name: "Salvar" })).toBeDisabled();
    serveSchedules([SINCE_OCTOBER]);
    await user.click(dialog.getByRole("button", { name: "Tentar de novo" }));
    expect(await dialog.findByLabelText("Segunda")).toHaveValue("8h00");
    expect(dialog.getByRole("button", { name: "Salvar" })).toBeEnabled();
  });
});

describe("AbsenceDialog", () => {
  it("registers the type and the days, the last one following the first until it is changed", async () => {
    const bodies = serveAbsences();
    const opened = await open("Registrar ausência");
    const { user, dialog } = opened;
    const last = dialog.getByLabelText("Último dia");
    expect(screen.getByRole("dialog", { name: "Registrar ausência de José da Silva" })).toBeInTheDocument();
    expect(dialog.getByLabelText("Primeiro dia")).toHaveValue("16/10/2026");
    expect(last).toHaveValue("16/10/2026");
    expect(dialog.getByText("1 dia.")).toBeInTheDocument();
    for (const kind of dialog.getAllByRole("radio")) expect(kind).not.toBeChecked();
    expect(dialog.getAllByRole("textbox")).toHaveLength(2);
    expect(dialog.getByRole("button", { name: "Registrar" })).toHaveAccessibleDescription(
      "Não informe o motivo aqui, e guarde atestados fora do sistema.",
    );
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);

    await setDate(opened, "Primeiro dia", "19102026");
    expect(last).toHaveValue("19/10/2026");
    await setDate(opened, "Último dia", "30102026");
    expect(dialog.getByText("12 dias.")).toBeInTheDocument();
    await setDate(opened, "Primeiro dia", "20102026");
    expect(last).toHaveValue("30/10/2026");
    expect(dialog.getByText("11 dias.")).toBeInTheDocument();
    await user.click(dialog.getByRole("radio", { name: "Falta justificada" }));
    expect(
      dialog.getByText("11 dias. Dia com previsto 0h00, como domingo ou feriado, não conta como falta."),
    ).toBeInTheDocument();
    await user.click(dialog.getByRole("radio", { name: "Férias" }));
    expect(dialog.getByText("11 dias.")).toBeInTheDocument();
    await user.click(dialog.getByRole("button", { name: "Registrar" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(bodies).toEqual([{ kind: "vacation", starts_on: "2026-10-20", ends_on: "2026-10-30" }]);
    expect(notify.success).toHaveBeenCalledWith("Ausência registrada.");
  });

  it("asks for the type, and refuses a last day before the first", async () => {
    const bodies = serveAbsences();
    const opened = await open("Registrar ausência");
    const { user, dialog } = opened;
    await user.click(dialog.getByRole("button", { name: "Registrar" }));
    expect(await dialog.findByText("Escolha o tipo.")).toBeInTheDocument();
    await waitFor(() => expect(dialog.getByRole("radio", { name: "Férias" })).toHaveFocus());

    await user.click(dialog.getByRole("radio", { name: "Falta" }));
    await setDate(opened, "Último dia", "15102026");
    await user.click(dialog.getByRole("button", { name: "Registrar" }));
    const order = "O último dia não pode ser antes do primeiro.";
    expect(await dialog.findByText(order)).toBeInTheDocument();
    expect(bodies).toEqual([]);
    await setDate(opened, "Primeiro dia", "15102026");
    await waitFor(() => expect(dialog.queryByText(order)).not.toBeInTheDocument());
  });

  it("shows on the day the date that the server refused, and the other refusals above the fields", async () => {
    const refusals = [
      errorBody("invalid", "Informe uma data depois da admissão.", "starts_on"),
      errorBody("absence_overlaps", OVERLAPS),
    ];
    server.use(http.post("/employees/{id}/absences", ({ response }) => response(422).json(refusals.shift() ?? NOT_FOUND)));
    const { user, dialog } = await open("Registrar ausência");
    await user.click(dialog.getByRole("radio", { name: "Folga" }));
    await user.click(dialog.getByRole("button", { name: "Registrar" }));
    const first = dialog.getByLabelText("Primeiro dia");
    await waitFor(() => expect(first).toHaveAccessibleDescription("Informe uma data depois da admissão."));
    await waitFor(() => expect(first).toHaveFocus());

    await user.click(dialog.getByRole("button", { name: "Registrar" }));
    await waitFor(() => expect(formAlert()).toHaveFocus());
    expect(formAlert()).toHaveTextContent(OVERLAPS);
    expect(formAlert()).not.toHaveTextContent("Pode ser a que você acabou de registrar");
    expect(dialog.getByRole("radio", { name: "Folga" })).toBeChecked();
    expect(notify.success).not.toHaveBeenCalled();
  });

  it("says that the absence in the way may be the one whose answer was lost", async () => {
    let calls = 0;
    server.use(
      http.post("/employees/{id}/absences", ({ response }) => {
        calls += 1;
        return calls === 1 ? response.untyped(HttpResponse.error()) : response(422).json(errorBody("absence_overlaps", OVERLAPS));
      }),
    );
    const { user, dialog } = await open("Registrar ausência");
    await user.click(dialog.getByRole("radio", { name: "Férias" }));
    await user.click(dialog.getByRole("button", { name: "Registrar" }));
    expect(await dialog.findByText("Sem conexão com o servidor. Confira a internet e tente de novo.")).toBeInTheDocument();
    await user.click(dialog.getByRole("button", { name: "Registrar" }));
    expect(
      await dialog.findByText(`${OVERLAPS} Pode ser a que você acabou de registrar: confira no ponto do mês.`),
    ).toBeInTheDocument();
  });
});
