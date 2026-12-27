import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import type { Card, LayoutCard, LayoutInput } from "../api/types";
import { aChartCard, catalogWithCharts, catalogWithPast } from "../test/chart-factories";
import { aCard, anUnsupportedCard, cardId, IDS, RECEIVABLE } from "../test/dashboard-factories";
import { fakeDashboard } from "../test/dashboard-server";
import { fakeView } from "../test/view";
import { DashboardPage } from "./dashboard-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const button = (name: string | RegExp) => screen.getByRole("button", { name });
const region = (title: string) => screen.getByRole("region", { name: title });
const settle = () => act(() => new Promise((resolve) => setTimeout(resolve, 80)));
const place = (w: number, h: number) => ({ grid: { x: 0, y: 0, w, h } });
const chart = (w: number, h: number, months: 6 | 12 = 6) =>
  aChartCard("money_in_and_out", { id: cardId(2), title: "Dinheiro", ...place(w, h), ready: { chart: "money_in_and_out", options: { months } } });
const number = (w: number, h: number, change: Partial<Card> = {}) => aCard(1, { title: "Caixa", ...place(w, h), ...change });

async function openMenu(card: LayoutCard, title: string, catalog = catalogWithPast()) {
  const fake = fakeDashboard([card]);
  fake.catalog = catalog;
  renderInCompany(<DashboardPage />);
  const user = userEvent.setup();
  await user.click(await screen.findByRole("button", { name: "Editar" }));
  await user.click(await screen.findByRole("button", { name: `Ações do card ${title}` }));
  return { fake, user };
}

const models = () => within(screen.getByRole("group", { name: "Modelo" })).getAllByRole("button");
const read = () =>
  models().map((model) => [
    model.textContent?.trim(),
    model.getAttribute("aria-pressed") === "true",
    model.getAttribute("aria-disabled") !== "true",
  ]);
const saved = (fake: ReturnType<typeof fakeDashboard>) => (fake.callsTo("save")[0].body as LayoutInput).cards[0];

beforeEach(() => {
  resetNavigation();
  fakeView();
});

