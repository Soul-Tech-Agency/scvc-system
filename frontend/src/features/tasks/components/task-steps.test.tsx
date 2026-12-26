import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http as mswHttp, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { ALREADY_SAVED, formAlert } from "@/test/register-retries";
import { restrictedTo } from "@/test/render";

import { ANA, JOAO, ME_ID, TASK_ID, aStep, aTask } from "../test/factories";
import { errorJson, serveMe } from "../test/helpers";
import { renderPage, serveTask } from "../test/render-page";
import { TaskPage } from "./task-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const URL_STEPS = `${API_URL}/tasks/${TASK_ID}/steps`;
type Step = ReturnType<typeof aStep>;
type Sent = { method: string; id?: string; body?: unknown; key?: string | null };

function serveSteps(initial: Step[]) {
  const state = { steps: initial, sent: [] as Sent[], refuse: null as null | (() => Response), hold: null as null | Promise<void>, reads: 0 };
  const answer = (status = 200) => HttpResponse.json({ data: state.steps }, { status });
  const refused = () => {
    const response = state.refuse?.();
    state.refuse = null;
    return response;
  };
  server.use(
    mswHttp.get(URL_STEPS, () => {
      state.reads += 1;
      return refused() ?? answer();
    }),
    mswHttp.post(URL_STEPS, async ({ request }) => {
      const body = (await request.json()) as { text: string };
      state.sent.push({ method: "POST", body, key: request.headers.get("Idempotency-Key") });
      const response = refused();
      if (response) return response;
      state.steps = [...state.steps, aStep(body.text)];
      return answer(201);
    }),
    mswHttp.patch(`${URL_STEPS}/:id`, async ({ request, params }) => {
      const body = (await request.json()) as { text?: string; position?: number; done?: boolean };
      state.sent.push({ method: "PATCH", id: String(params.id), body });
      const held = state.hold;
      state.hold = null;
      await held;
      const response = refused();
      if (response) return response;
      const step = state.steps.find((one) => one.id === params.id) as Step;
      const next = { ...step, ...(body.text ? { text: body.text } : {}), ...(body.done === undefined ? {} : { ...aStep(step.text, body.done) }) };
      const others = state.steps.filter((one) => one.id !== params.id);
      const place = body.position ? body.position - 1 : state.steps.indexOf(step);
      state.steps = [...others.slice(0, place), next, ...others.slice(place)];
      return answer();
    }),
    mswHttp.delete(`${URL_STEPS}/:id`, ({ params }) => {
      state.sent.push({ method: "DELETE", id: String(params.id) });
      const response = refused();
      if (response) return response;
      state.steps = state.steps.filter((one) => one.id !== params.id);
      return answer();
    }),
  );
  return state;
}

type Who = { task?: Parameters<typeof aTask>[0]; permissions?: Parameters<typeof restrictedTo> };

async function open(steps: Step[], { task = { caller_is_responsible: true, requester: JOAO }, permissions = [] }: Who = {}) {
  serveMe(ME_ID);
  serveTask(aTask({ status: "in_progress", ...task }));
  const state = serveSteps(steps);
  renderPage(<TaskPage id={TASK_ID} />, restrictedTo(...permissions));
  await screen.findByRole("heading", { level: 1 });
  await waitFor(() => expect(state.reads).toBe(1));
  return state;
}

const names = () => within(screen.getByRole("region", { name: "Passos" })).getAllByRole("listitem").map((row) => row.querySelector("label")?.textContent);
const menu = async (step: string, item: string) => {
  await userEvent.click(screen.getByRole("button", { name: `Ações do passo ${step}` }));
  await userEvent.click(await screen.findByRole("menuitem", { name: item }));
};
const MANAGER: Who = { task: { requester: JOAO }, permissions: ["task:read", "task:update"] };

