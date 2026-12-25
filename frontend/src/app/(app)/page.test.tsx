import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { http as mswHttp, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aCard } from "@/features/dashboard/test/dashboard-factories";
import { fakeDashboard } from "@/features/dashboard/test/dashboard-server";
import { aTotalsGroup, serveContractsTotals } from "@/features/finance/test/contracts-totals";
import type { ActiveCompany } from "@/lib/account/active-company-context";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import HomePage from "./page";
import PanelRoute from "./painel/page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const OWNER: ActiveCompany["membership"] = { member_id: "m1", role: "owner", permissions: [] };
const NOBODY = restrictedTo();

type Served = { employee?: boolean; contracts?: number };

function serve({ employee = false, contracts = 200 }: Served = {}) {
  const page = { data: [], meta: { page: 1, per_page: 1, total: 2 } };
  const refused = (status: number) =>
    HttpResponse.json({ error: { code: "forbidden", message: "Sem permissão.", field: null } }, { status });
  serveContractsTotals(() => ({ company_kind: "grain_merchant", groups: [aTotalsGroup()] }));
  server.use(
    mswHttp.get(`${API_URL}/contracts`, () => (contracts === 200 ? HttpResponse.json(page) : refused(contracts))),
    mswHttp.get(`${API_URL}/partners`, () => HttpResponse.json(page)),
    mswHttp.get(`${API_URL}/employees/me`, () =>
      employee ? HttpResponse.json({ data: { id: "e1", name: "Ana" } }) : refused(404),
    ),
    mswHttp.get(`${API_URL}/permissions`, () => HttpResponse.json({ data: [], implied: {}, not_configured: [] })),
  );
}

const sections = () => screen.getAllByRole("heading", { level: 2 }).map((heading) => heading.textContent);
const findPage = () => screen.findByRole("heading", { level: 1, name: "Dashboard" });

beforeEach(() => {
  resetNavigation();
  router.replace.mockClear();
  serve();
});

