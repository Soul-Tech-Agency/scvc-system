import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { describeRegisterRetries, formAlert, lose, open, press, serveRegister, type } from "@/test/register-retries";

import { tasksKeys } from "../api/keys";
import { OBSERVATION_ID, RUN_ID, SECTOR_ID, TASK_ID, aRoutine, aRoutineRun, aSector, aTask, anArea, anObservation } from "../test/factories";
import { serveAreas, serveMe, serveMemberNames, servePeople, serveSectors, wire } from "../test/helpers";
import { serveTask } from "../test/render-page";
import { NewObservationPage } from "./observation-form";
import { RoutineCreatePage } from "./routine-form";
import { TaskCreatePage } from "./task-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const serve = () => {
  serveMe();
  serveMemberNames();
  servePeople();
  serveAreas([anArea()]);
  serveSectors([aSector()]);
};

const observationPage = (query: string) => (
  <NuqsTestingAdapter hasMemory searchParams={query}>
    <NewObservationPage />
  </NuqsTestingAdapter>
);

const see = async (text: string) => {
  const box = await screen.findByLabelText("O que você viu ou fez");
  await userEvent.clear(box);
  await userEvent.type(box, text);
  await press("Continuar");
  await screen.findByRole("heading", { name: "Fotos e vídeos (opcional)" });
};

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  setActiveCompanyId("c1");
});

afterEach(() => vi.restoreAllMocks());

const fillTask = async () => {
  const step = await screen.findByRole("heading", { level: 2 });
  if (step.textContent !== "A tarefa") await press("Voltar");
  await type("Tarefa", "Limpar a moega");
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Área" })).toHaveTextContent("Silos e Armazenagem"));
  await press("Continuar");
  const people = await screen.findByRole("combobox", { name: "Responsáveis" });
  if (screen.queryByRole("button", { name: /^Remover .* dos responsáveis$/ })) return;
  await userEvent.click(people);
  await userEvent.click(await screen.findByRole("option", { name: "João Silva" }));
  await userEvent.keyboard("{Escape}");
};

const raisePriority = async () => userEvent.click(screen.getByRole("radio", { name: "Alta" }));

const fillRoutine = async () => {
  while ((await screen.findByRole("heading", { level: 2 })).textContent !== "A rotina") await press("Voltar");
  await type("Rotina", "Tratar as galinhas");
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Área" })).toHaveTextContent("Silos e Armazenagem"));
  await press("Continuar");
  const people = await screen.findByRole("combobox", { name: "Responsáveis" });
  if (!screen.queryByRole("button", { name: /^Remover .* dos responsáveis$/ })) {
    await userEvent.click(people);
    await userEvent.click(await screen.findByRole("option", { name: "João Silva" }));
    await userEvent.keyboard("{Escape}");
  }
  await press("Continuar");
  await screen.findByRole("button", { name: "Adicionar item" });
};

const addItem = async () => {
  await press("Adicionar item");
  await userEvent.type(await screen.findByRole("textbox", { name: "Item 1" }), "Ração");
};

describeRegisterRetries([
  {
    path: "/tasks",
    data: wire({ data: aTask({ id: "new-task" }) }) as never,
    page: <TaskCreatePage />,
    submit: "Registrar tarefa",
    done: "Tarefa registrada.",
    link: { name: "Ver tarefas (abre em outra aba)", href: "/tarefas" },
    detail: "/tarefas/new-task",
    list: "/tarefas",
    another: "Registrar e adicionar outra",
    steps: true,
    refreshed: [tasksKeys.all],
    serve,
    fill: fillTask,
    edit: raisePriority,
  },
  {
    path: "/routines",
    data: wire({ data: aRoutine() }) as never,
    page: <RoutineCreatePage />,
    submit: "Cadastrar rotina",
    done: "Rotina cadastrada.",
    link: { name: "Ver rotinas (abre em outra aba)", href: "/tarefas/rotinas" },
    detail: "/tarefas/rotinas",
    list: "/tarefas/rotinas",
    another: "Cadastrar e adicionar outra",
    steps: true,
    refreshed: [tasksKeys.all],
    serve,
    fill: fillRoutine,
    edit: addItem,
  },
  {
    path: "/observations",
    data: { data: anObservation({ situation: "ok", opened_task: null }) },
    page: observationPage(`?setor=${SECTOR_ID}&situacao=ok`),
    submit: "Registrar observação",
    done: "Observação registrada.",
    link: { name: "Ver observações (abre em outra aba)", href: "/tarefas/observacoes" },
    detail: `/tarefas/observacoes/${OBSERVATION_ID}`,
    list: "/tarefas/observacoes",
    another: null,
    steps: true,
    refreshed: [tasksKeys.all],
    serve,
    fill: async () => {
      await screen.findByText("Moega · Silos e Armazenagem");
      await see("Tudo em ordem");
    },
    edit: async () => {
      await press("Voltar");
      await see("Tudo limpo");
    },
  },
]);

it.each([
  ["task", `tarefa=${TASK_ID}`, "Ver a tarefa (abre em outra aba)", `/tarefas/${TASK_ID}`],
  ["routine", `execucao=${RUN_ID}`, "Ver a rotina (abre em outra aba)", `/tarefas/execucoes/${RUN_ID}`],
])("offers the %s, and a key of its own, in the observation of one", async (_, parent, name, href) => {
  serve();
  serveTask(aTask());
  const run = aRoutineRun({ sector: { id: SECTOR_ID, name: "Moega" } });
  server.use(http.get("/routine-runs/{id}", ({ response }) => response(200).json(wire({ data: run }))));
  const world = serveRegister("/observations", { data: anObservation({ situation: "ok", opened_task: null }) });
  const first = open(observationPage(`?setor=${SECTOR_ID}&situacao=ok`));
  await see("Tudo em ordem");
  await lose(world, "Registrar observação");
  first.unmount();

  world.resent = true;
  open(observationPage(`?${parent}&situacao=ok`));
  await see("Tudo em ordem");
  await press("Registrar observação");
  await waitFor(() => expect(formAlert()).toHaveTextContent("Este registro já tinha sido salvo."));
  expect(screen.getByRole("link", { name })).toHaveAttribute("href", href);
  expect(world.sent[1].key).not.toBe(world.sent[0].key);
});
