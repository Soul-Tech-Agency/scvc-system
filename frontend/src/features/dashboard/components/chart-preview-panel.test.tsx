import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import type { LayoutCard, LayoutInput } from "../api/types";
import { aChartValue, catalogWithCharts, FUEL, SAMPLE_CHARTS } from "../test/chart-factories";
import { aCard, IDS } from "../test/dashboard-factories";
import { fakeDashboard, HEAVY_TEXT } from "../test/dashboard-server";
import { fakeView } from "../test/view";
import { DashboardPage } from "./dashboard-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

type User = ReturnType<typeof userEvent.setup>;

const MONEY = "Entradas e saídas por mês";
const LEFT = "Sobra do mês";
const gallery = () => screen.getByRole("complementary", { name: "Adicionar" });
const inGallery = (name: string | RegExp) => within(gallery()).getByRole("button", { name });
const grid = () => document.querySelector<HTMLElement>("[data-grid]")!;
const saved = (fake: ReturnType<typeof fakeDashboard>) => (fake.callsTo("save")[0].body as LayoutInput).cards;

async function openGallery(cards: LayoutCard[] = [aCard(1, { title: "Saldo" })], user: User = userEvent.setup()) {
  const fake = fakeDashboard(cards);
  fake.catalog = catalogWithCharts();
  renderInCompany(<DashboardPage />);
  await user.click(await screen.findByRole("button", { name: "Editar" }));
  await user.click(await screen.findByRole("button", { name: "Adicionar" }));
  await within(gallery()).findByRole("button", { name: /^Sobra do mês/ });
  return { fake, user };
}

async function choose(user: User, field: string, option: string) {
  await user.click(within(gallery()).getByRole("combobox", { name: field }));
  await user.click(await screen.findByRole("option", { name: option }));
}

beforeEach(() => {
  resetNavigation();
  fakeView();
});

afterEach(() => {
  vi.useRealTimers();
  setViewportWidth(1024);
});

