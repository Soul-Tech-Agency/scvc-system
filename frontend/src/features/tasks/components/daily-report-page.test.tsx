import { focusManager, onlineManager } from "@tanstack/react-query";
import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";
import { failTheReread } from "@/test/reread";
import { gate } from "@/test/uploads";

import {
  ANA,
  AREA_ID,
  OBSERVATION_ID,
  PEDRO,
  RUN_ID,
  SECTOR_ID,
  TASK_ID,
  aResponsible,
  anAttachment,
  anOpenedTask,
} from "../test/factories";
import { errorJson } from "../test/helpers";
import { DailyReportPage } from "./daily-report-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type ReportData = components["schemas"]["DailyReportData"];
type ReportedData = components["schemas"]["ReportObservationData"];
type RunData = components["schemas"]["ReportRoutineData"];

const TODAY = "2026-10-17";
const FUTURE = "A data não pode ser no futuro.";
const NOBODY = "Ninguém registrou vistoria neste dia.";
const NO_CONNECTION = "Sem conexão com o servidor. Confira a internet e tente de novo.";

function reported(overrides: Partial<ReportedData> = {}): ReportedData {
  return {
    id: OBSERVATION_ID,
    situation: "moderate",
    text: "Goteira sobre os sacos de adubo",
    author: ANA,
    created_at: "2026-10-17T11:32:00Z",
    attachments: [],
    opened_task: null,
    record_of: { kind: "inspection", id: null, task_number: null, routine_title: null },
    ...overrides,
  };
}

function aRun(overrides: Partial<RunData> = {}): RunData {
  return {
    run_id: RUN_ID,
    title: "Tratar as galinhas",
    responsibles: [aResponsible()],
    status: "pending",
    not_done: true,
    late: false,
    concluded_at: null,
    unchecked_items: [],
    ...overrides,
  };
}

function aReport(overrides: Partial<ReportData> = {}): ReportData {
  return { date: TODAY, inspected_by: [], areas: [], not_visited: [], routines: [], ...overrides };
}

const seenOnTheRoof = (...observations: ReportedData[]): Partial<ReportData> => ({
  inspected_by: [ANA],
  areas: [
    {
      id: AREA_ID,
      name: "Barracão",
      sectors: [{ id: SECTOR_ID, name: "Oficina", score: 4, points: [{ point: "telhado", observations }] }],
    },
  ],
});

function serve(report: Partial<ReportData> = {}): string[] {
  const asked: string[] = [];
  server.use(
    http.get("/daily-reports/{date}", ({ params, response }) => {
      asked.push(params.date);
      return response(200).json({ data: aReport({ date: params.date, ...report }) });
    }),
  );
  return asked;
}

function renderPage({ membership, day }: { membership?: ActiveCompany["membership"]; day?: string } = {}) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={day ? `?dia=${day}` : ""} hasMemory>
      <DailyReportPage />
    </NuqsTestingAdapter>,
    membership ? { membership } : {},
  );
}

const itemsOf = async (name: string) =>
  within(await screen.findByRole("list", { name })).getAllByRole("listitem").map((item) => item.textContent);

beforeEach(() => {
  resetNavigation();
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-10-17T15:00:00Z"));
});

afterEach(() => {
  onlineManager.setOnline(true);
  focusManager.setFocused(undefined);
  vi.useRealTimers();
});

