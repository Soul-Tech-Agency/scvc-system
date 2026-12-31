import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import type { ReactElement } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";
import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { ANA, TASK_ID, aSector, anArea, anAttachment, anObservation, asObservation, anOpenedTask } from "../test/factories";
import { errorJson, lastQuery, pageMeta, serveAreas, serveMe, serveMemberNames, serveSectors, type Served } from "../test/helpers";
import { ObservationsPage, observationLinkLabel, situationParam } from "./observations-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const CALENDAR_DATE = /^\d{4}-\d{2}-\d{2}$/;

type ObservationData = components["schemas"]["ObservationData"];

function renderPage(ui: ReactElement, { membership, searchParams = "" }: { membership?: ActiveCompany["membership"]; searchParams?: string } = {}) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} hasMemory>
      {ui}
    </NuqsTestingAdapter>,
    membership ? { membership } : {},
  );
}

function serveObservations(rows: ObservationData[]): Served {
  const served: Served = { queries: [] };
  server.use(
    http.get("/observations", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      served.queries.push(query);
      return response(200).json({ data: rows, meta: pageMeta(query, rows.length) });
    }),
  );
  return served;
}

const finding = anObservation({
  opened_task: anOpenedTask({ id: TASK_ID, number: 13, title: "Consertar o telhado", status: "to_do", situation: null, deadline: null, responsibles: [] }),
});

beforeEach(() => {
  resetNavigation();
  serveMe();
  serveMemberNames();
  serveAreas([anArea()]);
  serveSectors([aSector()]);
});

describe("observations list helpers", () => {
  it("sends the three findings for Com problema", () => {
    expect(situationParam("problem")).toEqual(["minor", "moderate", "severe"]);
    expect(situationParam("ok")).toEqual(["ok"]);
    expect(observationLinkLabel(asObservation(finding))).toBe("Observação de 17/10/2026, Média, Moega");
  });
});