describe("the steps of a task (AC-25, AC-26)", () => {
  beforeEach(() => {
    vi.spyOn(notify, "success");
    vi.spyOn(notify, "error");
  });

  it("shows how many are done and by whom, and a responsible adds by keyboard keeping the focus", async () => {
    const state = await open([aStep("Medir", true), aStep("Cotar", true), aStep("Pedir"), aStep("Comprar"), aStep("Montar")]);
    expect(await screen.findByText("2 de 5")).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: "Medir" })).toHaveAccessibleDescription(/^João Silva · 17\/10\/2026/);
    expect(screen.queryByRole("button", { name: /^Ações do passo/ })).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);

    const field = screen.getByRole("textbox", { name: "Novo passo" });
    await userEvent.type(field, "Limpar{Enter}");
    expect(await screen.findByText("2 de 6")).toBeInTheDocument();
    await waitFor(() => expect(field).toHaveFocus());
    expect(field).toHaveValue("");
    await userEvent.type(field, "Limpar{Enter}");
    await waitFor(() => expect(state.sent).toHaveLength(2));
    expect(state.sent[0]).toMatchObject({ method: "POST", body: { text: "Limpar" } });
  });

  it("asks for the text and shows the API's message on the field", async () => {
    const state = await open([]);
    await userEvent.click(await screen.findByRole("button", { name: "Adicionar" }));
    expect(await screen.findByText("Informe o passo.")).toBeInTheDocument();
    expect(state.sent).toEqual([]);
    state.refuse = () => HttpResponse.json(errorJson("invalid", "O passo tem caracteres inválidos.", "text"), { status: 422 });
    await userEvent.type(screen.getByRole("textbox", { name: "Novo passo" }), "Medir");
    await userEvent.click(screen.getByRole("button", { name: "Adicionar" }));
    expect(await screen.findByText("O passo tem caracteres inválidos.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Novo passo" })).toHaveValue("Medir");
  });

  it("ticks several in a row, in order, and keeps every one", async () => {
    const state = await open([aStep("Medir"), aStep("Cotar"), aStep("Pedir")]);
    const first = Promise.withResolvers<void>();
    state.hold = first.promise;
    await userEvent.click(await screen.findByRole("checkbox", { name: "Medir" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Cotar" }));
    await userEvent.click(screen.getByRole("checkbox", { name: "Pedir" }));
    expect(screen.getByText("3 de 3")).toBeInTheDocument();
    await waitFor(() => expect(state.sent).toHaveLength(1));
    first.resolve();
    await waitFor(() => expect(state.sent).toHaveLength(3));
    expect(state.sent.map((sent) => sent.id)).toEqual(["step-Medir", "step-Cotar", "step-Pedir"]);
    await waitFor(() => expect(screen.getByRole("checkbox", { name: "Pedir" })).toHaveAccessibleDescription(/João Silva/));
    expect(screen.getByText("3 de 3")).toBeInTheDocument();
  });

  it.each([
    ["a conflict", () => HttpResponse.json(errorJson("conflict", "Este registro foi alterado por outra pessoa."), { status: 409 }), "Este registro foi alterado por outra pessoa."],
    ["no answer", () => HttpResponse.error(), null],
  ])("reads the steps again after %s and undoes the tick", async (_name, refuse, message) => {
    const state = await open([aStep("Medir")]);
    const box = await screen.findByRole("checkbox", { name: "Medir" });
    state.refuse = refuse;
    await userEvent.click(box);
    await waitFor(() => expect(state.reads).toBe(2));
    await waitFor(() => expect(box).not.toBeChecked());
    await waitFor(() => expect(notify.error).toHaveBeenCalledTimes(1));
    if (message) expect(notify.error).toHaveBeenCalledWith(message);
  });

  it("reorders, renames and removes with task:update", async () => {
    const state = await open([aStep("Medir"), aStep("Cotar")], MANAGER);
    await screen.findByRole("checkbox", { name: "Cotar" });
    await menu("Cotar", "Mover para cima");
    await waitFor(() => expect(names()).toEqual(["Cotar", "Medir"]));
    expect(state.sent[0]).toEqual({ method: "PATCH", id: "step-Cotar", body: { position: 1, seen_position: 2, seen_neighbour_id: "step-Medir" } });
    expect(await screen.findByText("Passo 1 de 2")).toBeInTheDocument();
    await menu("Cotar", "Mover para baixo");
    await waitFor(() => expect(names()).toEqual(["Medir", "Cotar"]));
    expect(state.sent[1].body).toEqual({ position: 2, seen_position: 1, seen_neighbour_id: "step-Medir" });
    expect(await screen.findByText("Passo 2 de 2")).toBeInTheDocument();

    await menu("Medir", "Renomear");
    const dialog = within(await screen.findByRole("dialog", { name: "Renomear o passo" }));
    await userEvent.clear(dialog.getByRole("textbox", { name: "Passo" }));
    await userEvent.type(dialog.getByRole("textbox", { name: "Passo" }), "Medir o vão{Enter}");
    expect(await screen.findByRole("checkbox", { name: "Medir o vão" })).toBeInTheDocument();
    expect(state.sent[2].body).toEqual({ text: "Medir o vão", seen_text: "Medir" });
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

    await menu("Cotar", "Remover");
    const confirm = within(await screen.findByRole("alertdialog"));
    await userEvent.click(confirm.getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(names()).toEqual(["Medir o vão"]));
    await waitFor(() => expect(screen.getByRole("heading", { name: "Passos" })).toHaveFocus());
    expect(state.sent.at(-1)).toEqual({ method: "DELETE", id: "step-Cotar" });
  });

  it.each(["Renomear", "Mover para baixo"])("says it and reads the steps again when they changed before %s", async (action) => {
    const state = await open([aStep("Medir"), aStep("Cotar")], MANAGER);
    await screen.findByRole("checkbox", { name: "Medir" });
    state.steps = [aStep("Cotar"), { ...aStep("Medir"), text: "Medir o vão" }];
    state.refuse = () => HttpResponse.json(errorJson("conflict", "Este registro foi alterado por outra pessoa."), { status: 409 });
    await menu("Medir", action);
    if (action === "Renomear") {
      const field = await screen.findByRole("textbox", { name: "Passo" });
      await userEvent.type(field, " tudo{Enter}");
      expect(await screen.findByText("Nome atual: Medir o vão")).toBeInTheDocument();
      expect(field).toHaveValue("Medir tudo");
      state.refuse = null;
      await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
      expect(state.sent.at(-1)?.body).toEqual({ text: "Medir tudo", seen_text: "Medir o vão" });
      expect(names()).toEqual(["Cotar", "Medir tudo"]);
    } else {
      await waitFor(() => expect(names()).toEqual(["Cotar", "Medir o vão"]));
    }
    expect(notify.error).toHaveBeenCalledExactlyOnceWith("Este registro foi alterado por outra pessoa.");
    expect(screen.queryByText(/^Passo \d/)).not.toBeInTheDocument();
  });

  it("moves twice in a row without waiting for the answer", async () => {
    const state = await open([aStep("Medir"), aStep("Cotar"), aStep("Pedir")], MANAGER);
    await screen.findByRole("checkbox", { name: "Pedir" });
    const first = Promise.withResolvers<void>();
    state.hold = first.promise;
    await menu("Pedir", "Mover para cima");
    await waitFor(() => expect(names()).toEqual(["Medir", "Pedir", "Cotar"]));
    await menu("Pedir", "Mover para cima");
    first.resolve();
    await waitFor(() => expect(state.sent).toHaveLength(2));
    expect(state.sent[1].body).toEqual({ position: 1, seen_position: 2, seen_neighbour_id: "step-Medir" });
    expect(await screen.findByText("Passo 1 de 3")).toBeInTheDocument();
    expect(names()).toEqual(["Pedir", "Medir", "Cotar"]);
  });

  it("shows the API's message at the limit of 50 and keeps what was typed", async () => {
    const limit = "A tarefa pode ter no máximo 50 passos.";
    const state = await open(Array.from({ length: 50 }, (_, index) => aStep(`Passo ${index + 1}`)));
    state.refuse = () => HttpResponse.json(errorJson("task_step_limit", limit), { status: 422 });
    const field = await screen.findByRole("textbox", { name: "Novo passo" });
    await userEvent.type(field, "Mais um{Enter}");
    await waitFor(() => expect(screen.queryByText(limit) !== null || vi.mocked(notify.error).mock.calls.flat().includes(limit)).toBe(true));
    expect(field).toHaveValue("Mais um");
    expect(screen.getByText("0 de 50")).toBeInTheDocument();
  });

  it("adds once a step whose answer was lost, with the same key", async () => {
    const state = await open([aStep("Medir")]);
    const field = screen.getByRole("textbox", { name: "Novo passo" });
    state.refuse = () => {
      state.steps = [...state.steps, aStep("Cotar")];
      return HttpResponse.error();
    };
    await userEvent.type(field, "Cotar{Enter}");
    expect(await screen.findByText(/nada será duplicado/)).toBeInTheDocument();
    await waitFor(() => expect(names()).toEqual(["Medir", "Cotar"]));
    expect(field).toHaveValue("Cotar");

    for (const sent of [2, 3]) {
      state.refuse = () => HttpResponse.json({ data: state.steps }, { status: 200 });
      await userEvent.type(field, "{Enter}");
      await waitFor(() => expect(state.sent).toHaveLength(sent));
      await waitFor(() => expect(formAlert()).toHaveFocus());
      expect(formAlert()).toHaveTextContent(ALREADY_SAVED);
    }
    expect(field).toHaveValue("Cotar");
    expect(names()).toEqual(["Medir", "Cotar"]);
    expect(state.sent[0].key).toMatch(/^[0-9a-f-]{36}$/);
    expect(new Set(state.sent.map(({ key }) => key)).size).toBe(1);

    await userEvent.click(screen.getByRole("button", { name: "Registrar outro" }));
    await waitFor(() => expect(field).toHaveValue(""));
    expect(names()).toEqual(["Medir", "Cotar", "Cotar"]);
    expect(state.sent[3].key).not.toBe(state.sent[0].key);
  });

  it("adds another text with a new key after the earlier step was already saved", async () => {
    const state = await open([aStep("Medir")]);
    const field = screen.getByRole("textbox", { name: "Novo passo" });
    state.refuse = () => HttpResponse.json({ data: state.steps }, { status: 200 });
    await userEvent.type(field, "Cotar{Enter}");
    await waitFor(() => expect(formAlert()).toHaveFocus());
    expect(formAlert()).toHaveTextContent(ALREADY_SAVED);

    await userEvent.clear(field);
    await userEvent.type(field, "Limpar{Enter}");
    await waitFor(() => expect(field).toHaveValue(""));
    expect(names()).toEqual(["Medir", "Limpar"]);
    expect(state.sent[1].key).not.toBe(state.sent[0].key);
  });

  it("adds another step with a new key when the earlier one was already saved", async () => {
    const state = await open([aStep("Medir")]);
    const field = screen.getByRole("textbox", { name: "Novo passo" });
    state.refuse = () => HttpResponse.error();
    await userEvent.type(field, "Cotar{Enter}");
    await screen.findByText(/nada será duplicado/);
    state.refuse = () =>
      HttpResponse.json(errorJson("idempotency_record_removed", "Este registro já tinha sido salvo."), { status: 422 });
    await userEvent.click(screen.getByRole("button", { name: "Adicionar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Registrar outro" }));

    await waitFor(() => expect(field).toHaveValue(""));
    expect(names()).toEqual(["Medir", "Cotar"]);
    expect(state.sent[2].key).not.toBe(state.sent[1].key);
  });

  it("keeps the focus on the block when the requester removes the last step", async () => {
    await open([aStep("Medir")], { task: { requester: ANA }, permissions: ["task:read"] });
    await screen.findByRole("checkbox", { name: "Medir" });
    await menu("Medir", "Remover");
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(screen.queryByRole("checkbox", { name: "Medir" })).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("heading", { name: "Passos" })).toHaveFocus());
  });

  it("lets the requester put in order but not tick or add", async () => {
    await open([aStep("Medir"), aStep("Cotar")], { task: { requester: ANA }, permissions: ["task:read"] });
    expect(await screen.findByRole("checkbox", { name: "Medir" })).toBeDisabled();
    expect(await screen.findByRole("button", { name: "Ações do passo Medir" })).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Novo passo" })).not.toBeInTheDocument();
  });

  it("only shows them to who only reads, and nothing at all when there are none", async () => {
    const reader: Who = { task: { requester: JOAO }, permissions: ["task:read"] };
    await open([aStep("Medir")], reader);
    expect(await screen.findByRole("checkbox", { name: "Medir" })).toBeDisabled();
    expect(screen.queryByRole("button", { name: /^Ações do passo/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Novo passo" })).not.toBeInTheDocument();
  });

  it("hides the block from a reader of a task without steps", async () => {
    await open([], { task: { requester: JOAO }, permissions: ["task:read"] });
    await waitFor(() => expect(screen.queryByRole("heading", { name: "Passos" })).not.toBeInTheDocument());
  });

  it("fails on its own and tries again", async () => {
    serveMe(ME_ID);
    serveTask(aTask({ caller_is_responsible: true }));
    const state = serveSteps([aStep("Medir")]);
    state.refuse = () => HttpResponse.json(errorJson("internal", "Erro interno. Tente novamente."), { status: 500 });
    renderPage(<TaskPage id={TASK_ID} />, restrictedTo());
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1 })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("checkbox", { name: "Medir" })).toBeInTheDocument();
  });

  it("says when the steps could not be read while concluding, and allows it", async () => {
    serveMe(ME_ID);
    serveTask(aTask({ status: "in_progress", caller_is_responsible: true }));
    const state = serveSteps([aStep("Medir")]);
    const failed = () => HttpResponse.json(errorJson("internal", "Erro interno. Tente novamente."), { status: 500 });
    state.refuse = failed;
    renderPage(<TaskPage id={TASK_ID} />, restrictedTo());
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    state.refuse = failed;
    await userEvent.click(screen.getAllByRole("button", { name: "Concluir" })[0]);
    const dialog = within(await screen.findByRole("dialog"));
    expect(await dialog.findByText("Não foi possível saber quantos passos faltam.")).toBeInTheDocument();
    expect(dialog.getByRole("button", { name: "Concluir tarefa" })).toBeEnabled();
    await userEvent.click(dialog.getByRole("button", { name: "Tentar de novo" }));
    expect(await dialog.findByText("Falta 1 passo.")).toBeInTheDocument();
  });

  it.each([
    [[aStep("Medir", true), aStep("Cotar")], "Falta 1 passo."],
    [[aStep("Medir"), aStep("Cotar"), aStep("Pedir")], "Faltam 3 passos."],
    [[aStep("Medir", true)], null],
  ])("says what is left when concluding, and allows it (AC-26)", async (steps, text) => {
    await open(steps);
    await screen.findByRole("checkbox", { name: "Medir" });
    await userEvent.click(screen.getAllByRole("button", { name: "Concluir" })[0]);
    const dialog = within(await screen.findByRole("dialog"));
    if (text) expect(await dialog.findByText(text)).toBeInTheDocument();
    else expect(dialog.queryByText(/^Falta/)).not.toBeInTheDocument();
    expect(dialog.getByRole("button", { name: "Concluir tarefa" })).toBeEnabled();
  });
});
