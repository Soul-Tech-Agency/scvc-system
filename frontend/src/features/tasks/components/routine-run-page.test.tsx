import { focusManager } from "@tanstack/react-query";
import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { companyKeys } from "@/lib/account/keys";
import type { components } from "@/lib/api/schema";
import { DRAFT_PREFIX } from "@/lib/drafts";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderInCompany, restrictedTo } from "@/test/render";

import type { RoutineRun } from "../api/routine-runs";
import { JOAO_ID, ME_ID, OBSERVATION_ID, RUN_ID, aRoutineRun, anObservation, anOpenedTask, concludedRun } from "../test/factories";
import { NOT_FOUND, errorJson, pageMeta, wire } from "../test/helpers";
import { RoutineRunPage } from "./routine-run-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const NETWORK = "Sem conexão com o servidor. Confira a internet e tente de novo.";
const MARIA = { user_id: JOAO_ID, name: "Maria", member: true };

type Served = {
  run: RoutineRun;
  bodies: string[][];
  conclude: "answers" | "saves and drops" | "drops";
  reads: boolean;
  observations: components["schemas"]["ObservationData"][];
  asked: string[];
};

function serveRun(run: RoutineRun = aRoutineRun()): Served {
  const served: Served = { run, bodies: [], conclude: "answers", reads: true, observations: [], asked: [] };
  server.use(
    http.get("/observations", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.asked.push(query.toString());
      return response(200).json({ data: served.observations, meta: pageMeta(query, served.observations.length) });
    }),
    http.get("/routine-runs/{id}", ({ response }) =>
      served.reads ? response(200).json(wire({ data: served.run })) : response.untyped(Response.error()),
    ),
    http.post("/routine-runs/{id}/conclude", async ({ request, response }) => {
      if (served.conclude === "drops") return response.untyped(Response.error());
      const { checked_item_ids: ids } = await request.json();
      served.bodies.push(ids);
      if (served.run.status === "done") return response(422).json(errorJson("run_concluded", "Esta rotina já foi concluída."));
      served.run = concludedRun(served.run, ids, { late: served.run.not_done });
      return served.conclude === "answers"
        ? response(200).json(wire({ data: served.run }))
        : response.untyped(Response.error());
    }),
  );
  return served;
}

function open({ membership = restrictedTo(), userId = ME_ID } = {}) {
  return renderInCompany(<RoutineRunPage id={RUN_ID} />, { membership, userId });
}

const mark = async (...names: string[]) => {
  for (const name of names) await userEvent.click(await screen.findByRole("checkbox", { name }));
};

async function askToConclude() {
  await userEvent.click(await screen.findByRole("button", { name: "Concluir rotina" }));
  return screen.findByRole("alertdialog", { name: "Concluir a rotina Tratar as galinhas?" });
}

const confirm = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "Concluir rotina" }));

const rows = (list: HTMLElement) =>
  within(list)
    .getAllByRole("listitem")
    .map((row) => row.textContent);

const keptMarks = () => Object.keys(window.sessionStorage).filter((key) => key.startsWith(DRAFT_PREFIX));

function comeBackToTheTab() {
  act(() => {
    focusManager.setFocused(false);
    focusManager.setFocused(true);
  });
}

beforeEach(() => {
  vi.spyOn(notify, "success");
  vi.spyOn(notify, "error");
});

afterEach(() => {
  focusManager.setFocused(undefined);
  vi.useRealTimers();
  vi.restoreAllMocks();
});

