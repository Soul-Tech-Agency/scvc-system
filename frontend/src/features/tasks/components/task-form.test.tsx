import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as mswHttp } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { draftKey, writeDraft } from "@/lib/drafts";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany } from "@/test/factories";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { PersonRef } from "../api/people";
import { emptyTask } from "../schemas/task-schema";
import { AREA_ID, LUIZ_ID, JOAO, JOAO_ID, ME_ID, PEDRO, TASK_ID, aTask, anArea } from "../test/factories";
import { errorJson, serveAreas, serveMe, serveMemberNames, servePeople, serveSectors, wire } from "../test/helpers";
import { renderPage, serveTask } from "../test/render-page";
import { TaskCreatePage, TaskEditPage } from "./task-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

type RegisterTaskBody = components["schemas"]["RegisterTaskBody"];
type UpdateTaskBody = components["schemas"]["UpdateTaskBody"];

function captureRegister(answer?: () => Response) {
  const bodies: RegisterTaskBody[] = [];
  server.use(
    http.post("/tasks", async ({ request, response }) => {
      bodies.push(await request.json());
      if (answer) return response.untyped(answer());
      return response(201).json(wire({ data: aTask({ id: "new-task", responsibles: [JOAO] }) }));
    }),
  );
  return bodies;
}

function captureUpdate() {
  const bodies: UpdateTaskBody[] = [];
  server.use(
    http.patch("/tasks/{id}", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(200).json(wire({ data: aTask() }));
    }),
  );
  return bodies;
}

async function chooseResponsible(name: string) {
  await userEvent.click(screen.getByRole("combobox", { name: "Responsáveis" }));
  await userEvent.click(await screen.findByRole("option", { name }));
  await userEvent.keyboard("{Escape}");
}

