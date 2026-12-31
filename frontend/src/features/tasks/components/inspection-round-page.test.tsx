import { focusManager, onlineManager, type QueryClient } from "@tanstack/react-query";
import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { FreshPage } from "@/components/shared/fresh-page";
import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { components } from "@/lib/api/schema";
import { seriousAxeViolations } from "@/test/axe";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";
import { createTestQueryClient, renderInCompany, restrictedTo } from "@/test/render";
import { failTheReread } from "@/test/reread";
import { gate } from "@/test/uploads";

import type { Sector } from "../api/areas";
import { dailyReportKeys, sectorKeys } from "../api/keys";
import { ANA, AREA_ID, JOAO, PEDRO, aSector } from "../test/factories";
import { errorJson, pageMeta, serveSectors, wire } from "../test/helpers";
import { InspectionRoundPage } from "./inspection-round-page";

const visit = vi.hoisted(() => ({ id: "" }));
vi.mock("next/navigation", async () => {
  const { nextNavigationMock } = await import("@/test/navigation");
  return {
    ...nextNavigationMock,
    useRouter: () => ({ ...nextNavigationMock.useRouter(), bfcacheId: visit.id }),
  };
});

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type ReportData = components["schemas"]["DailyReportData"];

const TODAY = "2026-10-17";
const TOMORROW = "2026-10-18";
const UNREAD = "Não foi possível ver o que já foi visitado hoje.";
const UNSEEN = "Você não vê o que já foi registrado hoje. Registre em cada setor por onde passar.";
const ALL_VISITED = "Todos os setores que pedem visita hoje já foram visitados.";

const SHED = { id: AREA_ID, name: "Barracão" };
const YARD = { id: "yard", name: "Sede" };
const COOP = aSector({
  id: "coop",
  name: "Galinheiro",
  area: SHED,
  caretakers: [JOAO, PEDRO],
  what_to_look_at: "Comedouros e água",
});
const SHOP = aSector({
  id: "shop",
  name: "Oficina",
  area: SHED,
  caretakers: [PEDRO],
  frequency_days: 7,
  what_to_look_at: null,
});
const GARAGE = aSector({ id: "garage", name: "Garagem", area: YARD, caretakers: [], what_to_look_at: null });
const GARDEN = aSector({ id: "garden", name: "Horta", area: YARD, frequency_days: 15, what_to_look_at: null });
const EVERY = [COOP, SHOP, GARAGE, GARDEN];

const toVisit = ({ id, name, area }: Sector, last: string | null = null): ReportData["not_visited"][number] => ({
  area,
  sector: { id, name },
  last_observed_on: last,
});

const seen = ({ id, name, area }: Sector, observations = 1, score = 5): ReportData["areas"][number] => ({
  ...area,
  sectors: [
    {
      id,
      name,
      score,
      points: Array.from({ length: observations }, (_, index) => ({
        point: `ponto ${index}`,
        observations: [
          {
            id: `${id}-${index}`,
            situation: "ok",
            text: "Tudo em ordem",
            author: ANA,
            created_at: "2026-10-17T11:32:00Z",
            attachments: [],
            opened_task: null,
            record_of: { kind: "inspection", id: null, task_number: null, routine_title: null },
          },
        ],
      })),
    },
  ],
});

const aReport = (report: Partial<ReportData> = {}): ReportData => ({
  date: TODAY,
  inspected_by: [],
  areas: [],
  not_visited: [],
  routines: [],
  ...report,
});

const HALFWAY = { areas: [seen(GARAGE, 2, 3.5)], not_visited: [toVisit(COOP, "2026-10-14"), toVisit(SHOP)] };

function serveReport(report: Partial<ReportData> = {}, held?: { wait: Promise<void> }): string[] {
  const days: string[] = [];
  server.use(
    http.get("/daily-reports/{date}", async ({ params, response }) => {
      days.push(params.date);
      await held?.wait;
      return response(200).json({ data: aReport(report) });
    }),
  );
  return days;
}