describe("the preview of a chart in the gallery", () => {
  it("draws the kind of each chart in the list, says it, and asks for none of them", async () => {
    const { fake } = await openGallery();
    const line = inGallery(`${MONEY} gráfico de colunas`);
    expect(line.querySelector('[data-slot="drawing"]')).toHaveAttribute("aria-hidden", "true");
    expect(inGallery("Despesas por categoria gráfico de barras")).toBeInTheDocument();
    expect(inGallery(/^A receber em aberto/).querySelector('[data-slot="drawing"]')).toBeNull();
    expect(fake.callsTo("chart")).toHaveLength(0);
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("opens with Enter the real chart and what it shows, with one request and nothing added", async () => {
    const { fake, user } = await openGallery();
    inGallery(new RegExp(`^${MONEY}`)).focus();
    await user.keyboard("{Enter}");
    const title = within(gallery()).getByRole("heading", { name: MONEY });
    await waitFor(() => expect(title).toHaveFocus());
    expect(title).toHaveAccessibleDescription("Quanto entrou e quanto saiu em cada mês.");
    await waitFor(() => expect(within(gallery()).getByRole("region", { name: MONEY })).toHaveTextContent("dez/26 (em andamento)"));
    expect(within(gallery()).queryByRole("button", { name: /^Ver tudo/ })).not.toBeInTheDocument();
    expect(fake.callsTo("chart").map(({ body }) => body)).toEqual([
      { card: expect.objectContaining({ kind: "chart", ready: { chart: "money_in_and_out", options: { months: 6 } } }) },
    ]);
    expect(within(grid()).queryByRole("region", { name: MONEY })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Salvar" })).toBeDisabled();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("says of the cost per hectare that the discounts of the bills are already out", async () => {
    const { user } = await openGallery();
    const name = "Custo por hectare por talhão";
    await user.click(inGallery(new RegExp(`^${name}`)));
    expect(within(gallery()).getByRole("heading", { name })).toHaveAccessibleDescription(
      "Quanto custou cada hectare na safra, por talhão, já sem os descontos das contas.",
    );
  });

  it.each(["Voltar", "Esc"])("goes back with %s to the line it came from, with the search and nothing added", async (way) => {
    const { user } = await openGallery();
    await user.type(within(gallery()).getByRole("textbox"), "sobra{Enter}");
    await user.click(inGallery(/^Sobra do mês/));
    await waitFor(() => expect(within(gallery()).getByRole("heading", { name: LEFT })).toHaveFocus());
    if (way === "Esc") await user.keyboard("{Escape}");
    else await user.click(inGallery("Voltar"));
    await waitFor(() => expect(inGallery(/^Sobra do mês/)).toHaveFocus());
    expect(within(gallery()).getByRole("textbox")).toHaveValue("sobra");
    expect(within(gallery()).getAllByRole("listitem")).toHaveLength(1);
    expect(screen.queryByRole("region", { name: LEFT })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Salvar" })).toBeDisabled();
  });

  it("adds the chart only with Adicionar, after the last element, and goes back to its line", async () => {
    const { fake, user } = await openGallery();
    await user.click(inGallery(/^Sobra do mês/));
    await user.click(inGallery("Adicionar"));
    expect(within(grid()).getByRole("region", { name: LEFT })).toBeInTheDocument();
    expect(screen.getByText(`${LEFT}, coluna 5, linha 1, 6 por 4`)).toHaveAttribute("role", "status");
    await waitFor(() => expect(inGallery(/^Sobra do mês/)).toHaveFocus());
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(saved(fake)[1]).toMatchObject({ title: LEFT, ready: { chart: "money_left_by_month", options: { months: 6 } } });
  });

  it.each([1024, 390])("adds a bar chart with every bar of its preview, at %s px", async (width) => {
    setViewportWidth(width);
    const { fake, user } = await openGallery();
    const name = "Despesas por categoria";
    const bars = (place: HTMLElement) =>
      within(within(place).getByRole("region", { name })).getAllByRole("listitem").map(({ textContent }) => textContent);
    await user.click(inGallery(/^Despesas por categoria/));
    await waitFor(() => expect(gallery()).toHaveTextContent("Seguros"));
    const seen = bars(gallery());
    expect(seen).toHaveLength(8);
    await user.click(inGallery("Adicionar"));
    await waitFor(() => expect(within(grid()).getByRole("region", { name })).toHaveTextContent("Seguros"));
    expect(bars(grid())).toEqual(seen);
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(saved(fake)[1].grid).toMatchObject({ w: 6, h: 5 });
  });

  it.each([
    ["Estoque por mês", "Produto", "Milho", "Falta escolher o produto em Estoque por mês.", { product_id: IDS.corn }],
    ["Uma categoria por mês", "Categoria", "Óleo diesel", "Falta escolher a categoria em Uma categoria por mês.", { category_id: FUEL }],
  ])("asks for the choice of %s, and adds nothing without it", async (name, field, option, missing, chosen) => {
    const { fake, user } = await openGallery();
    await user.click(inGallery(new RegExp(`^${name}`)));
    expect(within(gallery()).getByText("Preencha o que falta para ver o resultado.")).toBeInTheDocument();
    expect(screen.queryByText(missing)).not.toBeInTheDocument();
    await user.click(inGallery("Adicionar"));
    const select = within(gallery()).getByRole("combobox", { name: field });
    expect(select).toHaveFocus();
    expect(select).toBeInvalid();
    expect(select).toHaveAccessibleDescription(missing);
    expect(screen.getByRole("button", { name: "Salvar" })).toBeDisabled();
    expect(fake.callsTo("chart")).toHaveLength(0);

    await choose(user, field, option);
    expect(screen.queryByText(missing)).not.toBeInTheDocument();
    await waitFor(() => expect(fake.callsTo("chart")).toHaveLength(1));
    expect(fake.callsTo("chart")[0].body).toMatchObject({ card: { ready: { options: chosen } } });
    await user.click(inGallery("Adicionar"));
    await user.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(saved(fake)[1]).toMatchObject({ ready: { options: chosen } });
  });

  it("says that it is loading, and then that there is nothing to show", async () => {
    const { fake, user } = await openGallery();
    fake.chart = () => aChartValue({ ...SAMPLE_CHARTS.money_left_by_month, empty: true }, { unit: "brl" });
    const release = fake.hold("chart");
    await user.click(inGallery(/^Sobra do mês/));
    expect(within(gallery()).getByText("Carregando gráfico…")).toBeInTheDocument();
    await act(async () => release());
    expect(await within(gallery()).findByText("Nenhuma entrada ou saída neste período.")).toBeInTheDocument();
  });

  it("follows the permissions of now", async () => {
    const { fake, user } = await openGallery();
    fake.chart = () => aChartValue(null, { state: "no_permission", unit: null });
    await user.click(inGallery(/^Sobra do mês/));
    expect(await within(gallery()).findByText("Sem permissão para ver este dado.")).toBeInTheDocument();
  });

  it("offers a new try after a failure", async () => {
    const { fake, user } = await openGallery();
    fake.fail("chart", { status: 500, code: "internal", message: "Erro interno.", times: 1 });
    await user.click(inGallery(/^Sobra do mês/));
    expect(await within(gallery()).findByText("Não foi possível calcular.")).toBeInTheDocument();
    await user.click(inGallery("Tentar de novo"));
    await waitFor(() => expect(gallery()).toHaveTextContent("em andamento"));
    expect(fake.callsTo("chart")).toHaveLength(2);
  });

  it("shows under the choice why the server refuses it, and draws another one", async () => {
    const { fake, user } = await openGallery();
    const refusal = "Produto inválido.";
    fake.fail("chart", { status: 422, code: "invalid", message: refusal, field: "card/ready/options/product_id", times: 1 });
    await user.click(inGallery(/^Estoque por mês/));
    await choose(user, "Produto", "Milho");
    const select = within(gallery()).getByRole("combobox", { name: "Produto" });
    await waitFor(() => expect(select).toHaveAccessibleDescription(refusal));
    expect(within(gallery()).queryByRole("button", { name: "Tentar de novo" })).not.toBeInTheDocument();
    await user.click(inGallery("Adicionar"));
    expect(select).toHaveFocus();
    expect(screen.getByRole("button", { name: "Salvar" })).toBeDisabled();
    await choose(user, "Produto", "Soja");
    await waitFor(() => expect(gallery()).toHaveTextContent("em andamento"));
    expect(screen.queryByText(refusal)).not.toBeInTheDocument();
  });

  it("says why a chart with no choice is refused, and adds nothing", async () => {
    const { fake, user } = await openGallery();
    fake.fail("chart", { status: 422, code: "invalid", message: HEAVY_TEXT, field: "cards" });
    await user.click(inGallery(/^Sobra do mês/));
    expect(await within(gallery()).findByRole("alert")).toHaveTextContent(HEAVY_TEXT);
    expect(inGallery("Adicionar")).toHaveAccessibleDescription(HEAVY_TEXT);
    await user.click(inGallery("Adicionar"));
    expect(screen.getByRole("button", { name: "Salvar" })).toBeDisabled();
    await user.click(inGallery("Voltar"));
    await waitFor(() => expect(inGallery(/^Sobra do mês/)).toHaveFocus());
  });

  it("draws only the chart that is open when another was left before its answer", async () => {
    const { fake, user } = await openGallery();
    const release = fake.hold("chart");
    await user.click(inGallery(/^Sobra do mês/));
    await waitFor(() => expect(fake.callsTo("chart")).toHaveLength(1));
    await user.click(inGallery("Voltar"));
    await user.click(inGallery(/^Despesas por mês/));
    await waitFor(() => expect(fake.callsTo("chart")).toHaveLength(2));
    await act(async () => release());
    const drawn = within(gallery()).getByRole("region", { name: "Despesas por mês" });
    await waitFor(() => expect(drawn).toHaveTextContent("Sem os gastos com pessoal"));
    expect(gallery()).not.toHaveTextContent("Não é o lucro.");
    expect(screen.queryByRole("region", { name: LEFT })).not.toBeInTheDocument();
  });

  it("leaves an edit already started as it was", async () => {
    const { user } = await openGallery();
    const titles = () => within(grid()).getAllByRole("heading", { level: 3 }).map(({ textContent }) => textContent);
    await user.click(inGallery(/^A receber em aberto/));
    expect(titles()).toEqual(["Saldo", "A receber em aberto"]);
    await user.click(inGallery(/^Sobra do mês/));
    await user.click(inGallery("Voltar"));
    expect(titles()).toEqual(["Saldo", "A receber em aberto"]);
    expect(screen.getByRole("button", { name: "Salvar" })).toBeEnabled();
    await user.click(screen.getByRole("button", { name: "Desfazer" }));
    expect(titles()).toEqual(["Saldo"]);
    expect(screen.getByRole("button", { name: "Salvar" })).toBeDisabled();
  });

  it("tries once more by itself when the dashboard is busy, and then says so", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const { fake, user } = await openGallery(undefined, userEvent.setup({ advanceTimers: vi.advanceTimersByTime }));
    fake.fail("chart", { status: 503, code: "busy", message: "Ocupado." });
    await user.click(inGallery(/^Sobra do mês/));
    await waitFor(() => expect(fake.callsTo("chart")).toHaveLength(1));
    await act(() => vi.advanceTimersByTimeAsync(2_100));
    expect(await within(gallery()).findByText("O dashboard está ocupado. Tente de novo em instantes.")).toBeInTheDocument();
    expect(fake.callsTo("chart")).toHaveLength(2);
  });

  it("adds nothing when the dashboard gets full with the preview open, and says why", async () => {
    const fake = fakeDashboard(Array.from({ length: 24 }, (_, index) => aCard(index + 1, { title: `Número ${index + 1}` })));
    fake.catalog = catalogWithCharts();
    renderInCompany(<DashboardPage />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Editar" }));
    await user.click(await screen.findByRole("button", { name: "Ações do card Número 24" }));
    await user.click(await screen.findByRole("button", { name: "Remover" }));
    await user.click(screen.getByRole("button", { name: "Adicionar" }));
    await user.click(await within(gallery()).findByRole("button", { name: /^Sobra do mês/ }));
    await user.click(screen.getByRole("button", { name: "Desfazer" }));
    const full = "O dashboard tem o máximo de 24 cards. Remova um para adicionar outro.";
    expect(inGallery("Adicionar")).toHaveAttribute("aria-disabled", "true");
    expect(inGallery("Adicionar")).toHaveAccessibleDescription(full);
    await user.click(inGallery("Adicionar"));
    expect(within(grid()).queryByRole("region", { name: LEFT })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Salvar" })).toBeDisabled();
  });

  it("works on the phone, where the chart goes to the end", async () => {
    setViewportWidth(390);
    const { user } = await openGallery();
    await user.click(inGallery(/^Sobra do mês/));
    await user.click(inGallery("Adicionar"));
    expect(screen.getByText(`${LEFT}, 2 de 2`)).toHaveAttribute("role", "status");
  });
});