describe("TaskCreatePage", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
    serveMemberNames();
    servePeople();
    serveSectors([]);
    vi.spyOn(notify, "success");
  });

  it("validates the first step, then registers with only the filled fields (AC-1)", async () => {
    serveAreas([anArea()]);
    const bodies = captureRegister();
    const { container } = renderPage(<TaskCreatePage />, restrictedTo("task:create", "task:read"));

    expect(await screen.findByRole("heading", { level: 1, name: "Nova tarefa" })).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("Informe a tarefa.")).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);

    await userEvent.type(screen.getByRole("textbox", { name: "Tarefa" }), "Trocar lâmpada da moega");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Área" })).toHaveTextContent("Silos e Armazenagem"));
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

    expect(await screen.findByText("A tarefa recebe o próximo número e aparece em Minhas tarefas dos responsáveis com acesso.")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Média" })).toBeChecked();
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Quem pediu" })).toHaveTextContent("Ana Souza"));
    await userEvent.click(screen.getByRole("button", { name: "Registrar tarefa" }));
    expect(await screen.findByText("Escolha pelo menos um responsável.")).toBeInTheDocument();

    await chooseResponsible("João Silva");
    await userEvent.click(screen.getByRole("radio", { name: "Alta" }));
    await userEvent.click(screen.getByRole("button", { name: "Registrar tarefa" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/tarefas/new-task"));
    expect(bodies).toEqual([
      { title: "Trocar lâmpada da moega", area_id: AREA_ID, responsibles: [{ kind: "member", id: JOAO.user_id }], priority: "high", requester_id: ME_ID },
    ]);
    expect(notify.success).toHaveBeenCalledWith("Tarefa registrada.");
  });

  it("registers an employee without access, marks it and warns that nobody has access (AC-2, AC-5)", async () => {
    serveAreas([anArea()]);
    const bodies = captureRegister();
    renderPage(<TaskCreatePage />, restrictedTo("task:create", "task:read"));

    await userEvent.type(await screen.findByRole("textbox", { name: "Tarefa" }), "Lavar o silo");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Área" })).toHaveTextContent("Silos e Armazenagem"));
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

    await userEvent.click(await screen.findByRole("combobox", { name: "Responsáveis" }));
    expect(await screen.findByRole("option", { name: /Luiz Rocha.*sem acesso/ })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("option", { name: /Luiz Rocha/ }));
    await userEvent.keyboard("{Escape}");

    expect(screen.getByText("Luiz Rocha (sem acesso)")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Remover Luiz Rocha dos responsáveis" })).toBeInTheDocument();
    expect(screen.getByText(/Ninguém escolhido tem acesso ao sistema/).closest("[role=status]")).not.toBeNull();

    await chooseResponsible("João Silva");
    expect(screen.queryByText(/Ninguém escolhido tem acesso/)).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Registrar tarefa" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({
      responsibles: [
        { kind: "employee", id: LUIZ_ID },
        { kind: "member", id: JOAO.user_id },
      ],
    });
    expect(bodies[0]).not.toHaveProperty("responsible_ids");
  });

  it("sends a 422 back to its field on its step (AC-2)", async () => {
    serveAreas([anArea()]);
    captureRegister(() => Response.json(errorJson("invalid", "Informe a tarefa.", "title"), { status: 422 }));
    renderPage(<TaskCreatePage />, restrictedTo("task:create"));

    await userEvent.type(await screen.findByRole("textbox", { name: "Tarefa" }), "   x");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Área" })).toHaveTextContent("Silos e Armazenagem"));
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await chooseResponsible("Pedro Lima");
    await userEvent.click(screen.getByRole("button", { name: "Registrar tarefa" }));

    expect(await screen.findByRole("textbox", { name: "Tarefa" })).toBeInTheDocument();
    expect(await screen.findByText("Informe a tarefa.")).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  async function fillAndContinue() {
    await userEvent.type(await screen.findByRole("textbox", { name: "Tarefa" }), "Trocar lâmpada");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Área" })).toHaveTextContent("Silos e Armazenagem"));
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await chooseResponsible("João Silva");
  }

  it("registers and clears the form for another, keeping the área (Registrar e adicionar outra)", async () => {
    serveAreas([anArea()]);
    const bodies = captureRegister();
    renderPage(<TaskCreatePage />, restrictedTo("task:create", "task:read"));

    await fillAndContinue();
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outra" })[0]);

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(notify.success).toHaveBeenCalledWith("Tarefa registrada.");
    expect(await screen.findByRole("textbox", { name: "Tarefa" })).toHaveValue("");
    expect(screen.getByRole("combobox", { name: "Área" })).toHaveTextContent("Silos e Armazenagem");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows a 404 at the top with Atualizar listas", async () => {
    serveAreas([anArea()]);
    captureRegister(() => Response.json(errorJson("not_found", "A área não existe mais."), { status: 404 }));
    renderPage(<TaskCreatePage />, restrictedTo("task:create"));

    await fillAndContinue();
    await userEvent.click(screen.getByRole("button", { name: "Registrar tarefa" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("A área não existe mais.");
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar listas" }));
    await waitFor(() => expect(screen.queryByText("A área não existe mais.")).not.toBeInTheDocument());
    expect(router.push).not.toHaveBeenCalled();
  });

  it("puts a non-member under Responsáveis and a removed área under Área (AC-2)", async () => {
    serveAreas([anArea()]);
    let answer = errorJson("invalid", "Escolha um membro ou um funcionário atual da companhia.", "responsibles");
    captureRegister(() => Response.json(answer, { status: 422 }));
    renderPage(<TaskCreatePage />, restrictedTo("task:create"));

    await fillAndContinue();
    await userEvent.click(screen.getByRole("button", { name: "Registrar tarefa" }));
    expect(await screen.findByText("Escolha um membro ou um funcionário atual da companhia.")).toBeInTheDocument();

    answer = errorJson("invalid", "Escolha uma área ativa.", "area_id");
    await userEvent.click(screen.getByRole("button", { name: "Registrar tarefa" }));
    expect(await screen.findByText("Escolha uma área ativa.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Área" })).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  describe("with an unfinished task brought back", () => {
    const TO_JOAO: PersonRef = { kind: "member", id: JOAO_ID };
    const TO_JOSE: PersonRef = { kind: "employee", id: LUIZ_ID };
    const AS_JOAO = { ...TO_JOAO, name: "João", access: true };
    const AS_JOSE = { ...TO_JOSE, name: "José", access: false };

    function openUnfinished(responsibles: PersonRef[]) {
      serveAreas([anArea()]);
      writeDraft(draftKey(ME_ID, aCompany().id, "tarefa"), {
        version: 1,
        savedAt: new Date().toISOString(),
        step: "quem-e-quando",
        furthest: "quem-e-quando",
        values: { ...emptyTask(ME_ID, AREA_ID), title: "Varrer o barracão", responsibles },
        omitted: [],
      });
      renderPage(<TaskCreatePage />, restrictedTo("task:create"));
    }

    it("shows the name of who stays when somebody is taken out before the names arrive", async () => {
      const names = Promise.withResolvers<void>();
      server.use(
        mswHttp.get(`${API_URL}/tasks/people`, async () => {
          await names.promise;
          return HttpResponse.json({ data: [AS_JOAO, AS_JOSE] });
        }),
      );
      openUnfinished([TO_JOAO, TO_JOSE]);

      const buttons = await screen.findAllByRole("button", { name: "Remover … dos responsáveis" });
      expect(buttons).toHaveLength(2);
      await userEvent.click(buttons[1]);
      names.resolve();

      expect(await screen.findByRole("button", { name: "Remover João dos responsáveis" })).toBeInTheDocument();
      expect(screen.queryByText("…")).not.toBeInTheDocument();
    });

    it("says that a name was not found when the names can't be read, never that the person was removed", async () => {
      server.use(
        mswHttp.get(`${API_URL}/tasks/people`, () =>
          HttpResponse.json(errorJson("internal", "Erro no servidor."), { status: 500 }),
        ),
      );
      openUnfinished([TO_JOAO, TO_JOSE]);

      expect(await screen.findAllByText("nome não encontrado")).toHaveLength(2);
      await userEvent.click(screen.getAllByRole("button", { name: "Remover nome não encontrado dos responsáveis" })[0]);
      expect(screen.getAllByText("nome não encontrado")).toHaveLength(1);
      expect(screen.queryByText("Funcionário removido")).not.toBeInTheDocument();
    });

    it("says that nobody has access only when it knows everybody who was chosen", async () => {
      server.use(
        mswHttp.get(`${API_URL}/tasks/people`, ({ request }) =>
          new URL(request.url).searchParams.has("search")
            ? HttpResponse.json({ data: [AS_JOSE] })
            : HttpResponse.json(errorJson("internal", "Erro no servidor."), { status: 500 }),
        ),
      );
      openUnfinished([TO_JOAO]);

      await screen.findByText("nome não encontrado");
      await userEvent.click(screen.getByRole("combobox", { name: "Responsáveis" }));
      await userEvent.type(await screen.findByRole("combobox", { name: "Buscar pessoa" }), "jos");
      await userEvent.click(await screen.findByRole("option", { name: /José/ }));
      await userEvent.keyboard("{Escape}");

      expect(screen.getByText("José (sem acesso)")).toBeInTheDocument();
      expect(screen.queryByText(/Ninguém escolhido tem acesso/)).not.toBeInTheDocument();
      await userEvent.click(screen.getByRole("button", { name: "Remover nome não encontrado dos responsáveis" }));
      expect(await screen.findByText(/Ninguém escolhido tem acesso/)).toBeInTheDocument();
    });
  });

  it("asks for areas when the company has none", async () => {
    serveAreas([]);
    renderPage(<TaskCreatePage />, restrictedTo("task:create"));

    expect(await screen.findByText("A companhia ainda não tem áreas. Cadastre as áreas para registrar tarefas.")).toBeInTheDocument();
    expect(screen.getByText("Peça a um dono para cadastrar as áreas.")).toBeInTheDocument();
  });

  it("is forbidden without task:create", () => {
    serveAreas([]);
    renderPage(<TaskCreatePage />, restrictedTo("task:read"));

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});

describe("TaskEditPage", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
    serveMemberNames();
    servePeople();
    serveAreas([anArea()]);
    serveSectors([]);
    vi.spyOn(notify, "success");
  });

  it("sends only what changed and keeps a former member as a chip (AC-8)", async () => {
    serveTask(aTask({ responsibles: [JOAO, { ...PEDRO, member: false, status: "removed" as const }] }));
    const bodies = captureUpdate();
    const { container } = renderPage(<TaskEditPage id={TASK_ID} />, restrictedTo("task:update"));

    const title = await screen.findByRole("textbox", { name: "Tarefa" });
    expect(screen.getByText("nº 12")).toBeInTheDocument();
    expect(screen.getByText("Pedro Lima (não é mais membro)")).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);

    await userEvent.clear(title);
    await userEvent.type(title, "Trocar a lâmpada");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(bodies).toEqual([{ title: "Trocar a lâmpada" }]));
    expect(notify.success).toHaveBeenCalledWith("Alterações salvas.");
    expect(router.push).toHaveBeenCalledWith(`/tarefas/${TASK_ID}`);
  });

  it("saves a task without an area without asking for one", async () => {
    serveTask(aTask({ area: null, responsibles: [JOAO] }));
    const bodies = captureUpdate();
    renderPage(<TaskEditPage id={TASK_ID} />, restrictedTo("task:update"));

    const title = await screen.findByRole("textbox", { name: "Tarefa" });
    await userEvent.clear(title);
    await userEvent.type(title, "Trocar a lâmpada");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(bodies).toEqual([{ title: "Trocar a lâmpada" }]));
  });

  it("saves nothing when nothing changed, and blocks when only former members remain", async () => {
    serveTask(aTask({ responsibles: [{ ...PEDRO, member: false, status: "removed" as const }] }));
    const bodies = captureUpdate();
    renderPage(<TaskEditPage id={TASK_ID} />, restrictedTo("task:update"));

    await screen.findByRole("textbox", { name: "Tarefa" });
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByText("Escolha pelo menos um responsável.")).toBeInTheDocument();

    await chooseResponsible("João Silva");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(bodies).toEqual([{ responsibles: [{ kind: "member", id: PEDRO.user_id }, { kind: "member", id: JOAO.user_id }] }]));
  });

  it("shows the conflict at the top with Atualizar", async () => {
    serveTask(aTask());
    server.use(
      http.patch("/tasks/{id}", ({ response }) =>
        response.untyped(Response.json(errorJson("conflict", "A tarefa mudou enquanto você editava."), { status: 409 })),
      ),
    );
    renderPage(<TaskEditPage id={TASK_ID} />, restrictedTo("task:update"));

    const title = await screen.findByRole("textbox", { name: "Tarefa" });
    await userEvent.type(title, "!");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const alert = await screen.findByRole("alert");
    expect(within(alert).getByText("A tarefa mudou enquanto você editava.")).toBeInTheDocument();
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Tarefa" })).toHaveValue("Trocar lâmpada da moega"));
  });

  it("is forbidden without task:update", () => {
    renderPage(<TaskEditPage id={TASK_ID} />, restrictedTo("task:read"));

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});
