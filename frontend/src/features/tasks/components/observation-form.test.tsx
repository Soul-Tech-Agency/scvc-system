import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import type { ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";
import { meQueryOptions } from "@/lib/account/queries";
import { draftKey } from "@/lib/drafts";
import { addDays, todayInBrasilia } from "@/lib/period";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany, aUser } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { createTestQueryClient, renderInCompany, restrictedTo } from "@/test/render";
import { failTheReread } from "@/test/reread";

import { JOAO_ID, LUIZ_ID, ME_ID, aResponsible, OBSERVATION_ID, RUN_ID, SECTOR_ID, TASK_ID, aPerson, aRoutineRun, aSector, aTask, anObservation, asObservation, anOpenedTask } from "../test/factories";
import { NOT_FOUND, errorJson, serveMe, serveMemberNames, servePeople, serveSectors, wire } from "../test/helpers";
import { EditObservationPage, NewObservationPage, changesOf, consequenceText, savedToast } from "./observation-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type RegisterObservationBody = components["schemas"]["RegisterObservationBody"];
type UpdateObservationBody = components["schemas"]["UpdateObservationBody"];

function renderPage(ui: ReactElement, { membership, searchParams = "" }: { membership?: ActiveCompany["membership"]; searchParams?: string } = {}) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} hasMemory>
      {ui}
    </NuqsTestingAdapter>,
    membership ? { membership } : {},
  );
}

function serveRegister(answer: (body: RegisterObservationBody) => Response | undefined = () => undefined) {
  const bodies: RegisterObservationBody[] = [];
  server.use(
    http.post("/observations", async ({ request, response }) => {
      const body = await request.json();
      bodies.push(body);
      const custom = answer(body);
      if (custom) return custom as never;
      return response(201).json({
        data: anObservation({
          situation: body.situation ?? "ok",
          opened_task: body.action ? anOpenedTask({ title: body.action.title ?? "" }) : null,
        }),
      });
    }),
  );
  return bodies;
}

function serveRun(overrides: Parameters<typeof aRoutineRun>[0]) {
  server.use(http.get("/routine-runs/{id}", ({ response }) => response(200).json(wire({ data: aRoutineRun(overrides) }))));
}

beforeEach(() => {
  resetNavigation();
  serveMe();
  serveMemberNames();
  servePeople();
  serveSectors([aSector()]);
});

afterEach(() => {
  resetNavigation();
});

describe("observation form texts", () => {
  it("joins the responsibles and tells the opened task in the toast", () => {
    expect(consequenceText(["João", "Pedro", "Ana"])).toBe("Ao registrar, abrimos uma tarefa para João, Pedro e Ana e ela aparece em Minhas tarefas deles.");
    expect(savedToast(asObservation(anObservation()))).toBe("Observação registrada.");
    expect(savedToast(asObservation(anObservation({ opened_task: anOpenedTask({ id: TASK_ID, number: 13, title: "x", status: "to_do", situation: null, deadline: null, responsibles: [] }) })))).toBe(
      "Observação registrada. Tarefa nº 13 aberta.",
    );
  });

  it("sends only the changed fields on edit", () => {
    const observation = anObservation();
    const values = {
      sector_id: SECTOR_ID,
      point: "telhado",
      situation: "moderate" as const,
      text: " Goteira grande ",
      date: observation.date,
      openTask: false,
      action: { title: "", responsibles: [], deadline: "", priority: "" as const },
    };
    expect(changesOf(values, asObservation(observation))).toEqual({ text: "Goteira grande" });
    expect(changesOf({ ...values, text: observation.text, point: "" }, asObservation(observation))).toEqual({ point: null });
  });
});