describe("DailyReportPage", () => {
  it("shows who inspected, the counts, and each sector's score and findings by point (AC-15, AC-18)", async () => {
    const asked = serve({
      inspected_by: [ANA, PEDRO],
      areas: [
        {
          id: AREA_ID,
          name: "Barracão",
          sectors: [
            {
              id: SECTOR_ID,
              name: "Oficina",
              score: 3.5,
              points: [
                { point: null, observations: [reported({ id: "yard", situation: "minor", text: "Capim no pátio" })] },
                { point: "telhado", observations: [reported()] },
              ],
            },
            {
              id: "sector-2",
              name: "Galinheiro",
              score: 5,
              points: [
                {
                  point: null,
                  observations: [
                    reported({
                      id: "fine",
                      situation: "ok",
                      text: "Tudo em ordem",
                      author: { ...PEDRO, member: false },
                      created_at: "2026-10-18T02:30:00Z",
                    }),
                  ],
                },
              ],
            },
          ],
        },
      ],
      not_visited: [
        { area: { id: AREA_ID, name: "Barracão" }, sector: { id: "sector-3", name: "Garagem" }, last_observed_on: null },
      ],
      routines: [aRun()],
    });
    const { container } = renderPage();

    expect(await screen.findByText("Vistoria feita por Ana Souza e Pedro Lima.")).toBeInTheDocument();
    expect(asked).toEqual([TODAY]);
    expect(screen.getByRole("heading", { level: 1, name: "Relatório do dia" })).toBeInTheDocument();
    expect(screen.getByText("Sábado, 17/10/2026")).toBeInTheDocument();
    expect(screen.getByText("2 setores visitados · 1 falta visitar · 1 rotina não feita")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 3, name: "Barracão" })).toBeInTheDocument();
    const sectors = screen.getAllByRole("heading", { level: 4 });
    expect(sectors.map((sector) => sector.parentElement?.textContent)).toEqual([
      "OficinaNota 3,5 de 5",
      "GalinheiroNota 5,0 de 5",
    ]);
    expect(await itemsOf("telhado")).toEqual(["MédiaGoteira sobre os sacos de aduboAna Souza · 08:32Abrir"]);
    expect(screen.getByText("Capim no pátio").closest("li")).toHaveTextContent("Leve");
    expect(screen.getByText("Pedro Lima (não é mais membro) · 23:30")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Abrir a observação das 23:30" })).toHaveAttribute(
      "href",
      "/tarefas/observacoes/fine",
    );
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("says the day an observation was registered when it wasn't the one it tells about", async () => {
    serve(seenOnTheRoof(reported()));
    renderPage({ day: "2026-10-15" });
    expect(await screen.findByText("Ana Souza · registrada em 17/10/2026 às 08:32")).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Abrir a observação registrada em 17/10/2026 às 08:32" }),
    ).toBeInTheDocument();
  });

  it.each([
    ["who reads tasks and routines", ["task:read", "routine:read"], false, true, true],
    ["who only reads observations", [], false, false, false],
    ["the responsible of the opened task", [], true, false, true],
  ])("tells where it was seen and the task it opened, with links for %s", async (_, permissions, isMine, reads, opens) => {
    serve(
      seenOnTheRoof(
        reported({
          record_of: { kind: "task", id: TASK_ID, task_number: 7, routine_title: null },
          opened_task: anOpenedTask({ id: "opened", number: 12, caller_is_responsible: isMine }),
        }),
        reported({
          id: "on-a-routine",
          record_of: { kind: "routine_run", id: RUN_ID, task_number: null, routine_title: "Limpar a moega" },
        }),
      ),
    );
    renderPage({ membership: restrictedTo("observation:read", ...permissions) });
    const links = [
      ["Na tarefa nº 7", `/tarefas/${TASK_ID}`, reads],
      ["Na rotina Limpar a moega", `/tarefas/execucoes/${RUN_ID}`, reads],
      ["Abriu a tarefa nº 12 · A fazer", "/tarefas/opened", opens],
    ] as const;
    for (const [text, href, isLink] of links) {
      const shown = await screen.findByText(text);
      if (isLink) expect(shown).toHaveAttribute("href", href);
      else expect(shown.closest("a")).toBeNull();
    }
    expect((await itemsOf("telhado"))[0]).toBe(
      "MédiaGoteira sobre os sacos de aduboNa tarefa nº 7Abriu a tarefa nº 12 · A fazerAna Souza · 08:32Abrir",
    );
  });

  it("opens the photos and videos that were not removed, and gives the focus back (AC-22)", async () => {
    vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:foto");
    vi.spyOn(URL, "revokeObjectURL").mockReturnValue(undefined);
    const picture = () => new HttpResponse("jpeg", { headers: { "Content-Type": "image/jpeg" } });
    server.use(
      http.get("/observations/{id}/attachments/{attachment_id}/preview", ({ response }) => response.untyped(picture())),
      http.get("/observations/{id}/attachments/{attachment_id}", ({ response }) => response.untyped(picture())),
    );
    serve(
      seenOnTheRoof(
        reported({
          attachments: [
            anAttachment(),
            anAttachment({ id: "removed", removed_at: "2026-10-17T12:00:00Z", removed_by: ANA }),
            anAttachment({ id: "second" }),
            anAttachment({ id: "video", kind: "video", content_type: "video/mp4" }),
          ],
        }),
      ),
    );
    const { container } = renderPage();

    const files = within(await screen.findByRole("list", { name: "Fotos e vídeos" }));
    expect(files.getAllByRole("button").map((button) => button.getAttribute("aria-label"))).toEqual([
      "Abrir foto 1 de 2",
      "Abrir foto 2 de 2",
      "Abrir vídeo 1 de 1",
    ]);
    expect(await seriousAxeViolations(container)).toEqual([]);
    const second = files.getByRole("button", { name: "Abrir foto 2 de 2" });
    await userEvent.click(second);
    const viewer = within(await screen.findByRole("dialog", { name: "2 de 3 · Foto" }));
    const alt = "Foto 2 de 2 da observação de 17/10/2026, Oficina, telhado";
    expect(await viewer.findByRole("img", { name: alt })).toBeInTheDocument();
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(second).toHaveFocus());
  });

  it("lists the sectors still to visit with their last visit (AC-16)", async () => {
    serve({
      not_visited: [
        { area: { id: AREA_ID, name: "Barracão" }, sector: { id: "a", name: "Oficina 2" }, last_observed_on: "2026-10-14" },
        { area: { id: "silo", name: "Silo" }, sector: { id: "b", name: "Silo 3" }, last_observed_on: null },
      ],
    });
    const { container } = renderPage();
    const table = await screen.findByRole("table", { name: "Setores que não foram visitados em 17/10/2026" });
    expect(screen.getByRole("heading", { level: 2, name: "Falta visitar (2)" })).toBeInTheDocument();
    const [, first, second] = within(table).getAllByRole("row");
    expect(within(first).getByRole("rowheader")).toHaveTextContent("Oficina 2");
    expect(within(first).getByRole("cell", { name: "14/10/2026" })).toBeInTheDocument();
    expect(within(second).getByRole("cell", { name: "Silo" })).toBeInTheDocument();
    expect(within(second).getByRole("cell", { name: "Nunca visitado" })).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("tells apart the routines not done, done late, and done with items left (AC-25, AC-27)", async () => {
    serve({
      routines: [
        aRun({
          run_id: "late",
          title: "Conferir a balança",
          status: "done",
          not_done: false,
          late: true,
          concluded_at: "2026-10-17T12:00:00Z",
          unchecked_items: ["Nível"],
        }),
        aRun({
          run_id: "items",
          title: "Limpar a moega",
          status: "done",
          not_done: false,
          concluded_at: "2026-10-16T12:00:00Z",
          unchecked_items: ["Vassoura", "Balde"],
        }),
        aRun(),
      ],
    });
    const { container } = renderPage({ day: "2026-10-16" });
    expect(await itemsOf("Não feitas (1)")).toEqual(["Tratar as galinhas · João Silva"]);
    expect(await itemsOf("Feitas com atraso (1)")).toEqual([
      "Conferir a balança · João SilvaFeita em 17/10/2026 (atrasada)Itens sem marcar: Nível",
    ]);
    expect(await itemsOf("Feitas com itens sem marcar (1)")).toEqual(["Limpar a moega: Vassoura, Balde"]);
    expect(screen.queryByText(/^Pendentes/)).not.toBeInTheDocument();
    expect(screen.getByText(/ · 1 rotina não feita$/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Tratar as galinhas" })).toHaveAttribute(
      "href",
      `/tarefas/execucoes/${RUN_ID}`,
    );
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("calls today's open routines pending", async () => {
    serve({ routines: [aRun({ not_done: false }), aRun({ run_id: "other", title: "Regar a horta", not_done: false })] });
    renderPage({ membership: restrictedTo("observation:read") });
    expect(await itemsOf("Pendentes (2)")).toEqual(["Tratar as galinhas · João Silva", "Regar a horta · João Silva"]);
    expect(screen.queryByRole("link", { name: "Regar a horta" })).not.toBeInTheDocument();
    expect(screen.getByText("Nenhum setor visitado · nenhum setor falta · 2 rotinas pendentes")).toBeInTheDocument();
    expect(screen.queryByText(/^Não feitas/)).not.toBeInTheDocument();
  });

  it("says so when nothing was seen, nothing is missing and no routine was left", async () => {
    serve();
    const { container } = renderPage();
    expect(await screen.findByText(NOBODY)).toBeInTheDocument();
    for (const text of [
      "Nenhum setor visitado · nenhum setor falta · nenhuma rotina não feita",
      "Nenhuma vistoria registrada neste dia.",
      "Nenhum setor ficou sem visita.",
      "Nenhuma rotina ficou pendente.",
    ]) {
      expect(screen.getByText(text)).toBeInTheDocument();
    }
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("moves between the days, never past today", async () => {
    const asked = serve();
    renderPage();
    await screen.findByText(NOBODY);
    const next = screen.getByRole("button", { name: "Próximo dia" });
    const today = screen.getByRole("button", { name: "Hoje" });
    expect(next).toBeDisabled();
    expect(today).toBeDisabled();

    await userEvent.click(screen.getByRole("button", { name: "Dia anterior" }));
    expect(await screen.findByText("Relatório de 16/10/2026")).toBeInTheDocument();
    expect(screen.getByText("Sexta-feira, 16/10/2026")).toBeInTheDocument();
    expect(next).toBeEnabled();

    const field = screen.getByRole("textbox", { name: "Dia do relatório" });
    expect(field).toHaveValue("16/10/2026");
    await userEvent.clear(field);
    await userEvent.type(field, "18/10/2026");
    expect(field).toHaveAccessibleDescription(FUTURE);
    await userEvent.clear(field);
    await userEvent.type(field, "10/10/2026");
    expect(await screen.findByText("Relatório de 10/10/2026")).toBeInTheDocument();
    expect(screen.queryByText(FUTURE)).not.toBeInTheDocument();
    expect(asked).toEqual([TODAY, "2026-10-16", "2026-10-10"]);

    await userEvent.click(today);
    expect(await screen.findByText("Relatório de 17/10/2026")).toBeInTheDocument();
    expect(today).toBeDisabled();
  });

  it.each(["2026-10-18", "2026-02-30", "ontem"])("opens on today when the link says %s", async (day) => {
    const asked = serve();
    renderPage({ day });
    expect(await screen.findByText(NOBODY)).toBeInTheDocument();
    expect(screen.getByText("Sábado, 17/10/2026")).toBeInTheDocument();
    expect(asked).toEqual([TODAY]);
  });

  it("keeps the day that was open, marked as busy, until the other one comes", async () => {
    const held = gate();
    server.use(
      http.get("/daily-reports/{date}", async ({ params, response }) => {
        if (params.date !== TODAY) await held.wait;
        return response(200).json({ data: aReport({ date: params.date }) });
      }),
    );
    const { container } = renderPage();
    await screen.findByText(NOBODY);
    await userEvent.click(screen.getByRole("button", { name: "Dia anterior" }));
    await waitFor(() => expect(container.querySelector('[aria-busy="true"]')).toHaveTextContent(NOBODY));
    expect(screen.getByText("Relatório de 17/10/2026")).toBeInTheDocument();

    held.open();
    expect(await screen.findByText("Relatório de 16/10/2026")).toBeInTheDocument();
    expect(container.querySelector('[aria-busy="true"]')).toBeNull();
  });

  it("doesn't leave yesterday's report under today's date when the day turns with the page open", async () => {
    const held = gate();
    server.use(
      http.get("/daily-reports/{date}", async ({ params, response }) => {
        if (params.date !== TODAY) await held.wait;
        return response(200).json({ data: aReport({ date: params.date }) });
      }),
    );
    renderPage();
    await screen.findByText(NOBODY);
    vi.setSystemTime(new Date("2026-10-18T10:00:00Z"));
    act(() => {
      focusManager.setFocused(false);
      focusManager.setFocused(true);
    });
    expect(await screen.findByText("Domingo, 18/10/2026")).toBeInTheDocument();
    expect(screen.queryByText(NOBODY)).not.toBeInTheDocument();

    held.open();
    expect(await screen.findByText("Relatório de 18/10/2026")).toBeInTheDocument();
    expect(screen.getByText(NOBODY)).toBeInTheDocument();
  });

  it("leaves the open photo alone when the day turns, and turns the day once it is closed", async () => {
    vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:foto");
    vi.spyOn(URL, "revokeObjectURL").mockReturnValue(undefined);
    const picture = () => new HttpResponse("jpeg", { headers: { "Content-Type": "image/jpeg" } });
    const asked: string[] = [];
    server.use(
      http.get("/daily-reports/{date}", ({ params, response }) => {
        asked.push(params.date);
        const seen = params.date === TODAY ? seenOnTheRoof(reported({ attachments: [anAttachment()] })) : {};
        return response(200).json({ data: aReport({ date: params.date, ...seen }) });
      }),
      http.get("/observations/{id}/attachments/{attachment_id}/preview", ({ response }) => response.untyped(picture())),
      http.get("/observations/{id}/attachments/{attachment_id}", ({ response }) => response.untyped(picture())),
    );
    renderPage();
    await userEvent.click(await screen.findByRole("button", { name: "Abrir foto 1 de 1" }));
    const viewer = await screen.findByRole("dialog", { name: "Foto 1 de 1" });

    vi.setSystemTime(new Date("2026-10-18T10:00:00Z"));
    act(() => {
      focusManager.setFocused(false);
      focusManager.setFocused(true);
    });
    await waitFor(() => expect(asked).toEqual([TODAY, TODAY]));
    expect(viewer).toBeInTheDocument();
    expect(screen.getByText("Sábado, 17/10/2026")).toBeInTheDocument();

    await userEvent.keyboard("{Escape}");
    expect(await screen.findByText("Domingo, 18/10/2026")).toBeInTheDocument();
    expect(await screen.findByText(NOBODY)).toBeInTheDocument();
  });

  it("says that there is no connection instead of loading for ever, and reads today once it is back", async () => {
    const asked = serve();
    onlineManager.setOnline(false);
    renderPage();
    expect(await screen.findByText(NO_CONNECTION)).toBeInTheDocument();
    expect(screen.queryByText("Carregando…")).not.toBeInTheDocument();
    act(() => onlineManager.setOnline(true));
    expect(await screen.findByText(NOBODY)).toBeInTheDocument();
    expect(screen.queryByText(NO_CONNECTION)).not.toBeInTheDocument();
    expect(asked).toEqual([TODAY]);
  });

  it("says it over the day that was open when another one is asked without connection", async () => {
    serve();
    const { container } = renderPage();
    await screen.findByText(NOBODY);
    act(() => onlineManager.setOnline(false));
    await userEvent.click(screen.getByRole("button", { name: "Dia anterior" }));
    expect(await screen.findByText(NO_CONNECTION)).toBeInTheDocument();
    expect(container.querySelector('[aria-busy="true"]')).toHaveTextContent(NOBODY);
  });

  it("shows the API's message with Tentar de novo, and keeps what it has when reading again fails", async () => {
    server.use(
      http.get("/daily-reports/{date}", ({ response }) =>
        response.untyped(HttpResponse.json(errorJson("internal", "Erro no servidor."), { status: 500 })),
      ),
    );
    const { queryClient } = renderPage();
    expect(await screen.findByText("Erro no servidor.")).toBeInTheDocument();
    serve();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByText(NOBODY)).toBeInTheDocument();
    expect(screen.queryByText("Erro no servidor.")).not.toBeInTheDocument();

    await failTheReread(queryClient, "/daily-reports/:date");
    expect(await screen.findByText("Erro interno.")).toBeInTheDocument();
    expect(screen.getByText(NOBODY)).toBeInTheDocument();
  });

  it("is forbidden without observation:read, and when the API refuses", async () => {
    const asked = serve();
    const { unmount } = renderPage({ membership: restrictedTo("task:read", "routine:read") });
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
    expect(asked).toEqual([]);
    unmount();

    server.use(
      http.get("/daily-reports/{date}", ({ response }) =>
        response.untyped(HttpResponse.json(errorJson("forbidden", "Sem permissão."), { status: 403 })),
      ),
    );
    renderPage();
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Relatório do dia" })).not.toBeInTheDocument();
  });
});