function refuseReport(status: number) {
  server.use(
    http.get("/daily-reports/{date}", ({ response }) =>
      response.untyped(HttpResponse.json(errorJson("refused", "Erro no servidor."), { status })),
    ),
  );
}

function open({
  url = "",
  membership,
  queryClient,
}: { url?: string; membership?: ActiveCompany["membership"]; queryClient?: QueryClient } = {}) {
  const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
  const view = renderInCompany(
    <NuqsTestingAdapter searchParams={url} hasMemory onUrlUpdate={onUrlUpdate}>
      <InspectionRoundPage />
    </NuqsTestingAdapter>,
    { ...(membership ? { membership } : {}), ...(queryClient ? { queryClient } : {}) },
  );
  return { ...view, address: () => onUrlUpdate.mock.calls.at(-1)?.[0].queryString };
}

const title = (name: string) => screen.findByRole("heading", { level: 3, name });
const card = (name: string) => screen.getByRole("heading", { level: 3, name }).closest("li") as HTMLElement;
const headings = (level: number) => screen.queryAllByRole("heading", { level }).map((heading) => heading.textContent);

function comeBackToTheTab() {
  act(() => {
    focusManager.setFocused(false);
    focusManager.setFocused(true);
  });
}

beforeEach(() => {
  visit.id = "_b_1_";
  resetNavigation();
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-10-17T15:00:00Z"));
});

afterEach(() => {
  onlineManager.setOnline(true);
  focusManager.setFocused(undefined);
  vi.useRealTimers();
});