describe("Modelo in the menu of an element", () => {
  it("offers what fits and says the size that the larger one needs", async () => {
    await openMenu(chart(6, 4), "Dinheiro", catalogWithCharts());
    expect(read()).toEqual([
      ["Gráfico e tabela precisa de 8 por 6", false, false],
      ["Gráfico", true, true],
      ["Resumido", false, true],
    ]);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it.each<[string, () => LayoutCard, string, () => ReturnType<typeof catalogWithPast>, number]>([
    ["a chart", () => chart(6, 4), "Dinheiro", catalogWithCharts, 3],
    ["a number", () => number(6, 4), "Caixa", catalogWithPast, 4],
  ])("draws every option of %s, and marks the chosen one with more than color", async (_, card, title, catalog, count) => {
    await openMenu(card(), title, catalog());
    await waitFor(() => expect(models()).toHaveLength(count));
    for (const model of models()) {
      expect(model.querySelectorAll('[data-slot="drawing"][aria-hidden="true"]')).toHaveLength(1);
      expect(model.querySelectorAll("svg")).toHaveLength(model.getAttribute("aria-pressed") === "true" ? 2 : 1);
    }
  });

  it("asks for 8 cells of width for 12 months", async () => {
    await openMenu(chart(6, 4, 12), "Dinheiro", catalogWithCharts());
    expect(read()[1]).toEqual(["Gráfico precisa de 8 por 4", false, false]);
    expect(read()[2]).toEqual(["Resumido", true, true]);
  });

  it("keeps the chosen model of a number when it grows, and goes back to automatic", async () => {
    const { fake, user } = await openMenu(number(6, 4), "Caixa");
    await waitFor(() => expect(models()).toHaveLength(4));
    expect(read()[0]).toEqual(["Número e gráfico", true, true]);
    await waitFor(() => expect(fake.callsTo("chart")).toHaveLength(1));
    await user.click(button("Só o número"));
    expect(button("Só o número")).toHaveAttribute("aria-pressed", "true");
    expect(button("Só o número")).toHaveFocus();
    await user.click(button("Mais largo"));
    expect(button("Só o número")).toHaveAttribute("aria-pressed", "true");
    await user.click(button("Número e gráfico"));
    await user.keyboard("{Escape}");
    await user.click(button("Salvar"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(saved(fake)).toEqual({ ...number(7, 4) });
    expect(fake.callsTo("chart")).toHaveLength(1);
  });

  it.each<[string, Card["formula"], boolean]>([
    ["the own stock", { metric: "inventory.stock", params: { product_id: IDS.soy, owner: "company", season: "first" } }, true],
    ["the lousa", { metric: "finance.board_price", params: { product_id: IDS.soy } }, true],
    ["the stock of third parties", { metric: "inventory.stock", params: { product_id: IDS.soy, owner: "third_parties", season: "first" } }, false],
  ])("offers the past months for what has them: %s", async (_, formula, hasHistory) => {
    await openMenu(number(6, 4, { formula }), "Caixa");
    await waitFor(() => expect(models()).toHaveLength(hasHistory ? 4 : 2));
    const names = read().map(([name]) => name);
    expect(names.includes("Número e gráfico")).toBe(hasHistory);
    expect(names.includes("Número e comparação")).toBe(hasHistory);
  });

  it("sends the choice, and null when a saved one goes back to automatic", async () => {
    const { fake, user } = await openMenu(number(6, 4, { model: "number" }), "Caixa");
    await waitFor(() => expect(models()).toHaveLength(4));
    await user.click(button("Número e comparação"));
    await user.keyboard("{Escape}");
    await user.click(button("Salvar"));
    await waitFor(() => expect(button("Editar")).toHaveFocus());
    expect(saved(fake)).toMatchObject({ model: "number_comparison" });

    await user.click(button("Editar"));
    await user.click(await screen.findByRole("button", { name: "Ações do card Caixa" }));
    await user.click(button("Número e gráfico"));
    await user.keyboard("{Escape}");
    await user.click(button("Salvar"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(2));
    expect((fake.callsTo("save")[1].body as LayoutInput).cards[0]).toMatchObject({ model: null });
  });

  it("reads the past months as soon as the number is left with room for them", async () => {
    const { fake, user } = await openMenu(number(4, 2), "Caixa");
    await waitFor(() => expect(models()).toHaveLength(4));
    expect(read()[1]).toEqual(["Número e comparação precisa de 4 por 3", false, false]);
    await user.click(button(/^Número e comparação/));
    await settle();
    expect(fake.callsTo("chart")).toHaveLength(0);
    await user.click(button("Mais alto"));
    expect(fake.callsTo("chart")).toHaveLength(0);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(region("Caixa")).toHaveTextContent("12.340,55"));
    expect(fake.callsTo("chart")).toHaveLength(1);
  });

  it.each([["late"], ["failed"]])("waits for the catalog of a number with past months (%s)", async (catalog) => {
    const fake = fakeDashboard([number(6, 4, { model: "number_chart" })]);
    fake.catalog = catalogWithPast();
    const release = catalog === "late" ? fake.hold("catalog") : () => {};
    if (catalog === "failed") fake.fail("catalog", { status: 500, code: "internal", message: "Erro interno." });
    renderInCompany(<DashboardPage />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Editar" }));
    await user.click(await screen.findByRole("button", { name: "Ações do card Caixa" }));
    await settle();
    expect(button("Mais largo")).toBeInTheDocument();
    expect(screen.queryByRole("group", { name: "Modelo" })).not.toBeInTheDocument();
    if (catalog === "failed") return;
    await act(async () => release());
    await waitFor(() => expect(models()).toHaveLength(4));
  });

  it("keeps the only model that fits, saved or chosen now", async () => {
    const stored = await openMenu(number(3, 2, { model: "number" }), "Caixa");
    await waitFor(() => expect(models()).toHaveLength(4));
    await stored.user.click(button("Só o número"));
    await stored.user.keyboard("{Escape}");
    expect(button("Salvar")).toBeDisabled();
  });

  it("stores Só o número as chosen where nothing else fits", async () => {
    const { fake, user } = await openMenu(number(3, 2), "Caixa");
    await waitFor(() => expect(models()).toHaveLength(4));
    await user.click(button("Só o número"));
    await user.keyboard("{Escape}");
    await user.click(button("Salvar"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(saved(fake)).toMatchObject({ model: "number" });
  });

  it("undoes the models chosen in a row, and then the steps before them", async () => {
    const { user } = await openMenu(chart(8, 6), "Dinheiro", catalogWithCharts());
    await user.click(button("Mover para a direita"));
    await user.click(button("Mover para a direita"));
    await user.click(button("Resumido"));
    await user.click(button("Gráfico"));
    await user.keyboard("{Escape}");
    await user.click(button("Desfazer"));
    expect(button("Salvar")).toBeEnabled();
    await user.click(button("Desfazer"));
    expect(button("Salvar")).toBeDisabled();
  });

  it("undoes the choice in one step", async () => {
    const { user } = await openMenu(chart(8, 6), "Dinheiro", catalogWithCharts());
    await user.click(button("Resumido"));
    await user.keyboard("{Escape}");
    await user.click(button("Desfazer"));
    expect(button("Salvar")).toBeDisabled();
    expect(button("Desfazer")).toBeDisabled();
  });

  it("offers no past months where there are none, and no model to a list or an unknown card", async () => {
    const lines = { metric: "inventory.stock", params: { product_id: IDS.corn, harvest: "current" } };
    const fake = fakeDashboard([
      number(4, 2, { formula: RECEIVABLE }),
      aCard(2, { title: "Safras", formula: lines, grid: { x: 4, y: 0, w: 4, h: 3 } }),
      { ...anUnsupportedCard(3), grid: { x: 0, y: 3, w: 4, h: 2 } },
    ]);
    fake.catalog = catalogWithPast();
    renderInCompany(<DashboardPage />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Editar" }));
    await user.click(await screen.findByRole("button", { name: "Ações do card Caixa" }));
    expect(read().map(([name]) => name)).toEqual(["Número e explicação", "Só o número"]);
    for (const title of ["Safras", "Vendas por mês"]) {
      await user.keyboard("{Escape}");
      await user.click(button(`Ações do card ${title}`));
      expect(screen.queryByRole("group", { name: "Modelo" })).not.toBeInTheDocument();
    }
  });
});

it.each([
  ["number", 1],
  ["number_details", 2],
])("with the model %s, a number shows its own lines, and Ver tudo has them all", async (model, count) => {
  const formula = { metric: "inventory.stock", params: { product_id: IDS.corn, harvest: IDS.cornHarvest, owner: "company", unit: "sc" } };
  const fake = fakeDashboard([number(6, 3, { model, formula } as Partial<Card>)], {
    [cardId(1)]: { value: "1200.00", unit: "sc" },
  });
  fake.catalog = catalogWithPast();
  renderInCompany(<DashboardPage />);
  const card = await screen.findByRole("region", { name: "Caixa" });
  await within(card).findByText("1.200,00 sc");
  await waitFor(() => expect(card.querySelectorAll("p.text-muted-foreground")).toHaveLength(count));
});