describe("NewObservationPage", () => {
  it("locks the sector of the link and shows the round's line", async () => {
    renderPage(<NewObservationPage />, { searchParams: `?setor=${SECTOR_ID}` });
    expect(await screen.findByText("Moega · Silos e Armazenagem")).toBeInTheDocument();
    expect(screen.getByText("Na vistoria de hoje")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Trocar o setor Moega" })).toBeInTheDocument();
  });

  it("asks for the situation and the text (AC-14)", async () => {
    const user = userEvent.setup();
    renderPage(<NewObservationPage />, { searchParams: `?setor=${SECTOR_ID}` });
    await screen.findByText("Moega · Silos e Armazenagem");
    await user.click(screen.getByRole("button", { name: "Registrar observação" }));
    expect(await screen.findByText("Escolha a situação.")).toBeInTheDocument();
    expect(screen.getByText("Descreva o que foi visto.")).toBeInTheDocument();
  });

  it("refuses a date in the future (AC-14)", async () => {
    const user = userEvent.setup();
    renderPage(<NewObservationPage />, { searchParams: `?setor=${SECTOR_ID}&situacao=ok` });
    await screen.findByText("Moega · Silos e Armazenagem");
    await user.type(screen.getByLabelText("O que você viu ou fez"), "Tudo em ordem");
    await user.click(screen.getByRole("button", { name: "Foi em outro dia?" }));
    const date = screen.getByLabelText("Data da observação");
    await user.clear(date);
    const [year, month, day] = addDays(todayInBrasilia(), 2).split("-");
    await user.type(date, `${day}${month}${year}`);
    await user.click(screen.getByRole("button", { name: "Registrar observação" }));
    expect(await screen.findByText("A data não pode ser no futuro.")).toBeInTheDocument();
  });

  it("registers an OK observation without a task and opens it", async () => {
    const user = userEvent.setup();
    const bodies = serveRegister();
    renderPage(<NewObservationPage />, { searchParams: `?setor=${SECTOR_ID}` });
    await screen.findByText("Moega · Silos e Armazenagem");
    await user.click(screen.getByRole("radio", { name: "OK" }));
    expect(screen.getByText("OK: o que está bom.")).toBeInTheDocument();
    await user.type(screen.getByLabelText("Ponto (opcional)"), "telhado");
    await user.type(screen.getByLabelText("O que você viu ou fez"), "Tudo em ordem");
    await user.click(screen.getByRole("button", { name: "Registrar observação" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/tarefas/observacoes/${OBSERVATION_ID}`));
    expect(bodies).toEqual([{ sector_id: SECTOR_ID, point: "telhado", situation: "ok", text: "Tudo em ordem" }]);
  });

  it("defaults to the active caretakers, skipping terminated employees and keeping those without access (AC-14)", async () => {
    serveSectors([
      aSector({
        caretakers: [
          aResponsible(),
          aResponsible({ kind: "employee", id: LUIZ_ID, user_id: null, name: "Luiz Rocha", member: false, access: false }),
          aResponsible({ kind: "employee", id: "e-gone", user_id: null, name: "Ana Gone", member: false, status: "terminated" }),
        ],
      }),
    ]);
    const user = userEvent.setup();
    const bodies = serveRegister();
    renderPage(<NewObservationPage />, { searchParams: `?setor=${SECTOR_ID}` });
    await screen.findByText("Moega · Silos e Armazenagem");
    await user.click(screen.getByRole("radio", { name: "Grave" }));
    await user.type(screen.getByLabelText("O que você viu ou fez"), "Escada solta");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("Luiz Rocha (sem acesso)")).toBeInTheDocument();
    expect(screen.queryByText(/Ana Gone/)).not.toBeInTheDocument();
    await user.type(screen.getByLabelText("O que precisa ser feito"), "Fixar a escada");
    await user.click(screen.getByRole("button", { name: "Registrar observação" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({
      action: { responsibles: [{ kind: "member", id: JOAO_ID }, { kind: "employee", id: LUIZ_ID }] },
    });
  });

  it("makes a Grave observation open a task with the caretakers and Alta (AC-17)", async () => {
    const user = userEvent.setup();
    const bodies = serveRegister();
    renderPage(<NewObservationPage />, { searchParams: `?setor=${SECTOR_ID}` });
    await screen.findByText("Moega · Silos e Armazenagem");
    await user.click(screen.getByRole("radio", { name: "Grave" }));
    await user.type(screen.getByLabelText("O que você viu ou fez"), "Escada do silo 2 solta");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByRole("heading", { name: "Tarefa para resolver" })).toBeInTheDocument();
    const box = screen.getByRole("checkbox", { name: "Abrir uma tarefa para resolver isso" });
    expect(box).toHaveAttribute("aria-checked", "true");
    expect(box).toHaveAttribute("aria-disabled", "true");
    expect(screen.getByRole("radio", { name: "Alta" })).toBeChecked();
    expect(screen.getByText("Quem cuida do setor vem marcado.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Registrar observação" }));
    expect(await screen.findByText("Informe a ação.")).toBeInTheDocument();
    await user.type(screen.getByLabelText("O que precisa ser feito"), "Fixar a escada");
    await user.click(screen.getByRole("button", { name: "Registrar observação" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      sector_id: SECTOR_ID,
      situation: "severe",
      text: "Escada do silo 2 solta",
      action: { title: "Fixar a escada", responsibles: [{ kind: "member", id: JOAO_ID }], deadline: null, priority: "high" },
    });
  });

  it("leaves the task step out for OK and Feito, and makes it optional for Leve (AC-17)", async () => {
    const user = userEvent.setup();
    renderPage(<NewObservationPage />, { searchParams: `?setor=${SECTOR_ID}` });
    await screen.findByText("Moega · Silos e Armazenagem");
    await user.click(screen.getByRole("radio", { name: "Feito" }));
    expect(screen.queryByRole("button", { name: "Continuar" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("radio", { name: "Leve" }));
    expect(await screen.findByRole("button", { name: "Continuar" })).toBeInTheDocument();
    await user.type(screen.getByLabelText("O que você viu ou fez"), "Mato alto");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    const box = await screen.findByRole("checkbox", { name: "Abrir uma tarefa para resolver isso" });
    expect(box).toHaveAttribute("aria-checked", "false");
    expect(screen.queryByLabelText("O que precisa ser feito")).not.toBeInTheDocument();
    await user.click(box);
    expect(screen.getByLabelText("O que precisa ser feito")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Baixa" })).toBeChecked();
  });

  it("puts a 422 of the API under its field", async () => {
    const user = userEvent.setup();
    serveRegister(() => new Response(JSON.stringify(errorJson("invalid", "Escolha um membro ou um funcionário atual da companhia.", "action.responsibles")), { status: 422, headers: { "Content-Type": "application/json" } }));
    renderPage(<NewObservationPage />, { searchParams: `?setor=${SECTOR_ID}` });
    await screen.findByText("Moega · Silos e Armazenagem");
    await user.click(screen.getByRole("radio", { name: "Grave" }));
    await user.type(screen.getByLabelText("O que você viu ou fez"), "Escada solta");
    await user.click(screen.getByRole("button", { name: "Continuar" }));
    await user.type(await screen.findByLabelText("O que precisa ser feito"), "Fixar");
    await user.click(screen.getByRole("button", { name: "Registrar observação" }));
    expect(await screen.findByText("Escolha um membro ou um funcionário atual da companhia.")).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("goes to the observations list on cancel of a round observation", async () => {
    const user = userEvent.setup();
    renderPage(<NewObservationPage />, { searchParams: `?setor=${SECTOR_ID}` });
    await screen.findByText("Moega · Silos e Armazenagem");
    await user.click(screen.getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/tarefas/observacoes"));
  });

  it("shows a 404 of the API at the top with Atualizar listas", async () => {
    const user = userEvent.setup();
    serveRegister(() => new Response(JSON.stringify(errorJson("not_found", "O setor não existe mais.")), { status: 404, headers: { "Content-Type": "application/json" } }));
    renderPage(<NewObservationPage />, { searchParams: `?setor=${SECTOR_ID}&situacao=ok` });
    await screen.findByText("Moega · Silos e Armazenagem");
    await user.type(screen.getByLabelText("O que você viu ou fez"), "Tudo em ordem");
    await user.click(screen.getByRole("button", { name: "Registrar observação" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("O setor não existe mais.");
    await user.click(within(alert).getByRole("button", { name: "Atualizar listas" }));
    await waitFor(() => expect(screen.queryByText("O setor não existe mais.")).not.toBeInTheDocument());
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows a 403 of the API at the top without a button", async () => {
    const user = userEvent.setup();
    serveRegister(() => new Response(JSON.stringify(errorJson("forbidden", "Você não tem permissão para esta ação.")), { status: 403, headers: { "Content-Type": "application/json" } }));
    renderPage(<NewObservationPage />, { searchParams: `?setor=${SECTOR_ID}&situacao=ok` });
    await screen.findByText("Moega · Silos e Armazenagem");
    await user.type(screen.getByLabelText("O que você viu ou fez"), "Tudo em ordem");
    await user.click(screen.getByRole("button", { name: "Registrar observação" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Você não tem permissão para esta ação.");
    expect(within(alert).queryByRole("button")).not.toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("restores the draft of a round observation", async () => {
    window.sessionStorage.setItem(
      draftKey(ME_ID, aCompany().id, "observacao:vistoria"),
      JSON.stringify({
        version: 1,
        savedAt: new Date().toISOString(),
        step: "observacao",
        furthest: "observacao",
        values: { sector_id: SECTOR_ID, point: "portão", situation: "ok", text: "Portão fechado", date: todayInBrasilia(), openTask: false, action: { title: "", responsibles: [], deadline: "", priority: "" } },
        omitted: [],
      }),
    );
    const queryClient = createTestQueryClient();
    queryClient.setQueryData(meQueryOptions().queryKey, aUser({ id: ME_ID, name: "Ana Souza" }));
    renderInCompany(
      <NuqsTestingAdapter hasMemory>
        <NewObservationPage />
      </NuqsTestingAdapter>,
      { queryClient },
    );
    expect(await screen.findByText("Recuperamos o que você digitou.")).toBeInTheDocument();
    expect(screen.getByLabelText("O que você viu ou fez")).toHaveValue("Portão fechado");
    expect(screen.getByLabelText("Ponto (opcional)")).toHaveValue("portão");
    window.sessionStorage.clear();
  });

  it("shows an error with Tentar de novo when the task of the link fails to load", async () => {
    const user = userEvent.setup();
    let fail = true;
    server.use(
      http.get("/tasks/{id}", ({ response }) =>
        fail ? (response(500).json(wire(errorJson("internal", "Erro no servidor."))) as never) : response(200).json(wire({ data: aTask() })),
      ),
    );
    renderPage(<NewObservationPage />, { searchParams: `?tarefa=${TASK_ID}` });
    expect(await screen.findByText("Erro no servidor.")).toBeInTheDocument();
    fail = false;
    await user.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByText("Na tarefa nº 12: Trocar lâmpada da moega")).toBeInTheDocument();
  });

  it("records on a task for its responsible without permissions", async () => {
    const user = userEvent.setup();
    const bodies = serveRegister();
    const task = aTask({ responsibles: [aPerson({ user_id: ME_ID, name: "Ana Souza" })], caller_is_responsible: true, sector: null });
    server.use(http.get("/tasks/{id}", ({ params, response }) => (params.id === "people" ? (undefined as never) : response(200).json(wire({ data: task })))));
    renderPage(<NewObservationPage />, { searchParams: `?tarefa=${TASK_ID}`, membership: restrictedTo() });
    expect(await screen.findByText("Na tarefa nº 12: Trocar lâmpada da moega")).toBeInTheDocument();
    await user.click(await screen.findByRole("radio", { name: "Feito" }));
    await user.type(screen.getByLabelText("O que você viu ou fez"), "Lâmpada trocada");
    await user.click(screen.getByRole("button", { name: "Registrar observação" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/tarefas/${TASK_ID}`));
    expect(bodies[0]).toEqual({ situation: "done", text: "Lâmpada trocada", task_id: TASK_ID });
  });

  it("records on a routine for its responsible without permissions, as Feito and in the routine's sector", async () => {
    const user = userEvent.setup();
    const bodies = serveRegister();
    serveRun({ sector: { id: SECTOR_ID, name: "Moega" } });
    renderPage(<NewObservationPage />, { searchParams: `?execucao=${RUN_ID}`, membership: restrictedTo() });
    expect(await screen.findByText("Na rotina Tratar as galinhas, 17/10/2026")).toBeInTheDocument();
    expect(await screen.findByRole("radio", { name: "Feito" })).toBeChecked();
    expect(screen.getByRole("combobox", { name: "Setor" })).toHaveTextContent("Moega");
    await user.type(screen.getByLabelText("O que você viu ou fez"), "Ovos recolhidos");
    await user.click(screen.getByRole("button", { name: "Registrar observação" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/tarefas/execucoes/${RUN_ID}`));
    expect(bodies).toEqual([{ sector_id: SECTOR_ID, situation: "done", text: "Ovos recolhidos", routine_run_id: RUN_ID }]);
  });

  it.each([
    ["has no sector", null],
    ["had its sector removed", { id: "removed-sector", name: "Galinheiro" }],
  ])("asks for the sector when the routine %s", async (_, sector) => {
    const user = userEvent.setup();
    const bodies = serveRegister();
    serveRun({ sector });
    renderPage(<NewObservationPage />, { searchParams: `?execucao=${RUN_ID}` });
    await user.type(await screen.findByLabelText("O que você viu ou fez"), "Ovos recolhidos");
    await user.click(screen.getByRole("button", { name: "Registrar observação" }));
    expect(await screen.findByText("Escolha o setor.")).toBeInTheDocument();
    expect(bodies).toEqual([]);

    await user.click(screen.getByRole("combobox", { name: "Setor" }));
    await user.click(await screen.findByRole("option", { name: /^Moega/ }));
    await user.click(screen.getByRole("button", { name: "Registrar observação" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ sector_id: SECTOR_ID, routine_run_id: RUN_ID });
  });

  it("explains a routine of the link that does not exist or is somebody else's", async () => {
    server.use(http.get("/routine-runs/{id}", ({ response }) => response(404).json(NOT_FOUND)));
    const { unmount } = renderPage(<NewObservationPage />, { searchParams: `?execucao=${RUN_ID}` });
    expect(await screen.findByRole("link", { name: "Voltar para Hoje" })).toHaveAttribute("href", "/tarefas/hoje");
    unmount();
    serveRun({ caller_is_responsible: false });
    renderPage(<NewObservationPage />, { searchParams: `?execucao=${RUN_ID}`, membership: restrictedTo("routine:read") });
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });

  it("is forbidden without observation:create", async () => {
    renderPage(<NewObservationPage />, { membership: restrictedTo("observation:read") });
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });

  it("has no serious accessibility violations", async () => {
    const { container } = renderPage(<NewObservationPage />, { searchParams: `?setor=${SECTOR_ID}` });
    await screen.findByText("Moega · Silos e Armazenagem");
    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});

describe("EditObservationPage", () => {
  it("saves the changed text", async () => {
    const user = userEvent.setup();
    const bodies: UpdateObservationBody[] = [];
    server.use(
      http.get("/observations/{id}", ({ response }) => response(200).json({ data: anObservation() })),
      http.patch("/observations/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: anObservation() });
      }),
    );
    renderPage(<EditObservationPage id={OBSERVATION_ID} />, { membership: restrictedTo("observation:update") });
    const text = await screen.findByLabelText("O que você viu ou fez");
    await user.clear(text);
    await user.type(text, "Goteira consertada");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/tarefas/observacoes/${OBSERVATION_ID}`));
    expect(bodies).toEqual([{ text: "Goteira consertada" }]);
  });

  it("asks for the sector of an observation made on a routine", async () => {
    const user = userEvent.setup();
    server.use(
      http.get("/observations/{id}", ({ response }) =>
        response(200).json({ data: anObservation({ sector: null, record_of: { kind: "routine_run", id: RUN_ID } }) }),
      ),
    );
    renderPage(<EditObservationPage id={OBSERVATION_ID} />);
    await user.type(await screen.findByLabelText("O que você viu ou fez"), " grande");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Escolha o setor.")).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows the task already opened instead of the task fields", async () => {
    server.use(
      http.get("/observations/{id}", ({ response }) =>
        response(200).json({
          data: anObservation({
            situation: "severe",
            opened_task: anOpenedTask({ id: TASK_ID, number: 13, title: "Fixar a escada", status: "to_do", situation: "on_schedule", deadline: "2026-10-18", responsibles: [] }),
          }),
        }),
      ),
    );
    renderPage(<EditObservationPage id={OBSERVATION_ID} />);
    const section = (await screen.findByRole("heading", { name: "Tarefa aberta" })).closest("section");
    expect(section).not.toBeNull();
    expect(within(section as HTMLElement).getByRole("link", { name: "nº 13 · Fixar a escada" })).toBeInTheDocument();
    expect(screen.getByText("Mudar a situação da observação não muda a tarefa.")).toBeInTheDocument();
    expect(screen.queryByLabelText("O que precisa ser feito")).not.toBeInTheDocument();
  });

  it("shows a 409 at the top with Atualizar", async () => {
    const user = userEvent.setup();
    server.use(
      http.get("/observations/{id}", ({ response }) => response(200).json({ data: anObservation() })),
      http.patch("/observations/{id}", ({ response }) => response(409).json(errorJson("conflict", "A observação mudou enquanto você editava.")) as never),
    );
    renderPage(<EditObservationPage id={OBSERVATION_ID} />);
    const text = await screen.findByLabelText("O que você viu ou fez");
    await user.type(text, " grande");
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("A observação mudou enquanto você editava.");
    await user.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByText("A observação mudou enquanto você editava.")).not.toBeInTheDocument());
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows Registro não encontrado on 404 and ForbiddenState on 403", async () => {
    server.use(http.get("/observations/{id}", ({ response }) => response(404).json(errorJson("not_found", "Registro não encontrado.")) as never));
    const { unmount } = renderPage(<EditObservationPage id={OBSERVATION_ID} />);
    expect(await screen.findByRole("link", { name: "Voltar para Observações" })).toBeInTheDocument();
    unmount();
    server.use(http.get("/observations/{id}", ({ response }) => response(403).json(errorJson("forbidden", "Sem permissão.")) as never));
    renderPage(<EditObservationPage id={OBSERVATION_ID} />);
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });

  it("shows an error with Tentar de novo on a server failure instead of an endless skeleton", async () => {
    const user = userEvent.setup();
    let fail = true;
    server.use(
      http.get("/observations/{id}", ({ response }) =>
        fail ? (response(500).json(errorJson("internal", "Erro no servidor.")) as never) : response(200).json({ data: anObservation() }),
      ),
    );
    renderPage(<EditObservationPage id={OBSERVATION_ID} />);
    expect(await screen.findByText("Erro no servidor.")).toBeInTheDocument();
    fail = false;
    await user.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByLabelText("O que você viu ou fez")).toBeInTheDocument();
  });

  it("is forbidden without observation:update", async () => {
    server.use(http.get("/observations/{id}", ({ response }) => response(200).json({ data: anObservation() })));
    renderPage(<EditObservationPage id={OBSERVATION_ID} />, { membership: restrictedTo("observation:read") });
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });

  it.each([500, 403, 404])("keeps the typed text when reading the observation again answers %i", async (status) => {
    server.use(http.get("/observations/{id}", ({ response }) => response(200).json({ data: anObservation() })));
    const { queryClient } = renderPage(<EditObservationPage id={OBSERVATION_ID} />);
    const text = await screen.findByLabelText("O que você viu ou fez");
    await userEvent.clear(text);
    await userEvent.type(text, "Goteira consertada");
    await failTheReread(queryClient, "/observations/:id", status);
    expect(text).toBeInTheDocument();
    expect(text).toHaveValue("Goteira consertada");
  });
});