describe("InspectionRoundPage", () => {
  it("shows first where the person still has to go today, by area (AC-16)", async () => {
    serveSectors(EVERY);
    const days = serveReport(HALFWAY);
    const { container } = open();
    expect(screen.getByRole("heading", { level: 1, name: "Vistoria de hoje" })).toBeInTheDocument();
    expect(screen.getByText("Sábado, 17/10/2026")).toBeInTheDocument();
    expect(screen.getByText("Carregando…")).toBeInTheDocument();

    expect(await screen.findByText("Faltam 2 setores · 1 visitado")).toBeInTheDocument();
    expect(days).toEqual([TODAY]);
    const tab = screen.getByRole("tab", { name: "Faltam, 2" });
    expect(tab).toHaveTextContent("Faltam (2)");
    expect(tab).toHaveAttribute("aria-selected", "true");
    expect(headings(2)).toEqual(["Barracão"]);
    expect(headings(3)).toEqual(["Galinheiro", "Oficina"]);
    expect(card("Galinheiro")).toHaveTextContent(
      `GalinheiroFalta visitar${JOAO.name}, ${PEDRO.name} · todo diaÚltima visita 14/10/2026O que olharRegistrar observação`,
    );
    expect(card("Oficina")).toHaveTextContent(
      `OficinaFalta visitar${PEDRO.name} · a cada 7 diasNunca visitadoRegistrar observação`,
    );
    expect(within(card("Oficina")).getByRole("link", { name: "Registrar observação em Oficina" })).toHaveAttribute(
      "href",
      "/tarefas/observacoes/nova?setor=shop",
    );
    expect(screen.getByRole("link", { name: "Ver o relatório do dia" })).toHaveAttribute("href", "/tarefas/relatorio");
    expect(screen.queryByText(ALL_VISITED)).not.toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("shows every sector with its state in Todos, and comes back there from the form (AC-15, AC-16)", async () => {
    serveSectors(EVERY);
    serveReport(HALFWAY);
    const { container, address } = open();
    await userEvent.click(await screen.findByRole("tab", { name: "Todos, 4" }));

    await waitFor(() => expect(headings(3)).toEqual(["Galinheiro", "Oficina", "Garagem", "Horta"]));
    expect(headings(2)).toEqual(["Barracão", "Sede"]);
    expect(address()).toBe("?ver=todos");
    expect(card("Garagem")).toHaveTextContent(
      "GaragemVisitado hojeSem responsável · todo dia2 observações · Nota 3,5 de 5Registrar outra observação",
    );
    expect(card("Horta")).toHaveTextContent(
      `HortaNão precisa hoje${JOAO.name} · a cada 15 diasRegistrar observação`,
    );
    expect(screen.getByRole("link", { name: "Registrar outra observação em Garagem" })).toHaveAttribute(
      "href",
      "/tarefas/observacoes/nova?setor=garage&ver=todos",
    );
    expect(await seriousAxeViolations(container)).toEqual([]);

    await userEvent.click(screen.getByRole("tab", { name: "Faltam, 2" }));
    await waitFor(() => expect(headings(3)).toEqual(["Galinheiro", "Oficina"]));
    expect(address()).toBe("");
  });

  it("opens what to look at only when asked, and only where it was written", async () => {
    serveSectors(EVERY);
    serveReport(HALFWAY);
    open();
    const look = await screen.findByRole("button", { name: "O que olhar em Galinheiro" });
    expect(look).toHaveAttribute("aria-expanded", "false");
    expect(screen.queryByText("Comedouros e água")).not.toBeInTheDocument();
    await userEvent.click(look);
    expect(look).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByText("Comedouros e água")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "O que olhar em Oficina" })).not.toBeInTheDocument();
  });

  it("says when nothing is missing and opens on every sector", async () => {
    serveSectors([COOP, GARDEN]);
    serveReport({ areas: [seen(COOP)] });
    const { address } = open();
    expect(await screen.findByText(ALL_VISITED)).toBeInTheDocument();
    expect(screen.getByRole("tab", { name: "Todos, 2" })).toHaveAttribute("aria-selected", "true");
    expect(card("Galinheiro")).toHaveTextContent("1 observação · Nota 5,0 de 5");

    await userEvent.click(screen.getByRole("tab", { name: "Faltam, 0" }));
    await waitFor(() => expect(headings(3)).toEqual([]));
    expect(screen.getByText(ALL_VISITED)).toBeInTheDocument();
    expect(address()).toBe("?ver=faltam");
  });

  it.each([
    [3, 5, "Faltam 3 setores · 5 visitados"],
    [2, 0, "Faltam 2 setores · nenhum visitado"],
    [1, 7, "Falta 1 setor · 7 visitados"],
    [0, 8, "Nenhum setor falta · 8 visitados"],
  ])("sums up %i missing and %i visited", async (missing, visited, text) => {
    const sectors = Array.from({ length: missing + visited }, (_, index) =>
      aSector({ id: `s${index}`, name: `Setor ${index}` }),
    );
    serveSectors(sectors);
    serveReport({
      not_visited: sectors.slice(0, missing).map((sector) => toVisit(sector)),
      areas: sectors.slice(missing).map((sector) => seen(sector)),
    });
    open();
    expect(await screen.findByText(text)).toBeInTheDocument();
  });

  it("reads every page of a company with more than 100 sectors", async () => {
    const sectors = Array.from({ length: 101 }, (_, index) => aSector({ id: `s${index}`, name: `Setor ${index}` }));
    const pages: string[] = [];
    server.use(
      http.get("/sectors", ({ request, response }) => {
        const query = new URL(request.url).searchParams;
        const page = Number(query.get("page"));
        pages.push(`${page}/${query.get("per_page")}`);
        return response(200).json({
          data: wire(sectors.slice((page - 1) * 100, page * 100)),
          meta: pageMeta(query, sectors.length),
        });
      }),
    );
    serveReport({ not_visited: [toVisit(sectors[100])] });
    open();
    expect(await screen.findByText("Falta 1 setor · nenhum visitado")).toBeInTheDocument();
    expect(headings(3)).toEqual(["Setor 100"]);
    expect(screen.getByRole("tab", { name: "Todos, 101" })).toBeInTheDocument();
    expect(pages).toEqual(["1/100", "2/100"]);
  });

  it("reads the sectors and the day again when the person comes back to the tab", async () => {
    const { queries } = serveSectors(EVERY);
    const days = serveReport(HALFWAY);
    open();
    await title("Galinheiro");
    comeBackToTheTab();
    await waitFor(() => expect([queries.length, days.length]).toEqual([2, 2]));
  });

  it("never shows yesterday's visits under today's date when the day turns with the page open", async () => {
    const held = gate();
    serveSectors(EVERY);
    serveReport(HALFWAY);
    open({ url: "?ver=todos" });
    await title("Garagem");
    expect(card("Garagem")).toHaveTextContent("Visitado hoje");

    vi.setSystemTime(new Date(`${TOMORROW}T10:00:00Z`));
    const days = serveReport({ date: TOMORROW, not_visited: [toVisit(GARAGE, TODAY)] }, held);
    comeBackToTheTab();
    expect(await screen.findByText("Domingo, 18/10/2026")).toBeInTheDocument();
    expect(screen.getByText("Carregando…")).toBeInTheDocument();
    expect(screen.queryByText("Visitado hoje")).not.toBeInTheDocument();
    expect(screen.queryByText("Faltam 2 setores · 1 visitado")).not.toBeInTheDocument();

    held.open();
    expect(await screen.findByText("Falta 1 setor · nenhum visitado")).toBeInTheDocument();
    expect(card("Garagem")).toHaveTextContent("Última visita 17/10/2026");
    expect(days.at(-1)).toBe(TOMORROW);
  });

  it("keeps the sectors usable and says what it can't see when the day turns without signal", async () => {
    serveSectors(EVERY);
    serveReport(HALFWAY);
    open();
    const every = await screen.findByRole("tab", { name: "Todos, 4" });
    act(() => onlineManager.setOnline(false));
    vi.setSystemTime(new Date(`${TOMORROW}T10:00:00Z`));
    await userEvent.click(every);
    expect(await screen.findByText(UNREAD)).toBeInTheDocument();
    expect(headings(3)).toEqual(["Galinheiro", "Oficina", "Garagem", "Horta"]);
    expect(screen.queryByText("Visitado hoje")).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Registrar observação em Garagem" })).toBeInTheDocument();

    serveReport({ date: TOMORROW, not_visited: [toVisit(COOP)] });
    act(() => onlineManager.setOnline(true));
    expect(await screen.findByText("Falta 1 setor · nenhum visitado")).toBeInTheDocument();
    expect(screen.queryByText(UNREAD)).not.toBeInTheDocument();
  });
});

