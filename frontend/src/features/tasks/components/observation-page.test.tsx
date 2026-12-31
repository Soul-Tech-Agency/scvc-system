import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";
import { failTheReread } from "@/test/reread";

import { JOAO, OBSERVATION_ID, RUN_ID, TASK_ID, aRoutineRun, aTask, anObservation, anOpenedTask } from "../test/factories";
import { NOT_FOUND, errorJson, serveMe, wire } from "../test/helpers";
import { ObservationPage, placeText } from "./observation-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type ObservationData = components["schemas"]["ObservationData"];

function serveObservation(observation: ObservationData) {
  server.use(http.get("/observations/{id}", ({ response }) => response(200).json({ data: observation })));
}

const severe = anObservation({
  situation: "severe",
  text: "Escada do silo 2 solta\nperto da porta",
  opened_task: anOpenedTask({ id: TASK_ID, number: 13, title: "Fixar a escada", status: "to_do", situation: "on_schedule", deadline: "2026-10-18", responsibles: [JOAO] }),
});

beforeEach(() => {
  resetNavigation();
  serveMe();
});

describe("ObservationPage", () => {
  it("joins the place parts that exist", () => {
    expect(placeText(anObservation())).toBe("Silos e Armazenagem · Moega · telhado");
    expect(placeText(anObservation({ sector: null, point: null }))).toBe("");
  });

  it("shows the observation and the task it opened (AC-17)", async () => {
    serveObservation(severe);
    renderInCompany(<ObservationPage id={OBSERVATION_ID} />);
    expect(await screen.findByRole("heading", { level: 1, name: "Observação de 17/10/2026" })).toBeInTheDocument();
    expect(screen.getByText("Grave")).toBeInTheDocument();
    expect(screen.getByText("Silos e Armazenagem · Moega · telhado")).toBeInTheDocument();
    expect(screen.getByText("Vistoria")).toBeInTheDocument();
    expect(screen.getByText("Ana Souza")).toBeInTheDocument();
    expect(screen.getByRole("heading", { name: "Tarefa aberta" })).toBeInTheDocument();
    expect(screen.getByText("nº 13 · Fixar a escada")).toBeInTheDocument();
    expect(screen.getByText("A fazer")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver tarefa" })).toHaveAttribute("href", `/tarefas/${TASK_ID}`);
    expect(screen.getByRole("link", { name: "Editar" })).toHaveAttribute("href", `/tarefas/observacoes/${OBSERVATION_ID}/editar`);
    expect(screen.getByText("Mudar a situação desta observação não muda a tarefa.")).toBeInTheDocument();
    expect(screen.queryByText("Esta observação é grave e ainda não abriu uma tarefa.")).not.toBeInTheDocument();
  });

  it.each([
    ["offers the day's report to who can read it", ["observation:read"], severe, true],
    ["keeps the day's report from who can't read it", [], severe, false],
    ["leaves the day's report out when the observation has no sector", ["observation:read"], { ...severe, sector: null }, false],
  ])("%s", async (_, permissions, observation, offered) => {
    serveObservation(observation);
    renderInCompany(<ObservationPage id={OBSERVATION_ID} />, { membership: restrictedTo("change_record:read", ...permissions) });
    await userEvent.click(await screen.findByRole("button", { name: "Mais ações" }));
    expect(await screen.findByRole("menuitem", { name: "Ver histórico" })).toBeInTheDocument();
    const report = screen.queryByRole("menuitem", { name: "Ver no relatório do dia" });
    if (offered) expect(report).toHaveAttribute("href", "/tarefas/relatorio?dia=2026-10-17");
    else expect(report).not.toBeInTheDocument();
  });

  it("opens the task for a responsible without task:read, and only for him (ADR 0021 Erratum 1)", async () => {
    const opened = (caller: boolean) => anObservation({ ...severe, opened_task: anOpenedTask({ id: TASK_ID, number: 13, caller_is_responsible: caller }) });
    serveObservation(opened(true));
    const { unmount } = renderInCompany(<ObservationPage id={OBSERVATION_ID} />, { membership: restrictedTo("observation:read") });
    expect(await screen.findByRole("link", { name: "Ver tarefa" })).toHaveAttribute("href", `/tarefas/${TASK_ID}`);
    unmount();

    serveObservation(opened(false));
    renderInCompany(<ObservationPage id={OBSERVATION_ID} />, { membership: restrictedTo("observation:read") });
    await screen.findByRole("heading", { level: 1, name: "Observação de 17/10/2026" });
    expect(screen.queryByRole("link", { name: "Ver tarefa" })).not.toBeInTheDocument();
  });

  it("warns about a grave observation with no task and lets an editor open one", async () => {
    serveObservation(anObservation({ situation: "severe", opened_task: null }));
    const { unmount } = renderInCompany(<ObservationPage id={OBSERVATION_ID} />);
    expect(await screen.findByText("Esta observação é grave e ainda não abriu uma tarefa.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Abrir tarefa" })).toHaveAttribute("href", `/tarefas/observacoes/${OBSERVATION_ID}/editar#tarefa`);
    unmount();
    renderInCompany(<ObservationPage id={OBSERVATION_ID} />, { membership: restrictedTo("observation:read") });
    expect(await screen.findByText("Esta observação é grave e ainda não abriu uma tarefa.")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Abrir tarefa" })).not.toBeInTheDocument();
  });

  it("uses the task as the breadcrumb's parent for who cannot read the observations list", async () => {
    serveObservation(anObservation({ record_of: { kind: "task", id: TASK_ID } }));
    server.use(http.get("/tasks/{id}", ({ response }) => response(200).json(wire({ data: aTask() }))));
    renderInCompany(<ObservationPage id={OBSERVATION_ID} />, { membership: restrictedTo() });
    const trail = await screen.findByRole("navigation", { name: /trilha|breadcrumb|navegação/i });
    expect(await within(trail).findByRole("link", { name: "Tarefa nº 12" })).toHaveAttribute("href", `/tarefas/${TASK_ID}`);
    expect(within(trail).queryByRole("link", { name: "Observações" })).not.toBeInTheDocument();
  });

  it("shows the API's message with Tentar de novo on a failure", async () => {
    const user = userEvent.setup();
    let fail = true;
    server.use(
      http.get("/observations/{id}", ({ response }) =>
        fail ? (response(500).json(errorJson("internal", "Erro no servidor.")) as never) : response(200).json({ data: severe }),
      ),
    );
    renderInCompany(<ObservationPage id={OBSERVATION_ID} />);
    expect(await screen.findByText("Erro no servidor.")).toBeInTheDocument();
    fail = false;
    await user.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Observação de 17/10/2026" })).toBeInTheDocument();
  });

  it("keeps the observation and its files on the screen when a new reading fails", async () => {
    serveObservation(severe);
    const { queryClient } = renderInCompany(<ObservationPage id={OBSERVATION_ID} />);
    await screen.findByRole("heading", { level: 2, name: "Fotos e vídeos (0)" });
    await failTheReread(queryClient, "/observations/:id");
    expect(screen.getByRole("heading", { level: 1, name: "Observação de 17/10/2026" })).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Fotos e vídeos (0)" })).toHaveTextContent("Nenhuma foto ou vídeo.");
  });

  it("names the task it was recorded on", async () => {
    serveObservation(anObservation({ record_of: { kind: "task", id: TASK_ID } }));
    server.use(http.get("/tasks/{id}", ({ response }) => response(200).json(wire({ data: aTask() }))));
    renderInCompany(<ObservationPage id={OBSERVATION_ID} />);
    expect(await screen.findByRole("link", { name: "Tarefa nº 12" })).toHaveAttribute("href", `/tarefas/${TASK_ID}`);
  });

  it("names the routine it was recorded on, which is the way back for who cannot read the observations list", async () => {
    serveObservation(anObservation({ record_of: { kind: "routine_run", id: RUN_ID } }));
    server.use(http.get("/routine-runs/{id}", ({ response }) => response(200).json(wire({ data: aRoutineRun() }))));
    const reader = renderInCompany(<ObservationPage id={OBSERVATION_ID} />);
    const run = await screen.findByRole("link", { name: "Rotina Tratar as galinhas, 17/10/2026" });
    expect(run).toHaveAttribute("href", `/tarefas/execucoes/${RUN_ID}`);
    reader.unmount();

    renderInCompany(<ObservationPage id={OBSERVATION_ID} />, { membership: restrictedTo() });
    const trail = await screen.findByRole("navigation", { name: /trilha|breadcrumb|navegação/i });
    expect(await within(trail).findByRole("link", { name: "Tratar as galinhas" })).toHaveAttribute(
      "href",
      `/tarefas/execucoes/${RUN_ID}`,
    );
  });

  it("does not link a routine that the reader cannot open", async () => {
    serveObservation(anObservation({ record_of: { kind: "routine_run", id: RUN_ID } }));
    server.use(
      http.get("/routine-runs/{id}", ({ response }) => response(403).json(errorJson("forbidden", "Você não tem permissão para esta ação."))),
    );
    renderInCompany(<ObservationPage id={OBSERVATION_ID} />, { membership: restrictedTo("observation:read") });
    expect(await screen.findByText("Rotina")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /^Rotina/ })).not.toBeInTheDocument();
  });

  it("hides editing and the task link from a reader", async () => {
    serveObservation(severe);
    renderInCompany(<ObservationPage id={OBSERVATION_ID} />, { membership: restrictedTo("observation:read") });
    await screen.findByText("nº 13 · Fixar a escada");
    expect(screen.queryByRole("link", { name: "Editar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver tarefa" })).not.toBeInTheDocument();
    expect(screen.queryByText("Mudar a situação desta observação não muda a tarefa.")).not.toBeInTheDocument();
  });

  it("shows not found and forbidden", async () => {
    server.use(http.get("/observations/{id}", ({ response }) => response(404).json(NOT_FOUND)));
    const { unmount } = renderInCompany(<ObservationPage id={OBSERVATION_ID} />);
    expect(await screen.findByText("Registro não encontrado")).toBeInTheDocument();
    unmount();
    server.use(http.get("/observations/{id}", ({ response }) => response(403).json(errorJson("forbidden", "Você não tem permissão para esta ação."))));
    renderInCompany(<ObservationPage id={OBSERVATION_ID} />);
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("leads who came from the round back to it, on the same sector and tab", async () => {
    setLocation(`/tarefas/observacoes/${OBSERVATION_ID}`, "setor=shop&ver=todos");
    serveObservation(anObservation());
    const { container } = renderInCompany(<ObservationPage id={OBSERVATION_ID} />, {
      membership: restrictedTo("observation:create"),
    });
    expect(await screen.findByRole("link", { name: "Voltar para a vistoria" })).toHaveAttribute(
      "href",
      "/tarefas/vistoria?setor=shop&ver=todos",
    );
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("takes the round's sector and tab along to the edit page, so that the way back is still there after it", async () => {
    setLocation(`/tarefas/observacoes/${OBSERVATION_ID}`, "setor=shop&ver=todos");
    serveObservation(anObservation({ situation: "severe", opened_task: null }));
    renderInCompany(<ObservationPage id={OBSERVATION_ID} />);
    const edit = `/tarefas/observacoes/${OBSERVATION_ID}/editar?setor=shop&ver=todos`;
    expect(await screen.findByRole("link", { name: "Editar" })).toHaveAttribute("href", edit);
    expect(screen.getByRole("link", { name: "Abrir tarefa" })).toHaveAttribute("href", `${edit}#tarefa`);
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    expect(await screen.findByRole("menuitem", { name: "Editar" })).toHaveAttribute("href", edit);
  });

  it.each<[string, string, string[]]>([
    ["on an ordinary opening", "", ["observation:create", "observation:read"]],
    ["to who can't open it", "setor=shop", ["observation:read"]],
  ])("offers no way back to the round %s", async (_, search, permissions) => {
    setLocation(`/tarefas/observacoes/${OBSERVATION_ID}`, search);
    serveObservation(anObservation());
    renderInCompany(<ObservationPage id={OBSERVATION_ID} />, { membership: restrictedTo(...permissions) });
    expect(await screen.findByRole("heading", { level: 2, name: "Fotos e vídeos (0)" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Voltar para a vistoria" })).not.toBeInTheDocument();
  });

  it("has no serious accessibility violations", async () => {
    serveObservation(severe);
    const { container } = renderInCompany(<ObservationPage id={OBSERVATION_ID} />);
    await screen.findByText("nº 13 · Fixar a escada");
    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});
