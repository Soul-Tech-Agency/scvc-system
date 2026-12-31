import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import type { ReactElement } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { accountKeys } from "@/lib/account/keys";
import type { components } from "@/lib/api/schema";
import { draftKey, writeDraft } from "@/lib/drafts";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany, aUser } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { createTestQueryClient, renderInCompany, restrictedTo } from "@/test/render";

import { tasksKeys } from "../api/keys";
import type { Routine } from "../api/routines";
import { emptyRoutine } from "../schemas/routine-schema";
import { AREA_ID, JOAO_ID, LUIZ_ID, ME_ID, ROUTINE_ID, SECTOR_ID, aResponsible, aRoutine, aSector, anArea } from "../test/factories";
import { NOT_FOUND, errorJson, serveAreas, servePeople, serveRoutines, serveSectors, wire } from "../test/helpers";
import { RoutineCreatePage, RoutineEditPage } from "./routine-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

type RegisterRoutineBody = components["schemas"]["RegisterRoutineBody"];
type UpdateRoutineBody = components["schemas"]["UpdateRoutineBody"];

const JOAO = { kind: "member", id: JOAO_ID } as const;
const JOSE = { kind: "employee", id: LUIZ_ID } as const;

function open(ui: ReactElement, membership?: ActiveCompany["membership"], searchParams = "") {
  const queryClient = createTestQueryClient();
  queryClient.setQueryData(accountKeys.me(), aUser({ id: ME_ID }));
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} hasMemory>
      {ui}
    </NuqsTestingAdapter>,
    { queryClient, ...(membership ? { membership } : {}) },
  );
}

function captureRegister(answer?: () => Response) {
  const bodies: RegisterRoutineBody[] = [];
  server.use(
    http.post("/routines", async ({ request, response }) => {
      bodies.push(await request.json());
      return answer ? response.untyped(answer()) : response(201).json(wire({ data: aRoutine() }));
    }),
  );
  return bodies;
}

function captureUpdate(answer?: () => Response) {
  const bodies: UpdateRoutineBody[] = [];
  server.use(
    http.patch("/routines/{id}", async ({ request, response }) => {
      bodies.push(await request.json());
      return answer ? response.untyped(answer()) : response(200).json(wire({ data: aRoutine() }));
    }),
  );
  return bodies;
}

const press = async (name: string) => userEvent.click(screen.getAllByRole("button", { name })[0]);
const choose = async (name: string) => userEvent.click(screen.getByRole("radio", { name }));

async function fillFirstStep(title = "Tratar as galinhas") {
  await userEvent.type(await screen.findByRole("textbox", { name: "Rotina" }), title);
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Área" })).toHaveTextContent("Silos e Armazenagem"));
  await press("Continuar");
}

async function choosePerson(name: RegExp) {
  await userEvent.click(await screen.findByRole("combobox", { name: "Responsáveis" }));
  await userEvent.click(await screen.findByRole("option", { name }));
  await userEvent.keyboard("{Escape}");
}

