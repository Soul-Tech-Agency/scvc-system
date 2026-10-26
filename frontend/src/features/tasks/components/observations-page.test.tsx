import { configure, screen, waitFor } from "@testing-library/react";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import type { ReactElement } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { TASK_ID, aSector, anArea, anObservation } from "../test/factories";
import { errorJson, lastQuery, pageMeta, serveAreas, serveMe, serveMemberNames, serveSectors, type Served } from "../test/helpers";
import { ObservationsPage, observationLinkLabel, situationParam } from "./observations-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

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
  opened_task: { id: TASK_ID, number: 13, title: "Consertar o telhado", status: "to_do", situation: null, deadline: null, responsibles: [] },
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
    expect(observationLinkLabel(finding)).toBe("Observação de 17/10/2026, Média, Moega");
  });
});

describe("ObservationsPage", () => {
  it("lists the last 7 days, newest first, 20 per page", async () => {
    const served = serveObservations([finding]);
    renderPage(<ObservationsPage />);
    expect(await screen.findByRole("link", { name: "Observação de 17/10/2026, Média, Moega" })).toBeInTheDocument();
    const query = lastQuery(served);
    expect(query.get("per_page")).toBe("20");
    expect(query.get("from")).not.toBeNull();
    expect(query.get("to")).not.toBeNull();
    expect(screen.getAllByText("Moega · telhado").length).toBeGreaterThan(0);
    expect(screen.getAllByRole("link", { name: "nº 13" })[0]).toHaveAttribute("href", `/tarefas/${TASK_ID}`);
    expect(screen.getByText("1 observação")).toBeInTheDocument();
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

  it("opens a task's history with no period and its chip", async () => {
    const served = serveObservations([finding]);
    renderPage(<ObservationsPage />, { searchParams: `?tarefa=${TASK_ID}` });
    expect(await screen.findByText("Só desta tarefa")).toBeInTheDocument();
    await waitFor(() => expect(served.queries.length).toBeGreaterThan(0));
    const query = lastQuery(served);
    expect(query.get("task_id")).toBe(TASK_ID);
    expect(query.get("from")).toBeNull();
  });

  it("shows the task number as text to who can't read tasks", async () => {
    serveObservations([finding]);
    renderPage(<ObservationsPage />, { membership: restrictedTo("observation:read") });
    expect((await screen.findAllByText("nº 13"))[0]?.closest("a")).toBeNull();
  });

  it("shows the empty state with Fazer a vistoria", async () => {
    serveObservations([]);
    renderPage(<ObservationsPage />);
    expect(await screen.findByText("Nenhuma observação registrada")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Fazer a vistoria" })).toBeInTheDocument();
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