describe("coming back from the form", () => {
  it("goes to the next missing sector once the day was read again, and never takes the focus a second time", async () => {
    const held = gate();
    const queryClient = createTestQueryClient();
    queryClient.setQueryData(sectorKeys.every(), EVERY);
    queryClient.setQueryData(
      dailyReportKeys.detail(TODAY),
      aReport({ not_visited: [toVisit(COOP), toVisit(SHOP), toVisit(GARAGE)] }),
    );
    serveSectors(EVERY);
    serveReport({ areas: [seen(SHOP)], not_visited: [toVisit(COOP), toVisit(GARAGE)] }, held);
    const { container } = open({ url: "?setor=shop", queryClient });
    expect(headings(3)).toEqual(["Galinheiro", "Oficina", "Garagem"]);
    expect(container.querySelector('[aria-busy="true"]')).toHaveTextContent("Oficina");
    expect(document.body).toHaveFocus();

    held.open();
    await waitFor(async () => expect(await title("Garagem")).toHaveFocus());
    expect(headings(3)).toEqual(["Galinheiro", "Garagem"]);
    expect(screen.getByText("Oficina visitado. Faltam 2 setores.")).toHaveAttribute("role", "status");

    act(() => screen.getByRole("tab", { name: "Todos, 4" }).focus());
    await act(() => queryClient.refetchQueries());
    expect(await title("Garagem")).not.toHaveFocus();
  });

  it.each<[string, string, Partial<ReportData>, string, string]>([
    [
      "the same sector in Todos",
      "?setor=shop&ver=todos",
      { areas: [seen(SHOP)], not_visited: [toVisit(COOP), toVisit(GARAGE)] },
      "Oficina",
      "Oficina visitado. Faltam 2 setores.",
    ],
    [
      "the same sector, still missing, after giving up",
      "?setor=shop",
      { not_visited: [toVisit(COOP), toVisit(SHOP)] },
      "Oficina",
      "Faltam 2 setores.",
    ],
    [
      "the first missing sector after the last of the list",
      "?setor=garden",
      { areas: [seen(GARDEN)], not_visited: [toVisit(COOP)] },
      "Galinheiro",
      "Horta visitado. Falta 1 setor.",
    ],
    [
      "the same sector when it was the last one missing",
      "?setor=coop",
      { areas: [seen(COOP)] },
      "Galinheiro",
      "Galinheiro visitado. Nenhum setor falta.",
    ],
    [
      "a sector seen on another day, without calling it visited",
      "?setor=garden&ver=todos",
      { not_visited: [toVisit(COOP)] },
      "Horta",
      "Falta 1 setor.",
    ],
  ])("puts the focus on %s", async (_, url, report, focused, status) => {
    serveSectors(EVERY);
    serveReport(report);
    open({ url });
    await waitFor(async () => expect(await title(focused)).toHaveFocus());
    expect(screen.getByText(status)).toHaveAttribute("role", "status");
  });

  it("puts the focus on the sector again on a second return to the same address", async () => {
    setLocation("/tarefas/vistoria");
    serveSectors([COOP]);
    serveReport({ not_visited: [toVisit(COOP)] });
    const round = () => (
      <NuqsTestingAdapter searchParams="?setor=coop" hasMemory>
        <FreshPage>
          <InspectionRoundPage />
        </FreshPage>
      </NuqsTestingAdapter>
    );
    const { rerender } = renderInCompany(round());
    await waitFor(async () => expect(await title("Galinheiro")).toHaveFocus());
    act(() => screen.getByRole("link", { name: "Registrar observação em Galinheiro" }).focus());

    visit.id = "_b_2_";
    rerender(round());
    await waitFor(async () => expect(await title("Galinheiro")).toHaveFocus());
  });

  it("goes to the sector without telling the old count when reading again fails", async () => {
    const queryClient = createTestQueryClient();
    queryClient.setQueryData(sectorKeys.every(), EVERY);
    queryClient.setQueryData(dailyReportKeys.detail(TODAY), aReport({ not_visited: [toVisit(COOP), toVisit(SHOP)] }));
    serveSectors(EVERY);
    refuseReport(500);
    open({ url: "?setor=shop", queryClient });
    await waitFor(async () => expect(await title("Oficina")).toHaveFocus());
    expect(screen.getByText("Erro no servidor.")).toBeInTheDocument();
    expect(screen.queryByText("Faltam 2 setores.")).not.toBeInTheDocument();

    serveReport({ areas: [seen(SHOP)], not_visited: [toVisit(COOP)] });
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByText("Oficina visitado. Falta 1 setor.")).toHaveAttribute("role", "status");
  });

  it("goes to the page's title when no sector is left to show", async () => {
    serveSectors([COOP]);
    serveReport({ areas: [seen(COOP)] });
    open({ url: "?setor=coop&ver=faltam" });
    await waitFor(() => expect(screen.getByRole("heading", { level: 1 })).toHaveFocus());
  });

  it("leaves the focus alone when the sector of the address doesn't exist", async () => {
    serveSectors([COOP]);
    serveReport({ not_visited: [toVisit(COOP)] });
    open({ url: "?setor=gone" });
    await title("Galinheiro");
    expect(document.body).toHaveFocus();
  });
});