async function addItems(...items: string[]) {
  for (const item of items) {
    await press("Adicionar item");
    await waitFor(() => expect(screen.getAllByRole("textbox").at(-1)).toHaveFocus());
    await userEvent.keyboard(item);
  }
}

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-10-17T15:00:00Z"));
  servePeople([
    { kind: "member", id: JOAO_ID, name: "João", access: true },
    { kind: "employee", id: LUIZ_ID, name: "José", access: false },
  ]);
  serveAreas([anArea()]);
  serveSectors([aSector()]);
  vi.spyOn(notify, "success");
  vi.spyOn(notify, "error");
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("RoutineCreatePage", () => {
  it("registers a daily routine with its list, for a person with access and one without (AC-25)", async () => {
    const bodies = captureRegister();
    const { container } = open(<RoutineCreatePage />, restrictedTo("routine:create", "routine:read"));

    expect(await screen.findByRole("heading", { level: 1, name: "Nova rotina" })).toBeInTheDocument();
    await screen.findByRole("textbox", { name: "Rotina" });
    await press("Continuar");
    expect(await screen.findByText("Informe a rotina.")).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
    await fillFirstStep();

    expect(
      await screen.findByText(
        "Quem tem acesso vê as execuções em Hoje. Quem está sem acesso não vê: quem pode alterar rotinas conclui por ele.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Todo dia" })).toBeChecked();
    expect(screen.getByText("Dias previstos: 17/10/2026, 18/10/2026, 19/10/2026").closest("[role=status]")).not.toBeNull();
    await press("Continuar");
    expect(await screen.findByText("Escolha pelo menos um responsável.")).toBeInTheDocument();
    await choosePerson(/^João/);
    await choosePerson(/^José/);
    expect(screen.getByText("José (sem acesso)")).toBeInTheDocument();
    await press("Continuar");

    expect(await screen.findByText("A rotina aparece em Hoje de cada responsável nos dias previstos.")).toBeInTheDocument();
    await addItems("Ração", "Água", "Ovos");
    expect(await seriousAxeViolations(container)).toEqual([]);
    await press("Cadastrar rotina");

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/tarefas/rotinas"));
    expect(bodies).toEqual([
      {
        title: "Tratar as galinhas",
        area_id: AREA_ID,
        responsibles: [JOAO, JOSE],
        recurrence: { kind: "daily" },
        start_date: "2026-10-17",
        items: [{ text: "Ração" }, { text: "Água" }, { text: "Ovos" }],
      },
    ]);
    expect(notify.success).toHaveBeenCalledWith("Rotina cadastrada.");
  });

  it("types the list with Enter after each item, and registers only by the button, without the last empty line", async () => {
    const bodies = captureRegister();
    open(<RoutineCreatePage />, restrictedTo("routine:create", "routine:read"));
    await fillFirstStep();
    await choosePerson(/^João/);
    await press("Continuar");
    await screen.findByRole("button", { name: "Adicionar item" });
    await press("Adicionar item");
    for (const typed of ["Ração{Enter}", "Água{Enter}", "Ovos{Enter}"]) {
      await waitFor(() => expect(screen.getAllByRole("textbox").at(-1)).toHaveFocus());
      await userEvent.keyboard(typed);
    }

    const list = () => screen.getAllByRole<HTMLInputElement>("textbox");
    await waitFor(() => expect(list().map((input) => input.value)).toEqual(["Ração", "Água", "Ovos", ""]));
    expect(list()[0]).toHaveAttribute("enterkeyhint", "next");
    expect(bodies).toEqual([]);

    await press("Cadastrar rotina");
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0].items).toEqual([{ text: "Ração" }, { text: "Água" }, { text: "Ovos" }]);
  });

  it("shows the next days of a weekly routine once a weekday is chosen (AC-26)", async () => {
    const bodies = captureRegister();
    const { container } = open(<RoutineCreatePage />, restrictedTo("routine:create", "routine:read"));
    await fillFirstStep();
    await choosePerson(/^João/);

    await choose("Em dias da semana");
    expect(screen.getByText("Campos de dias da semana mostrados.")).toBeInTheDocument();
    expect(screen.queryByText(/^Dias previstos/)).not.toBeInTheDocument();
    await press("Continuar");
    expect(await screen.findByText("Escolha pelo menos um dia da semana.")).toBeInTheDocument();
    const days = within(screen.getByRole("group", { name: "Dias da semana" }));
    expect(days.getAllByRole("checkbox")).toHaveLength(7);
    await waitFor(() => expect(days.getByRole("checkbox", { name: "Domingo" })).toHaveFocus());
    expect(days.getByRole("checkbox", { name: "Domingo" })).toHaveAccessibleDescription("Escolha pelo menos um dia da semana.");

    await userEvent.click(days.getByRole("checkbox", { name: "Quinta-feira" }));
    await userEvent.click(days.getByRole("checkbox", { name: "Segunda-feira" }));
    expect(await screen.findByText("Dias previstos: 19/10/2026, 22/10/2026, 26/10/2026")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText("Escolha pelo menos um dia da semana.")).not.toBeInTheDocument());
    expect(await seriousAxeViolations(container)).toEqual([]);

    await press("Continuar");
    await screen.findByRole("button", { name: "Adicionar item" });
    await press("Cadastrar rotina");
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ recurrence: { kind: "weekly", weekdays: [1, 4] }, items: [] });
  });

  it("asks how many days there are between two times, and forgets it when the routine is daily again (AC-26)", async () => {
    const bodies = captureRegister();
    open(<RoutineCreatePage />, restrictedTo("routine:create", "routine:read"));
    await fillFirstStep();
    await choosePerson(/^João/);

    await choose("A cada alguns dias");
    const box = screen.getByRole("textbox", { name: "A cada quantos dias" });
    expect(box).toHaveValue("2");
    await userEvent.clear(box);
    await userEvent.type(box, "1");
    await press("Continuar");
    expect(await screen.findByText("Informe a cada quantos dias, de 2 a 365.")).toBeInTheDocument();
    await userEvent.clear(box);
    await userEvent.type(box, "3");
    expect(await screen.findByText("Dias previstos: 17/10/2026, 20/10/2026, 23/10/2026")).toBeInTheDocument();
    await userEvent.clear(box);

    await choose("Todo dia");
    expect(screen.queryByRole("textbox", { name: "A cada quantos dias" })).not.toBeInTheDocument();
    await press("Continuar");
    await screen.findByRole("button", { name: "Adicionar item" });
    await press("Cadastrar rotina");
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0].recurrence).toEqual({ kind: "daily" });
  });

  it.each([
    ["area_id", "Escolha uma área ativa.", () => screen.getByRole("combobox", { name: "Área" })],
    [
      "responsibles",
      "Escolha um membro ou um funcionário atual da companhia.",
      () => screen.getByRole("combobox", { name: "Responsáveis" }),
    ],
    ["recurrence", "Escolha como a rotina se repete.", () => screen.getByRole("radio", { name: "Todo dia" })],
    ["start_date", "Data inválida. Use dd/mm/aaaa.", () => screen.getByRole("textbox", { name: "Começa em" })],
    ["items.1.text", "Use até 200 caracteres.", () => screen.getByRole("textbox", { name: "Item 2" })],
  ])("shows the API's error of %s on its field, wherever its step is", async (field, message, at) => {
    captureRegister(() => Response.json(errorJson("invalid", message, field), { status: 422 }));
    open(<RoutineCreatePage />, restrictedTo("routine:create", "routine:read"));
    await fillFirstStep();
    await choosePerson(/^João/);
    await press("Continuar");
    await screen.findByRole("button", { name: "Adicionar item" });
    await addItems("Ração", "Água");
    await press("Cadastrar rotina");

    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(at()).toHaveAccessibleDescription(expect.stringContaining(message));
    expect(router.push).not.toHaveBeenCalled();
  });

  it("says a conflict in a toast and keeps the form as it was", async () => {
    captureRegister(() => Response.json(errorJson("conflict", "A área mudou. Tente de novo."), { status: 409 }));
    open(<RoutineCreatePage />, restrictedTo("routine:create", "routine:read"));
    await fillFirstStep();
    await choosePerson(/^João/);
    await press("Continuar");
    await screen.findByRole("button", { name: "Adicionar item" });
    await addItems("Ração");
    await press("Cadastrar rotina");

    await waitFor(() => expect(notify.error).toHaveBeenCalledWith("A área mudou. Tente de novo."));
    expect(screen.getByRole("textbox", { name: "Item 1" })).toHaveValue("Ração");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("keeps the limit of active routines on the form, with the list in another tab (AC-28a)", async () => {
    const limit = "Esta companhia já tem 200 rotinas ativas. Remova uma que não usa mais para cadastrar outra.";
    captureRegister(() => Response.json(errorJson("routine_limit", limit), { status: 422 }));
    open(<RoutineCreatePage />, restrictedTo("routine:create", "routine:read"));
    await fillFirstStep();
    await choosePerson(/^João/);
    await press("Continuar");
    await screen.findByRole("button", { name: "Adicionar item" });
    expect(screen.queryByRole("link", { name: "Ver rotinas (abre em outra aba)" })).not.toBeInTheDocument();
    await press("Cadastrar rotina");

    expect(await screen.findByText(limit)).toBeInTheDocument();
    expect(notify.error).not.toHaveBeenCalled();
    const list = screen.getByRole("link", { name: "Ver rotinas (abre em outra aba)" });
    expect(list).toHaveAttribute("href", "/tarefas/rotinas");
    expect(list).toHaveAttribute("target", "_blank");
  });

  it("starts another with the same área and people, by their names", async () => {
    const bodies = captureRegister();
    open(<RoutineCreatePage />, restrictedTo("routine:create", "routine:read"));
    await fillFirstStep();
    await choosePerson(/^João/);
    await press("Continuar");
    await screen.findByRole("button", { name: "Adicionar item" });
    await addItems("Ração");
    await userEvent.tab();
    await press("Cadastrar e adicionar outra");

    await waitFor(() => expect(bodies).toHaveLength(1));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Rotina" })).toHaveValue(""));
    expect(screen.getByRole("combobox", { name: "Área" })).toHaveTextContent("Silos e Armazenagem");
    expect(router.push).not.toHaveBeenCalled();

    await fillFirstStep("Limpar a moega");
    expect(await screen.findByRole("button", { name: "Remover João dos responsáveis" })).toBeInTheDocument();
    await press("Continuar");
    expect(await screen.findByText("0 de 30 itens")).toBeInTheDocument();
    await press("Cadastrar rotina");
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]).toMatchObject({ title: "Limpar a moega", area_id: AREA_ID, responsibles: [JOAO], items: [] });
  });

  it("brings back an unfinished routine with the names of its people", async () => {
    writeDraft(draftKey(ME_ID, aCompany().id, "rotina"), {
      version: 1,
      savedAt: new Date().toISOString(),
      step: "quem-e-quando",
      furthest: "quem-e-quando",
      values: { ...emptyRoutine("2026-10-17", { area_id: AREA_ID, responsibles: [JOAO, JOSE] }), title: "Tratar as galinhas" },
      omitted: [],
    });
    open(<RoutineCreatePage />, restrictedTo("routine:create", "routine:read"));

    expect(await screen.findByText("Recuperamos o que você digitou.")).toBeInTheDocument();
    expect(await screen.findByRole("button", { name: "Remover João dos responsáveis" })).toBeInTheDocument();
    expect(screen.getByText("José (sem acesso)")).toBeInTheDocument();
  });

  it("asks for areas when the company has none", async () => {
    serveAreas([]);
    open(<RoutineCreatePage />, restrictedTo("routine:create"));
    expect(
      await screen.findByText("A companhia ainda não tem áreas. Cadastre as áreas para cadastrar rotinas."),
    ).toBeInTheDocument();
    expect(screen.getByText("Peça a um dono para cadastrar as áreas.")).toBeInTheDocument();
  });

  it("goes to Hoje when the person can register but not read routines", async () => {
    captureRegister();
    open(<RoutineCreatePage />, restrictedTo("routine:create"));
    await fillFirstStep();
    await choosePerson(/^João/);
    await press("Continuar");
    await screen.findByRole("button", { name: "Adicionar item" });
    await press("Cadastrar rotina");
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/tarefas/hoje"));
  });

  it("is forbidden without routine:create", () => {
    open(<RoutineCreatePage />, restrictedTo("routine:read", "routine:update"));
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});