describe("RoutineRunPage, to conclude", () => {
  it("marks two of three items, says what is missing and concludes (AC-25)", async () => {
    const served = serveRun();
    const { container } = open();

    expect(await screen.findByRole("heading", { level: 1, name: "Tratar as galinhas" })).toBeInTheDocument();
    expect(screen.getByText("Sábado, 17/10/2026 · Silos e Armazenagem")).toBeInTheDocument();
    expect(screen.getByText("Pendente")).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Hoje" })[0]).toHaveAttribute("href", "/tarefas/hoje");
    expect(screen.getByRole("group", { name: "Marque o que você fez" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("0 de 3 marcados");
    await mark("Ração", "Água");
    expect(screen.getByRole("status")).toHaveTextContent("2 de 3 marcados");
    expect(await seriousAxeViolations(container)).toEqual([]);

    const dialog = await askToConclude();
    expect(dialog).toHaveAccessibleDescription("1 item ficou sem marcar. Depois de concluída, a rotina não muda.");
    expect(rows(within(dialog).getByRole("list", { name: "Itens sem marcar" }))).toEqual(["Ovos"]);
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await confirm(dialog);

    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Rotina concluída."));
    expect(served.bodies).toEqual([["item-racao", "item-agua"]]);
    expect(await screen.findByText("Feita")).toBeInTheDocument();
    expect(screen.getByText("Concluída por João em 17/10/2026 às 08:12.")).toBeInTheDocument();
    expect(rows(screen.getByRole("list", { name: "Itens" }))).toEqual(["RaçãoMarcado", "ÁguaMarcado", "OvosNão marcado"]);
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Concluir rotina" })).not.toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
  });

  it("says when nothing is missing, and marks with the keyboard", async () => {
    serveRun(aRoutineRun({ items: [{ item_id: "item-racao", text: "Ração", checked: false }] }));
    open();
    (await screen.findByRole("checkbox", { name: "Ração" })).focus();
    await userEvent.keyboard(" ");
    expect(screen.getByRole("status")).toHaveTextContent("1 de 1 marcado");
    const dialog = await askToConclude();
    expect(dialog).toHaveAccessibleDescription("Todos os itens foram marcados. Depois de concluída, a rotina não muda.");
    expect(within(dialog).queryByRole("list")).not.toBeInTheDocument();
  });

  it("concludes a routine that has no items", async () => {
    const served = serveRun(aRoutineRun({ items: [] }));
    open();
    expect(await screen.findByText("Esta rotina não tem itens. Conclua quando terminar.")).toBeInTheDocument();
    const dialog = await askToConclude();
    expect(dialog).toHaveAccessibleDescription("Depois de concluída, a rotina não muda.");
    await confirm(dialog);
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Rotina concluída."));
    expect(served.bodies).toEqual([[]]);
    expect(screen.getByText("Esta rotina não tem itens.")).toBeInTheDocument();
  });

  it("still concludes the run of a past day, and shows it late (AC-27)", async () => {
    serveRun(aRoutineRun({ day: "2026-10-16", not_done: true }));
    open({ membership: restrictedTo("routine:read", "routine:update") });
    expect(await screen.findByText("Não feita")).toBeInTheDocument();
    expect(screen.getByText("Esta rotina era de 16/10/2026. Você ainda pode concluir.")).toBeInTheDocument();
    await confirm(await askToConclude());
    expect(await screen.findByText("Feita em 17/10/2026 (atrasada)")).toBeInTheDocument();
    expect(screen.queryByText(/Você ainda pode concluir/)).not.toBeInTheDocument();
  });
});

describe("RoutineRunPage never loses what was marked", () => {
  it("keeps the marks when the person leaves and comes back, for that person only", async () => {
    serveRun();
    const first = open();
    await mark("Ração", "Ovos");
    first.unmount();

    const other = open({ userId: JOAO_ID });
    expect(await screen.findByRole("checkbox", { name: "Ração" })).not.toBeChecked();
    other.unmount();

    open();
    expect(await screen.findByRole("checkbox", { name: "Ração" })).toBeChecked();
    expect(screen.getByRole("checkbox", { name: "Água" })).not.toBeChecked();
    expect(screen.getByRole("status")).toHaveTextContent("2 de 3 marcados");
    await mark("Ração", "Ovos");
    expect(keptMarks()).toEqual([]);
  });

  it("keeps the question and the marks without signal, and concludes on the next tap", async () => {
    const served = serveRun();
    open();
    await mark("Ração");
    const dialog = await askToConclude();
    Object.assign(served, { conclude: "drops", reads: false });
    await confirm(dialog);
    await waitFor(() => expect(notify.error).toHaveBeenCalledWith(NETWORK));
    expect(dialog).toBeInTheDocument();

    Object.assign(served, { conclude: "answers", reads: true });
    await confirm(dialog);
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Rotina concluída."));
    expect(served.bodies).toEqual([["item-racao"]]);
  });

  it("finds the conclusion whose answer was lost", async () => {
    const served = serveRun();
    open();
    await mark("Ração");
    served.conclude = "saves and drops";
    await confirm(await askToConclude());
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Rotina concluída."));
    expect(notify.error).not.toHaveBeenCalled();
    expect(served.bodies).toHaveLength(1);
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("does not refuse a conclusion sent twice, and shows what the first one did not take", async () => {
    const served = serveRun();
    open();
    await mark("Ração");
    Object.assign(served, { conclude: "saves and drops", reads: false });
    const dialog = await askToConclude();
    await confirm(dialog);
    await waitFor(() => expect(notify.error).toHaveBeenCalledWith(NETWORK));
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await mark("Ovos");

    Object.assign(served, { conclude: "answers", reads: true });
    await confirm(await askToConclude());
    const lost = await screen.findByRole("alert");
    expect(lost).toHaveTextContent("Você marcou e não ficou registrado:");
    expect(rows(within(lost).getByRole("list"))).toEqual(["Ovos"]);
    expect(served.bodies).toEqual([["item-racao"], ["item-racao", "item-ovos"]]);
    expect(notify.error).toHaveBeenCalledTimes(1);
    expect(notify.success).not.toHaveBeenCalled();
  });

  it("shows what was marked when somebody else concluded first, until the person has read it", async () => {
    const served = serveRun();
    const { unmount } = open();
    await mark("Ração", "Água");
    const dialog = await askToConclude();
    served.run = concludedRun(served.run, ["item-racao"], { concluded_by: MARIA });
    await confirm(dialog);

    expect(rows(within(await screen.findByRole("alert")).getByRole("list"))).toEqual(["Água"]);
    expect(screen.getByText("Concluída por Maria em 17/10/2026 às 08:12.")).toBeInTheDocument();
    expect(notify.success).not.toHaveBeenCalled();
    expect(notify.error).not.toHaveBeenCalled();
    unmount();

    const again = open();
    expect(await screen.findByRole("alert")).toHaveTextContent("Água");
    expect(await seriousAxeViolations(again.container)).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Entendi" }));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1 })).toHaveFocus();
    expect(keptMarks()).toEqual([]);
  });

  it("takes what was not recorded to an observation already written, for who may record one", async () => {
    const concludedByAnother = async (run: RoutineRun, ...permissions: string[]) => {
      const served = serveRun(run);
      const view = open({ membership: restrictedTo(...permissions) });
      await mark("Ovos", "Água");
      const dialog = await askToConclude();
      served.run = concludedRun(served.run, [], { concluded_by: MARIA });
      await confirm(dialog);
      expect(await screen.findByRole("alert")).toHaveTextContent("Você marcou e não ficou registrado:");
      return view;
    };
    const link = () => screen.queryByRole("link", { name: "Registrar em uma observação" });

    const responsible = await concludedByAnother(aRoutineRun());
    expect(link()).toHaveAttribute(
      "href",
      `/tarefas/observacoes/nova?execucao=${RUN_ID}&fiz=item-agua,item-ovos&etapa=1`,
    );
    responsible.unmount();
    window.sessionStorage.clear();

    await concludedByAnother(aRoutineRun({ caller_is_responsible: false }), "routine:read", "routine:update");
    expect(link()).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Entendi" })).toBeInTheDocument();
  });

  it("closes the question by itself when a new reading brings the run concluded", async () => {
    const served = serveRun();
    open();
    await mark("Água");
    await askToConclude();
    served.run = concludedRun(served.run, [], { concluded_by: MARIA });
    comeBackToTheTab();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(screen.getByRole("alert")).toHaveTextContent("Água");
    expect(served.bodies).toEqual([]);
  });
});

describe("RoutineRunPage, its observations", () => {
  const TITLE = "Observações desta rotina";
  const recordLink = () => screen.queryByRole("link", { name: "Registrar observação" });

  it("shows to its responsible the ones made on it, and takes him to record another", async () => {
    const served = serveRun();
    const previews: string[] = [];
    vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:foto");
    vi.spyOn(URL, "revokeObjectURL").mockReturnValue(undefined);
    server.use(
      http.get("/observations/{id}/attachments/{attachment_id}/preview", ({ params, response }) => {
        previews.push(params.attachment_id);
        return response.untyped(new HttpResponse("jpeg", { headers: { "Content-Type": "image/jpeg" } }));
      }),
    );
    const photo = { id: "a1", kind: "photo" as const, content_type: "image/jpeg", size_bytes: 1, uploaded_at: "2026-10-17T11:32:00Z", uploaded_by: MARIA, removed_at: null, removed_by: null };
    served.observations = [
      anObservation({
        text: "Cerca aberta",
        situation: "severe",
        author: MARIA,
        opened_task: anOpenedTask({ number: 13 }),
        attachments: [photo, { ...photo, id: "a2", removed_at: "2026-10-17T12:00:00Z", removed_by: MARIA }],
      }),
    ];
    const { container } = open();
    const section = within(await screen.findByRole("region", { name: TITLE }));

    expect(await section.findByText("Cerca aberta")).toBeInTheDocument();
    expect(served.asked).toEqual([`routine_run_id=${RUN_ID}&per_page=100`]);
    for (const text of ["Maria", "17/10/2026 às 08:32", "Grave", "Moega · telhado", "Fotos e vídeos (1)", "Abriu a tarefa nº 13"]) {
      expect(section.getByText(text)).toBeInTheDocument();
    }
    expect(section.queryByRole("link", { name: "Abriu a tarefa nº 13" })).not.toBeInTheDocument();
    expect(section.getByRole("link", { name: "Ver a observação de 17/10/2026" })).toHaveAttribute(
      "href",
      `/tarefas/observacoes/${OBSERVATION_ID}`,
    );
    expect(recordLink()).toHaveAttribute("href", `/tarefas/observacoes/nova?execucao=${RUN_ID}`);
    await waitFor(() => expect(container.querySelectorAll('img[src="blob:foto"]')).toHaveLength(1));
    expect(previews).toEqual(["a1"]);
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("follows the permissions on somebody else's run, and asks for nothing without them", async () => {
    const served = serveRun(aRoutineRun({ caller_is_responsible: false }));
    const reader = open({ membership: restrictedTo("routine:read") });
    await screen.findByRole("heading", { level: 2, name: "Itens" });
    expect(screen.queryByRole("region", { name: TITLE })).not.toBeInTheDocument();
    reader.unmount();

    const recorder = open({ membership: restrictedTo("routine:read", "observation:create") });
    await screen.findByRole("region", { name: TITLE });
    expect(recordLink()).toBeInTheDocument();
    expect(served.asked).toEqual([]);
    recorder.unmount();

    open({ membership: restrictedTo("routine:read", "observation:read") });
    expect(await screen.findByText("Nenhuma ainda.")).toBeInTheDocument();
    expect(recordLink()).not.toBeInTheDocument();
  });

  it("offers to read them again without hiding the run", async () => {
    serveRun();
    server.use(http.get("/observations", ({ response }) => response(500).json(errorJson("internal", "Erro interno. Tente novamente."))));
    open();
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("checkbox", { name: "Ração" })).toBeInTheDocument();
    serveRun();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByText("Nenhuma ainda.")).toBeInTheDocument();
  });
});

describe("RoutineRunPage, refusals and permissions", () => {
  it("shows a refusal inside the question while the run is still open", async () => {
    serveRun();
    server.use(
      http.post("/routine-runs/{id}/conclude", ({ response }) =>
        response(409).json(errorJson("conflict", "O registro foi alterado por outra pessoa. Atualize e tente de novo.")),
      ),
    );
    open();
    const dialog = await askToConclude();
    await confirm(dialog);
    expect(await within(dialog).findByRole("alert")).toHaveTextContent("O registro foi alterado por outra pessoa.");
  });

  it("reads the permissions again when the person may no longer conclude", async () => {
    serveRun();
    const { queryClient } = open();
    const invalidate = vi.spyOn(queryClient, "invalidateQueries");
    const dialog = await askToConclude();
    const refusal = errorJson("forbidden", "Você não tem permissão para esta ação.");
    server.use(
      http.get("/routine-runs/{id}", ({ response }) => response(403).json(refusal)),
      http.post("/routine-runs/{id}/conclude", ({ response }) => response(403).json(refusal)),
    );
    await confirm(dialog);
    await waitFor(() => expect(notify.error).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
    expect(invalidate).toHaveBeenCalledWith({ queryKey: companyKeys.all });
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("only shows the items to whoever reads the routines", async () => {
    serveRun(aRoutineRun({ caller_is_responsible: false }));
    open({ membership: restrictedTo("routine:read") });
    expect(await screen.findByRole("heading", { level: 2, name: "Itens" })).toBeInTheDocument();
    expect(rows(screen.getByRole("list", { name: "Itens" }))).toEqual(["Ração", "Água", "Ovos"]);
    expect(screen.queryByRole("checkbox")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Concluir rotina" })).not.toBeInTheDocument();
    expect(document.querySelector("[data-bottom-actions]")).not.toBeInTheDocument();
  });

  it("lets routine:update conclude somebody else's run", async () => {
    serveRun(aRoutineRun({ caller_is_responsible: false }));
    open({ membership: restrictedTo("routine:read", "routine:update") });
    expect(await screen.findByRole("button", { name: "Concluir rotina" })).toBeInTheDocument();
    expect(document.querySelector("[data-bottom-actions]")).toBeInTheDocument();
  });

  it("explains a run the person can't open or that doesn't exist", async () => {
    server.use(http.get("/routine-runs/{id}", ({ response }) => response(403).json(errorJson("forbidden", "Sem permissão."))));
    const { unmount } = open();
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    unmount();

    server.use(http.get("/routine-runs/{id}", ({ response }) => response(404).json(NOT_FOUND)));
    const missing = open();
    expect(await screen.findByRole("link", { name: "Voltar para Hoje" })).toHaveAttribute("href", "/tarefas/hoje");
    missing.unmount();

    open({ membership: restrictedTo("routine:read") });
    expect(await screen.findByRole("link", { name: "Voltar para Execuções" })).toHaveAttribute("href", "/tarefas/execucoes");
  });

  it.each([
    ["his own run of today", {}, "Hoje", "/tarefas/hoje"],
    ["his own run of another day", { day: "2026-10-16", not_done: true }, "Execuções", "/tarefas/execucoes"],
    ["somebody else's run", { caller_is_responsible: false }, "Execuções", "/tarefas/execucoes"],
  ])("takes who reads the routines back to where %s is", async (_, overrides, list, href) => {
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-17T15:00:00Z"));
    serveRun(aRoutineRun(overrides));
    open({ membership: restrictedTo("routine:read") });
    await screen.findByRole("heading", { level: 1, name: "Tratar as galinhas" });
    expect(screen.getAllByRole("link", { name: list })[0]).toHaveAttribute("href", href);
    expect(screen.queryByRole("link", { name: list === "Hoje" ? "Execuções" : "Hoje" })).not.toBeInTheDocument();
  });

  it("offers to try again when the run can't be read", async () => {
    const served = serveRun();
    served.reads = false;
    open();
    const retry = await screen.findByRole("button", { name: "Tentar de novo" });
    served.reads = true;
    await userEvent.click(retry);
    expect(await screen.findByRole("heading", { level: 1, name: "Tratar as galinhas" })).toBeInTheDocument();
  });
});
