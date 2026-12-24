import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast, Toaster } from "sonner";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import type { ChartCard, LayoutCard } from "../api/types";
import { takeCardFocus } from "../lib/focus-card";
import { aChartCard, aChartCatalog, CATEGORY } from "../test/chart-factories";
import { aCard, cardId, IDS } from "../test/dashboard-factories";
import { CONFLICT_TEXT, fakeDashboard } from "../test/dashboard-server";
import { CardEditor } from "./card-editor";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

type User = ReturnType<typeof userEvent.setup>;
type Fake = ReturnType<typeof fakeDashboard>;

const USER_ID = "01960000-0000-7000-8000-000000000001";

function panel(cards: LayoutCard[] = []): Fake {
  const fake = fakeDashboard(cards);
  fake.catalog = aChartCatalog();
  return fake;
}

function open(id: string | null = null, options: Parameters<typeof renderInCompany>[1] = {}) {
  const user = userEvent.setup();
  const view = renderInCompany(
    <>
      <CardEditor cardId={id} />
      <Toaster />
    </>,
    { userId: USER_ID, ...options },
  );
  return { user, ...view };
}

const button = (name: string) => screen.getByRole("button", { name });
const title = () => screen.getByRole("textbox", { name: "Título" });
const preview = () => screen.getByRole("region", { name: "Prévia do card" });
const saved = (fake: Fake, call = 0) =>
  (fake.callsTo("save")[call].body as { cards: ChartCard[] }).cards;

const openCharts = async (user: User) => user.click(await screen.findByRole("tab", { name: "Gráfico" }));

async function pick(user: User, name: string, option: RegExp) {
  await user.click(screen.getByRole("combobox", { name }));
  await user.click(await screen.findByRole("option", { name: option }));
}

beforeEach(() => {
  toast.dismiss();
  resetNavigation();
  takeCardFocus();
});

describe("choosing a chart", () => {
  it("adds it at the end with one touch", async () => {
    const fake = panel([aCard(1)]);
    const { user } = open();
    await openCharts(user);
    expect(screen.getByText("Toque em um gráfico para adicionar ao seu painel.")).toBeInTheDocument();
    expect(within(screen.getByRole("list", { name: "Dinheiro" })).getAllByRole("listitem")).toHaveLength(11);
    expect(await seriousAxeViolations()).toEqual([]);

    await user.click(button("Despesas por categoria"));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/painel"));
    const cards = saved(fake);
    expect(cards).toHaveLength(2);
    expect(cards[1]).toEqual({
      id: expect.any(String),
      kind: "chart",
      title: "Despesas por categoria",
      width: 2,
      ready: { chart: "expenses_by_category", options: { period: "this_month" } },
    });
    expect(takeCardFocus()).toBe(cards[1].id);
    expect(await screen.findByText("Gráfico adicionado.")).toBeInTheDocument();
    expect(fake.callsTo("chart")).toHaveLength(0);
  });

  it("adds one card when it is touched twice", async () => {
    const fake = panel();
    const release = fake.hold("save");
    const { user } = open();
    await openCharts(user);
    await user.dblClick(button("Caixa previsto por mês"));
    await user.click(button("Sobra do mês"));
    release();
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(fake.callsTo("save")).toHaveLength(1);
  });

  it("offers only the charts the member may read", async () => {
    const fake = panel();
    fake.catalog = aChartCatalog({ charts: aChartCatalog().charts.slice(2, 3) });
    const { user } = open();
    await openCharts(user);
    expect(screen.getAllByRole("button", { name: /^Personalizar/ })).toHaveLength(1);
    expect(button("A receber e a pagar por vencimento")).toBeInTheDocument();
  });

  it("says when there is no chart to offer", async () => {
    const fake = panel();
    fake.catalog = aChartCatalog({ charts: [] });
    const { user } = open();
    await openCharts(user);
    expect(screen.getByText("Não há gráficos para o que você pode ver agora.")).toBeInTheDocument();
  });

  it("opens on the charts when there is no number to read", async () => {
    const fake = panel();
    fake.catalog = aChartCatalog({ metrics: [] });
    open();
    expect(await screen.findByRole("heading", { name: "Gráficos prontos" })).toBeInTheDocument();
  });

  it("says that the panel is full", async () => {
    const fake = panel(Array.from({ length: 24 }, (_, index) => aCard(index + 1)));
    const { user } = open();
    await openCharts(user);
    await user.click(button("Sobra do mês"));
    expect(
      await screen.findByText("O painel tem o máximo de 24 cards. Remova um para adicionar outro."),
    ).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
    expect(fake.callsTo("save")).toHaveLength(0);
  });

  it("says that it could not add", async () => {
    const fake = panel();
    const { user } = open();
    await openCharts(user);
    fake.fail("save", { status: 500, code: "internal", message: "Erro interno." });
    await user.click(button("Sobra do mês"));
    expect(await screen.findByText("Não foi possível adicionar o gráfico. Tente de novo.")).toBeInTheDocument();
  });

  it("keeps the number being made when the tab changes", async () => {
    panel();
    const { user } = open();
    await screen.findByRole("tab", { name: "Gráfico" });
    await user.type(title(), "Meu saldo");
    await openCharts(user);
    await user.click(screen.getByRole("tab", { name: "Número" }));
    expect(title()).toHaveValue("Meu saldo");
  });
});