describe("ObservationsPage", () => {
  it("lists the last 7 days, newest first, 20 per page", async () => {
    const served = serveObservations([finding]);
    renderPage(<ObservationsPage />);
    expect(await screen.findByRole("link", { name: "Observação de 17/10/2026, Média, Moega" })).toBeInTheDocument();
    const query = lastQuery(served);
    expect(query.get("per_page")).toBe("20");
    expect(query.get("from")).toMatch(CALENDAR_DATE);
    expect(query.get("to")).toMatch(CALENDAR_DATE);
    expect(screen.getAllByText("Moega · telhado").length).toBeGreaterThan(0);
    expect(screen.getAllByRole("link", { name: "nº 13" })[0]).toHaveAttribute("href", `/tarefas/${TASK_ID}`);
    expect(screen.getByText("1 observação")).toBeInTheDocument();
  });

  it.each(["hoje", "ontem", "7d", "30d", "mes", "mes-passado"])("sends plain dates for the period %s", async (preset) => {
    const served = serveObservations([finding]);
    renderPage(<ObservationsPage />, { searchParams: `?periodo=${preset}` });
    await screen.findAllByText("Moega · telhado");
    expect(lastQuery(served).get("from")).toMatch(CALENDAR_DATE);
    expect(lastQuery(served).get("to")).toMatch(CALENDAR_DATE);
  });

  it("sends the chosen dates for Personalizado and none for Todo o período", async () => {
    const served = serveObservations([finding]);
    const custom = renderPage(<ObservationsPage />, { searchParams: "?periodo=personalizado&de=2026-10-01&ate=2026-10-17" });
    await screen.findAllByText("Moega · telhado");
    expect(lastQuery(served).get("from")).toBe("2026-10-01");
    expect(lastQuery(served).get("to")).toBe("2026-10-17");
    custom.unmount();

    renderPage(<ObservationsPage />, { searchParams: "?periodo=todos" });
    await screen.findAllByText("Moega · telhado");
    expect(lastQuery(served).has("from")).toBe(false);
    expect(lastQuery(served).has("to")).toBe(false);
  });

  it("turns the URL filters into API parameters", async () => {
    const served = serveObservations([finding]);
    renderPage(<ObservationsPage />, { searchParams: "?situacao=problem&autor=u1&tipo=task&area=a1" });
    await screen.findAllByText("Moega · telhado");
    const query = lastQuery(served);
    expect(query.getAll("situation")).toEqual(["minor", "moderate", "severe"]);
    expect(query.get("author_id")).toBe("u1");
    expect(query.get("record_of")).toBe("task");
    expect(query.get("area_id")).toBe("a1");
  });

  it("finds the ones made on a routine", async () => {
    setViewportWidth(1280);
    const served = serveObservations([finding]);
    renderPage(<ObservationsPage />, { searchParams: "?tipo=routine_run" });
    expect(await screen.findByRole("combobox", { name: "Registrada em: Rotina" })).toBeInTheDocument();
    await waitFor(() => expect(lastQuery(served).get("record_of")).toBe("routine_run"));
  });

  it("keeps Período, Situação, Registrada em and Quem registrou in the bar and Área and Setor in Mais filtros", async () => {
    setViewportWidth(1280);
    serveObservations([finding]);
    renderPage(<ObservationsPage />);
    await screen.findByRole("link", { name: "Observação de 17/10/2026, Média, Moega" });

    expect(screen.getByRole("button", { name: /Período: Últimos 7 dias/ })).toBeInTheDocument();
    for (const name of ["Situação: Todas", "Registrada em: Todas", "Quem registrou: Todos"]) {
      expect(screen.getByRole("combobox", { name })).toBeInTheDocument();
    }
    expect(screen.queryByRole("combobox", { name: /^Área/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: /^Mais filtros/ }));
    expect(await screen.findByRole("combobox", { name: /^Área/ })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: /^Setor/ })).toBeInTheDocument();
  });

  it("does not apply the period on a phone before Aplicar: closing the sheet leaves the list as it was", async () => {
    setViewportWidth(360);
    const served = serveObservations([finding]);
    renderPage(<ObservationsPage />);
    await screen.findAllByText("Moega · telhado");
    const before = served.queries.length;
    const from = lastQuery(served).get("from");

    await userEvent.click(screen.getByRole("button", { name: "Filtros" }));
    const sheet = await screen.findByRole("dialog", { name: "Filtros" });
    await userEvent.click(within(sheet).getByRole("button", { name: /Período: Últimos 7 dias/ }));
    await userEvent.click(await screen.findByRole("radio", { name: "Hoje" }));
    await userEvent.keyboard("{Escape}");

    await waitFor(() => expect(screen.queryByRole("dialog", { name: "Filtros" })).not.toBeInTheDocument());
    expect(served.queries.length).toBe(before);
    expect(lastQuery(served).get("from")).toBe(from);
    expect(screen.getByRole("button", { name: "Filtros" })).toBeInTheDocument();
  });

  it("shows the area chip as loading, then não encontrado for an id that does not exist, never the id", async () => {
    serveObservations([finding]);
    renderPage(<ObservationsPage />, { searchParams: "?area=gone-id" });
    expect(await screen.findByRole("button", { name: "Área: não encontrado (remover filtro)" })).toBeInTheDocument();
    expect(screen.queryByText(/gone-id/)).not.toBeInTheDocument();
  });

  it("opens a task's history with no period and its chip", async () => {
    const served = serveObservations([finding]);
    renderPage(<ObservationsPage />, { searchParams: `?tarefa=${TASK_ID}` });
    expect(await screen.findByText("Só desta tarefa")).toBeInTheDocument();
    await waitFor(() => expect(served.queries.length).toBeGreaterThan(0));
    const query = lastQuery(served);
    expect(query.get("task_id")).toBe(TASK_ID);
    expect(query.get("from")).toBeNull();
  });

  it("counts the photos and videos that were not removed, on a computer and on a phone", async () => {
    const files = [
      anAttachment(),
      anAttachment({ id: "attachment-2", kind: "video" }),
      anAttachment({ id: "attachment-3", removed_at: "2026-10-17T12:00:00Z", removed_by: ANA }),
    ];
    serveObservations([
      anObservation({ attachments: files }),
      anObservation({ id: "o2", text: "Porteira aberta", attachments: files.slice(0, 1) }),
      anObservation({ id: "o3", text: "Tudo limpo" }),
    ]);
    const counts = () => screen.getAllByText(/^fotos? ou vídeos?$/).map((each) => each.parentElement?.textContent);
    setViewportWidth(1280);
    const table = renderPage(<ObservationsPage />);
    expect(await screen.findByRole("columnheader", { name: "Fotos" })).toBeInTheDocument();
    await waitFor(() => expect(counts()).toEqual(["2 fotos ou vídeos", "1 foto ou vídeo"]));
    table.unmount();

    setViewportWidth(360);
    renderPage(<ObservationsPage />);
    await waitFor(() => expect(counts()).toEqual(["2 fotos ou vídeos", "1 foto ou vídeo"]));
    expect(screen.queryByRole("table")).not.toBeInTheDocument();
  });

  it("shows the task number as text to who can't read tasks", async () => {
    serveObservations([finding]);
    renderPage(<ObservationsPage />, { membership: restrictedTo("observation:read") });
    expect((await screen.findAllByText("nº 13"))[0]?.closest("a")).toBeNull();
  });

  it("links the task for a responsible without task:read, from caller_is_responsible alone", async () => {
    serveObservations([anObservation({ opened_task: anOpenedTask({ number: 13, caller_is_responsible: true }) })]);
    renderPage(<ObservationsPage />, { membership: restrictedTo("observation:read") });
    expect((await screen.findAllByText("nº 13"))[0]?.closest("a")).toHaveAttribute("href", `/tarefas/${TASK_ID}`);
  });

  it("shows the empty state with Fazer a vistoria", async () => {
    serveObservations([]);
    renderPage(<ObservationsPage />);
    expect(await screen.findByText("Nenhuma observação registrada")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Fazer a vistoria" })).toHaveAttribute("href", "/tarefas/vistoria");
  });

  it("shows the filtered empty state", async () => {
    serveObservations([]);
    renderPage(<ObservationsPage />, { searchParams: "?situacao=severe" });
    expect(await screen.findByText("Nada encontrado")).toBeInTheDocument();
    expect(screen.getAllByRole("button", { name: "Limpar filtros" }).length).toBeGreaterThan(0);
  });

  it("shows the API's error with a retry", async () => {
    server.use(http.get("/observations", ({ response }) => response(500).json(errorJson("internal", "Erro interno. Tente novamente."))));
    renderPage(<ObservationsPage />);
    expect(await screen.findByRole("button", { name: /tentar de novo/i })).toBeInTheDocument();
  });

  it("is forbidden without observation:read", async () => {
    renderPage(<ObservationsPage />, { membership: restrictedTo("observation:create") });
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("has no serious accessibility violations", async () => {
    serveObservations([finding]);
    const { container } = renderPage(<ObservationsPage />);
    await screen.findAllByText("Moega · telhado");
    expect(await seriousAxeViolations(container)).toEqual([]);
  });
});