describe("RoutineEditPage", () => {
  const editor = restrictedTo("routine:read", "routine:update");

  it("sends only what changed, and says it counts from tomorrow (AC-28)", async () => {
    serveRoutines([aRoutine()]);
    const bodies = captureUpdate();
    const { container } = open(<RoutineEditPage id={ROUTINE_ID} />, editor);

    const title = await screen.findByRole("textbox", { name: "Rotina" });
    expect(screen.getByRole("heading", { level: 1, name: "Tratar as galinhas" })).toBeInTheDocument();
    expect(
      screen.getByText("As mudanças valem a partir de amanhã. A execução de hoje, se houver, continua como estava."),
    ).toBeInTheDocument();
    expect(screen.getByText("Dias previstos: 18/10/2026, 19/10/2026, 20/10/2026")).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);

    await userEvent.type(title, " e os patos");
    await press("Descer o item 1");
    await press("Salvar");

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/tarefas/rotinas"));
    expect(bodies).toEqual([
      {
        title: "Tratar as galinhas e os patos",
        items: [
          { id: "item-agua", text: "Água" },
          { id: "item-racao", text: "Ração" },
          { id: "item-ovos", text: "Ovos" },
        ],
      },
    ]);
    expect(notify.success).toHaveBeenCalledWith("Alterações salvas.");
  });

  it("asks nothing of the API when nothing changed", async () => {
    serveRoutines([aRoutine({ recurrence: { kind: "weekly", every_days: null, weekdays: [1, 4] } })]);
    const bodies = captureUpdate();
    open(<RoutineEditPage id={ROUTINE_ID} />, editor);
    expect(await screen.findByRole("checkbox", { name: "Quinta-feira" })).toBeChecked();
    await press("Salvar");
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/tarefas/rotinas"));
    expect(bodies).toEqual([]);
  });

  it("does not send back what somebody else changed while the form was open", async () => {
    let routine: Routine = aRoutine();
    server.use(http.get("/routines/{id}", ({ response }) => response(200).json(wire({ data: routine }))));
    const bodies = captureUpdate();
    const { queryClient } = open(<RoutineEditPage id={ROUTINE_ID} />, editor);
    const title = await screen.findByRole("textbox", { name: "Rotina" });

    routine = aRoutine({ start_date: "2026-10-10", items: [], sector: { id: SECTOR_ID, name: "Moega" } });
    await act(() => queryClient.invalidateQueries({ queryKey: tasksKeys.all }));
    await userEvent.type(title, "!");
    await press("Salvar");
    await waitFor(() => expect(bodies).toEqual([{ title: "Tratar as galinhas!" }]));
  });

  it("keeps what was typed on a conflict, and opens the saved data only when asked", async () => {
    let routine: Routine = aRoutine();
    server.use(http.get("/routines/{id}", ({ response }) => response(200).json(wire({ data: routine }))));
    captureUpdate(() => Response.json(errorJson("conflict", "A rotina mudou enquanto você editava."), { status: 409 }));
    open(<RoutineEditPage id={ROUTINE_ID} />, editor);

    await userEvent.type(await screen.findByRole("textbox", { name: "Rotina" }), "!");
    await press("Salvar");
    const alert = (await screen.findByText("A rotina mudou enquanto você editava.")).closest<HTMLElement>("[role=alert]");
    expect(screen.getByRole("textbox", { name: "Rotina" })).toHaveValue("Tratar as galinhas!");
    expect(notify.error).not.toHaveBeenCalled();

    routine = aRoutine({ title: "Tratar os patos" });
    await userEvent.click(within(alert as HTMLElement).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Rotina" })).toHaveValue("Tratar os patos"));
    expect(screen.queryByText("A rotina mudou enquanto você editava.")).not.toBeInTheDocument();
  });

  it("only shows the routine to who can't change it", async () => {
    serveRoutines([
      aRoutine({
        sector: { id: SECTOR_ID, name: "Galinheiro" },
        responsibles: [aResponsible({ name: "João" }), aResponsible({ kind: "employee", id: LUIZ_ID, user_id: null, name: "José", member: false, access: false })],
        recurrence: { kind: "weekly", every_days: null, weekdays: [1, 4] },
      }),
    ]);
    const { container } = open(<RoutineEditPage id={ROUTINE_ID} />, restrictedTo("routine:read"));

    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    for (const text of ["Galinheiro", "Semanal: seg, qui", "01/10/2026", "Ração", "Água", "Ovos"]) {
      expect(screen.getByText(text)).toBeInTheDocument();
    }
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Ações da rotina/ })).not.toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
    await press("Voltar");
    expect(router.push).toHaveBeenCalledWith("/tarefas/rotinas");
  });

  it("says a routine that was removed was not found", async () => {
    server.use(http.get("/routines/{id}", ({ response }) => response(404).json(NOT_FOUND)));
    open(<RoutineEditPage id={ROUTINE_ID} />, editor);
    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para Rotinas" })).toHaveAttribute("href", "/tarefas/rotinas");
  });

  it("is forbidden when the API says so", async () => {
    server.use(http.get("/routines/{id}", ({ response }) => response(403).json(errorJson("forbidden", "Você não tem permissão."))));
    open(<RoutineEditPage id={ROUTINE_ID} />, restrictedTo("task:read"));
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("removes the routine from its page and goes back to the list", async () => {
    serveRoutines([aRoutine()]);
    const removed: string[] = [];
    server.use(
      http.delete("/routines/{id}", ({ params, response }) => {
        removed.push(params.id);
        return response(200).json(wire({ data: aRoutine({ deleted_at: "2026-10-17T15:00:00Z" }) }));
      }),
    );
    open(<RoutineEditPage id={ROUTINE_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Ações da rotina Tratar as galinhas" }));
    expect(screen.getByRole("menuitem", { name: "Ver histórico" })).toHaveAttribute(
      "href",
      `/auditoria/alteracoes?entidade=routine&registro=${ROUTINE_ID}`,
    );
    await userEvent.click(screen.getByRole("menuitem", { name: "Remover rotina" }));
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/tarefas/rotinas"));
    expect(removed).toEqual([ROUTINE_ID]);
    expect(notify.success).toHaveBeenCalledWith("Rotina removida.");
  });
});