describe("what the round can't show", () => {
  it("lists every sector without states for who can't read the observations", async () => {
    serveSectors(EVERY);
    const days = serveReport();
    const { container } = open({ url: "?setor=shop", membership: restrictedTo("observation:create") });
    expect(await screen.findByText(UNSEEN)).toBeInTheDocument();
    expect(screen.getByText("Setores: 4")).toBeInTheDocument();
    expect(headings(3)).toEqual(["Galinheiro", "Oficina", "Garagem", "Horta"]);
    expect(card("Oficina").textContent).toBe(`Oficina${PEDRO.name} · a cada 7 diasRegistrar observação`);
    expect(screen.queryByRole("tab")).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver o relatório do dia" })).not.toBeInTheDocument();
    expect(days).toEqual([]);
    await waitFor(async () => expect(await title("Oficina")).toHaveFocus());
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("does the same when the API refuses the day", async () => {
    serveSectors(EVERY);
    refuseReport(403);
    open();
    expect(await screen.findByText(UNSEEN)).toBeInTheDocument();
    expect(headings(3)).toHaveLength(4);
    expect(screen.queryByRole("button", { name: "Tentar de novo" })).not.toBeInTheDocument();
  });

  it("keeps the sectors usable when the day can't be read, and tries again", async () => {
    serveSectors(EVERY);
    refuseReport(500);
    const { container } = open();
    expect(await screen.findByText(UNREAD)).toBeInTheDocument();
    expect(screen.getByText("Setores: 4")).toBeInTheDocument();
    expect(screen.queryByRole("tab")).not.toBeInTheDocument();
    expect(card("Oficina")).not.toHaveTextContent("visita");
    expect(screen.getByRole("link", { name: "Registrar observação em Oficina" })).toBeInTheDocument();
    expect(await seriousAxeViolations(container)).toEqual([]);

    serveReport(HALFWAY);
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByText("Faltam 2 setores · 1 visitado")).toBeInTheDocument();
    expect(screen.queryByText(UNREAD)).not.toBeInTheDocument();
  });

  it("keeps the states it had when reading the day again fails", async () => {
    serveSectors(EVERY);
    serveReport(HALFWAY);
    const { queryClient } = open();
    await title("Galinheiro");
    await failTheReread(queryClient, "/daily-reports/:date");
    expect(await screen.findByText("Erro interno.")).toBeInTheDocument();
    expect(headings(3)).toEqual(["Galinheiro", "Oficina"]);
    expect(screen.queryByText(UNREAD)).not.toBeInTheDocument();
  });

  it("shows the API's message when the sectors can't be read", async () => {
    serveReport(HALFWAY);
    server.use(
      http.get("/sectors", ({ response }) =>
        response.untyped(HttpResponse.json(errorJson("internal", "Erro no servidor."), { status: 500 })),
      ),
    );
    open();
    expect(await screen.findByText("Erro no servidor.")).toBeInTheDocument();
    expect(screen.queryByText("Nenhum setor cadastrado")).not.toBeInTheDocument();

    serveSectors(EVERY);
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await title("Galinheiro")).toBeInTheDocument();
  });

  it.each([
    [["sector:create"], "Cadastre os setores para começar.", true],
    [[], "Peça a um dono para cadastrar os setores.", false],
  ])("explains a company without sectors to who has %j", async (permissions, text, mayRegister) => {
    serveSectors([]);
    serveReport();
    open({ membership: restrictedTo("observation:create", "observation:read", ...permissions) });
    expect(await screen.findByRole("heading", { name: "Nenhum setor cadastrado" })).toBeInTheDocument();
    expect(screen.getByText(`A vistoria passa por cada setor da companhia. ${text}`)).toBeInTheDocument();
    const register = screen.queryByRole("link", { name: "Cadastrar setor" });
    if (mayRegister) expect(register).toHaveAttribute("href", "/tarefas/setores/novo");
    else expect(register).toBeNull();
    expect(screen.queryByText(/Nenhum setor falta/)).not.toBeInTheDocument();
  });

  it("is forbidden without observation:create, and asks nothing", async () => {
    const { queries } = serveSectors(EVERY);
    const days = serveReport();
    open({ membership: restrictedTo("observation:read") });
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
    expect([queries.length, days.length]).toEqual([0, 0]);
  });
});