describe("the options of a chart", () => {
  it("previews what was chosen and follows it in the title", async () => {
    const fake = panel();
    const { user } = open();
    await openCharts(user);
    await user.click(button("Personalizar Entradas e saídas por mês"));
    await waitFor(() => expect(title()).toHaveFocus());
    expect(await within(preview()).findByRole("table")).toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "Pequeno" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);

    await pick(user, "Conta", /Banco Exemplo/);
    expect(title()).toHaveValue("Entradas e saídas por mês · Banco Exemplo");
    await user.click(screen.getByRole("radio", { name: "Últimos 12 meses" }));
    await user.click(screen.getByRole("radio", { name: "Largo" }));
    await user.click(button("Salvar card"));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/painel"));
    expect(saved(fake)[0]).toMatchObject({
      title: "Entradas e saídas por mês · Banco Exemplo",
      width: 3,
      ready: { chart: "money_in_and_out", options: { months: 12, account_id: IDS.account } },
    });
    expect(await screen.findByText("Card salvo.")).toBeInTheDocument();
    expect(window.sessionStorage).toHaveLength(0);
  });

  it("asks for the category before anything", async () => {
    const fake = panel();
    const { user } = open();
    await openCharts(user);
    await user.click(button("Uma categoria por mês"));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Categoria" })).toHaveFocus());
    expect(preview()).toHaveTextContent("Preencha o que falta para ver o resultado.");
    await user.click(button("Salvar card"));
    expect(await screen.findByRole("combobox", { name: "Categoria" })).toBeInvalid();
    expect(fake.callsTo("save")).toHaveLength(0);
    expect(fake.callsTo("chart")).toHaveLength(0);

    await pick(user, "Categoria", /Fretes/);
    expect(title()).toHaveValue("Fretes por mês");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(saved(fake)[0].ready.options).toEqual({ months: 6, category_id: CATEGORY.freight });
  });

  it("edits a stored chart and keeps a title of the member", async () => {
    const fake = panel([aCard(1), aChartCard(2, "expenses_by_category", { title: "Gastos" })]);
    const { user } = open(cardId(2));
    await waitFor(() => expect(title()).toHaveValue("Gastos"));
    expect(screen.queryByRole("tab")).not.toBeInTheDocument();
    await user.click(screen.getByRole("radio", { name: "Este ano" }));
    expect(title()).toHaveValue("Gastos");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(saved(fake)[1]).toEqual({
      id: cardId(2),
      kind: "chart",
      title: "Gastos",
      width: 2,
      ready: { chart: "expenses_by_category", options: { period: "this_year" } },
    });
  });

  it("marks a removed account and saves nothing", async () => {
    const card = aChartCard(1, "money_in_and_out");
    card.ready.options.account_id = "01960000-0000-7000-8000-00000000dead";
    const fake = panel([card]);
    const { user } = open(cardId(1));
    await waitFor(() => expect(title()).toBeInTheDocument());
    await user.click(button("Salvar card"));
    expect(await screen.findByText("Esta conta não existe mais. Escolha outra.")).toBeInTheDocument();
    expect(fake.callsTo("save")).toHaveLength(0);
  });

  it("does not offer the accounts to who may not read them, and keeps the one chosen", async () => {
    const card = aChartCard(1, "money_in_and_out");
    card.ready.options.account_id = IDS.account;
    const fake = panel([card]);
    fake.catalog = aChartCatalog({ accounts: [] });
    const { user } = open(cardId(1), { membership: restrictedTo("transaction:read") });
    await waitFor(() => expect(title()).toBeInTheDocument());
    expect(screen.queryByRole("combobox", { name: "Conta" })).not.toBeInTheDocument();
    await user.click(screen.getByRole("radio", { name: "Últimos 12 meses" }));
    await user.click(button("Salvar card"));
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(saved(fake)[0].ready.options).toEqual({ months: 12, account_id: IDS.account });
  });

  it("keeps what was changed when the panel changed elsewhere", async () => {
    const fake = panel([aChartCard(1, "expected_cash")]);
    const { user } = open(cardId(1));
    await waitFor(() => expect(title()).toBeInTheDocument());
    await user.clear(title());
    await user.type(title(), "Meu caixa");
    fake.dashboard = { ...fake.dashboard, version: 9 };
    await user.click(button("Salvar card"));
    expect(await screen.findByText(CONFLICT_TEXT)).toBeInTheDocument();
    await user.click(button("Recarregar painel"));
    expect(await screen.findByText(/O que você digitou foi mantido/)).toBeInTheDocument();
    expect(title()).toHaveValue("Meu caixa");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(router.push).toHaveBeenCalled());
  });

  it("asks before it throws a change away", async () => {
    panel([aChartCard(1, "expected_cash")]);
    const { user } = open(cardId(1));
    await waitFor(() => expect(title()).toBeInTheDocument());
    await user.type(title(), "!");
    await user.click(button("Cancelar"));
    expect(await screen.findByRole("alertdialog", { name: "Descartar as alterações?" })).toBeInTheDocument();
  });
});