describe("who lands on the home (#80 AC-1)", () => {
  it("shows an owner Avisos above the cards, even when nothing has a value yet", async () => {
    fakeDashboard();
    renderInCompany(<HomePage />, { membership: OWNER });

    expect(await findPage()).toBeInTheDocument();
    expect(await screen.findByRole("heading", { name: "Ainda não há números para mostrar." })).toBeInTheDocument();
    expect(sections()).toEqual(["Avisos", "Cards"]);
    const notices = screen.getByRole("region", { name: "Avisos" });
    expect(await within(notices).findByRole("region", { name: "Cadastros incompletos" })).toBeInTheDocument();
    expect(router.replace).not.toHaveBeenCalled();
  });

  it("fills the empty dashboard of whoever lands on it, and keeps Avisos when that fails", async () => {
    const fake = fakeDashboard();
    fake.suggested = { cards: [aCard(1, { title: "Saldo" })], truncated: false };
    fake.fail("suggest", { status: 500, code: "internal", message: "Erro interno.", times: 1 });
    const user = userEvent.setup();
    renderInCompany(<HomePage />, { membership: OWNER });

    await screen.findByText("Não foi possível montar o seu dashboard.");
    expect(await screen.findByText("2 contratos abertos sem via assinada")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("region", { name: "Saldo" })).toBeInTheDocument();
    expect(fake.callsTo("suggest")).toHaveLength(2);
  });

  it("shows the page to a member who only reads contracts", async () => {
    fakeDashboard();
    renderInCompany(<HomePage />, { membership: restrictedTo("contract:read") });

    expect(await findPage()).toBeInTheDocument();
    expect(await screen.findByText("2 contratos abertos sem via assinada")).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Cadastros incompletos" })).not.toBeInTheDocument();
    expect(router.replace).not.toHaveBeenCalled();
  });

  it("shows a member with a card and no notice only the cards", async () => {
    fakeDashboard([aCard(1, { title: "Saldo" })]);
    renderInCompany(<HomePage />, { membership: restrictedTo("account:read") });

    expect(await screen.findByRole("region", { name: "Saldo" })).toBeInTheDocument();
    expect(sections()).toEqual(["Cards"]);
    expect(router.replace).not.toHaveBeenCalled();
  });

  it("redirects a member with no card and no notice to the first menu entry", async () => {
    const fake = fakeDashboard();
    const release = fake.hold("layout");
    renderInCompany(<HomePage />, { membership: restrictedTo("partner:read") });

    expect(screen.getByRole("status", { name: "Carregando" })).toBeInTheDocument();
    await waitFor(() => expect(fake.callsTo("layout")).toHaveLength(1));
    expect(router.replace).not.toHaveBeenCalled();
    release();

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/parceiros"));
    expect(screen.queryByRole("heading", { level: 1 })).not.toBeInTheDocument();
    expect(fake.callsTo("suggest")).toHaveLength(0);
  });

  it("redirects a member who reads nothing to Minhas tarefas", async () => {
    fakeDashboard();
    renderInCompany(<HomePage />, { membership: NOBODY });

    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/tarefas/minhas"));
  });

  it("redirects an employee with no card to Início, and shows the page to one with a card", async () => {
    serve({ employee: true });
    fakeDashboard();
    const { unmount } = renderInCompany(<HomePage />, { membership: NOBODY });
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/inicio"));
    unmount();
    router.replace.mockClear();

    fakeDashboard([aCard(1, { title: "Saldo" })]);
    renderInCompany(<HomePage />, { membership: NOBODY });
    expect(await screen.findByRole("region", { name: "Saldo" })).toBeInTheDocument();
    expect(router.replace).not.toHaveBeenCalled();
  });

  it("redirects as before when the dashboard cannot be read, and when the API refuses the contracts", async () => {
    fakeDashboard().fail("layout", { status: 500, code: "internal", message: "Erro interno." });
    const { unmount } = renderInCompany(<HomePage />, { membership: restrictedTo("partner:read") });
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/parceiros"));
    unmount();
    router.replace.mockClear();

    serve({ contracts: 403 });
    fakeDashboard();
    renderInCompany(<HomePage />, { membership: restrictedTo("contract:read") });
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/comercial/contratos"));
  });

  it("waits for the panel to be read again when the one it remembers is empty", async () => {
    const first = fakeDashboard();
    const { queryClient, unmount } = renderInCompany(<PanelRoute />, { membership: restrictedTo("account:read") });
    expect(await screen.findByRole("heading", { name: "Ainda não há números para mostrar." })).toBeInTheDocument();
    expect(first.callsTo("layout")).not.toHaveLength(0);
    unmount();

    const release = fakeDashboard([aCard(1, { title: "Saldo" })]).hold("layout");
    renderInCompany(<HomePage />, { membership: restrictedTo("account:read"), queryClient });
    expect(screen.getByRole("status", { name: "Carregando" })).toBeInTheDocument();
    release();

    expect(await screen.findByRole("region", { name: "Saldo" })).toBeInTheDocument();
    expect(router.replace).not.toHaveBeenCalled();
  });

  it("stays on the page when the member removes the last card", async () => {
    fakeDashboard([aCard(1, { title: "Saldo" })]);
    const user = userEvent.setup();
    renderInCompany(<HomePage />, { membership: restrictedTo("account:read") });

    await user.click(await screen.findByRole("button", { name: "Ações do card Saldo" }));
    await user.click(await screen.findByRole("menuitem", { name: "Remover" }));
    await user.click(await screen.findByRole("button", { name: "Remover" }));

    expect(
      await screen.findByText("Na próxima vez que você abrir, o dashboard pronto volta."),
    ).toBeInTheDocument();
    expect(router.replace).not.toHaveBeenCalled();
  });
});

describe("/painel (#80)", () => {
  it.each([
    ["a member who reads nothing", NOBODY],
    ["a member who only reads partners", restrictedTo("partner:read")],
  ])("never redirects %s, and draws no Avisos", async (_, membership) => {
    fakeDashboard();
    renderInCompany(<PanelRoute />, { membership });

    expect(await screen.findByText("Você ainda não pode ver dados no dashboard.")).toBeInTheDocument();
    expect(sections()).toEqual(["Cards"]);
    expect(router.replace).not.toHaveBeenCalled();
  });

  it("shows the same page as the home to an owner", async () => {
    fakeDashboard();
    renderInCompany(<PanelRoute />, { membership: OWNER });

    expect(await screen.findByText("2 contratos abertos sem via assinada")).toBeInTheDocument();
    expect(sections()).toEqual(["Avisos", "Cards"]);
  });
});
