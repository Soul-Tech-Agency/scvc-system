import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast, Toaster } from "sonner";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { CompanySwitcher } from "@/components/shared/company-switcher";
import { seriousAxeViolations } from "@/test/axe";
import { fakeNavigation } from "@/test/browser-navigation";
import { giveUpAndPress, neverFinishLeaving } from "@/test/leaving-layers";
import { resetNavigation, router } from "@/test/navigation";
import { CREATE_COMPANY_PATH, REMOVED_COMPANIES_PATH } from "@/lib/routes";
import { aCompany } from "@/test/factories";
import { renderInCompany } from "@/test/render";

import type { LayoutCard, LayoutInput } from "../api/types";
import { aChartCard } from "../test/chart-factories";
import { aCard, anUnsupportedCard, BALANCE, cardId, IDS } from "../test/dashboard-factories";
import { fakeDashboard, HEAVY_TEXT } from "../test/dashboard-server";
import { fakeView } from "../test/view";
import { DashboardPage } from "./dashboard-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const OLD = (): LayoutCard[] => [
  aCard(1, { title: "Saldo" }),
  aCard(2, { title: "A receber", width: 2, format: "integer" }),
  anUnsupportedCard(3),
];
const UNKNOWN = "Vendas por mês";

const button = (name: string) => screen.getByRole("button", { name });
const handle = (title: string) => button(`Mover: ${title}`);
const card = (title: string) => screen.getByRole("region", { name: title });
const titles = () => screen.getAllByRole("heading", { level: 3 }).map((heading) => heading.textContent);
const gridOf = (body: unknown) => (body as LayoutInput).cards.map(({ id, grid }) => [id, grid]);

async function edit(cards = OLD()) {
  const fake = fakeDashboard(cards);
  renderInCompany(
    <>
      <a href="/contratos">Contratos</a>
      <DashboardPage />
      <Toaster />
    </>,
  );
  const user = userEvent.setup();
  await user.click(await screen.findByRole("button", { name: "Editar" }));
  await screen.findByRole("button", { name: "Salvar" });
  return { fake, user };
}

async function hold(user: ReturnType<typeof userEvent.setup>, title: string, keys: string) {
  handle(title).focus();
  await user.keyboard(`{Enter}${keys}`);
}

beforeEach(() => {
  toast.dismiss();
  resetNavigation();
  fakeView();
});

describe("Editar", () => {
  it("keeps the values, takes the menus and links away, and writes nothing", async () => {
    const { fake, user } = await edit([...OLD(), aCard(4, { title: "Estoque", formula: { metric: "inventory.stock", params: { product_id: IDS.corn } } })]);
    expect(await within(card("Saldo")).findByText("R$ 182.340,55")).toBeInTheDocument();
    expect(within(card("Saldo")).queryByRole("link")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Atualizar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Mais ações do dashboard" })).not.toBeInTheDocument();
    expect(button("Salvar")).toBeDisabled();
    expect(button("Desfazer")).toBeDisabled();
    expect(await seriousAxeViolations()).toEqual([]);
    await user.click(button("Cancelar"));
    await waitFor(() => expect(button("Editar")).toHaveFocus());
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(fake.callsTo("save")).toHaveLength(0);
  });

  it("offers no new try of a card that failed", async () => {
    const fake = fakeDashboard(OLD(), { [cardId(1)]: { state: "failed", value: null, unit: null } });
    renderInCompany(<DashboardPage />);
    expect(await screen.findByRole("button", { name: "Tentar de novo: Saldo" })).toBeInTheDocument();
    await userEvent.click(button("Editar"));
    await screen.findByRole("button", { name: "Salvar" });
    expect(screen.queryByRole("button", { name: "Tentar de novo: Saldo" })).not.toBeInTheDocument();
    expect(fake.callsTo("preview")).toHaveLength(0);
  });

  it("moves and resizes by keyboard, announces each step, and saves everything once", async () => {
    const { fake, user } = await edit();
    const reads = fake.callsTo("values").length;
    await hold(user, "Saldo", "");
    expect(handle("Saldo")).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByText("Saldo, coluna 1, linha 1, 4 por 2")).toHaveAttribute("role", "status");
    await user.keyboard("{ArrowDown}");
    expect(screen.getByText("Saldo, coluna 1, linha 2, 4 por 2")).toBeInTheDocument();
    expect(handle("Saldo")).toHaveFocus();
    await user.keyboard("{Shift>}{ArrowRight}{ArrowDown}{/Shift}");
    expect(screen.getByText("Saldo, coluna 1, linha 1, 5 por 3")).toBeInTheDocument();
    await user.keyboard("{Enter}");
    expect(handle("Saldo")).toHaveAttribute("aria-pressed", "false");
    expect(handle("Saldo")).toHaveFocus();
    expect(fake.callsTo("save")).toHaveLength(0);
    const order = titles();

    await user.click(button("Salvar"));
    await waitFor(() => expect(button("Editar")).toHaveFocus());
    const [call, ...others] = fake.callsTo("save");
    expect(others).toEqual([]);
    const { version, cards } = call.body as LayoutInput;
    expect(version).toBe(3);
    for (const stored of OLD()) {
      const sent = cards.find(({ id }) => id === stored.id);
      expect(sent).toMatchObject({ ...stored, grid: expect.any(Object) });
      expect(Object.keys(sent ?? {}).sort()).toEqual([...new Set([...Object.keys(stored), "grid"])].sort());
    }
    expect(cards.find(({ id }) => id === cardId(1))?.grid).toEqual({ x: 0, y: 0, w: 5, h: 3 });
    expect(cards.map(({ title }) => title)).toEqual(order);
    expect(titles()).toEqual(order);
    expect(fake.callsTo("values")).toHaveLength(reads);
  });

  it("puts the card back with Esc", async () => {
    const { user } = await edit();
    await hold(user, "Saldo", "{ArrowDown}{Escape}");
    expect(screen.getByText("Saldo, coluna 1, linha 1, 4 por 2")).toBeInTheDocument();
    expect(handle("Saldo")).toHaveAttribute("aria-pressed", "false");
    expect(handle("Saldo")).toHaveFocus();
    expect(button("Salvar")).toBeDisabled();
  });

  it("does nothing with the arrows before a card is taken", async () => {
    const { user } = await edit();
    handle("Saldo").focus();
    await user.keyboard("{ArrowDown}{Shift>}{ArrowRight}{/Shift}");
    expect(button("Salvar")).toBeDisabled();
  });

  it("moves and resizes with buttons, as one change, and gives the focus back", async () => {
    const { user } = await edit();
    const menu = "Ações do card Saldo";
    await user.click(button(menu));
    const panel = await screen.findByRole("dialog", { name: menu });
    expect(within(panel).getByRole("group", { name: "Mover" })).toBeInTheDocument();
    expect(within(panel).getByRole("button", { name: "Pequeno" })).toHaveAttribute("aria-pressed", "true");
    await user.click(within(panel).getByRole("button", { name: "Mover para a direita" }));
    expect(screen.getByText("Saldo, coluna 2, linha 1, 4 por 2")).toBeInTheDocument();
    await user.click(within(panel).getByRole("button", { name: "Largo" }));
    expect(screen.getByText("Saldo, coluna 1, linha 1, 12 por 2")).toBeInTheDocument();
    await user.click(within(panel).getByRole("button", { name: "Mais estreito" }));
    await user.click(within(panel).getByRole("button", { name: "Mais alto" }));
    expect(screen.getByText("Saldo, coluna 1, linha 1, 11 por 3")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(button(menu)).toHaveFocus());
    await user.click(button("Desfazer"));
    expect(screen.getByText("Saldo, coluna 1, linha 1, 4 por 2")).toBeInTheDocument();
    expect(button("Desfazer")).toBeDisabled();
    expect(button("Salvar")).toBeDisabled();
    await waitFor(() => expect(handle("Saldo")).toHaveFocus());
  });

  it("removes nothing with a key pressed while the card's panel is still leaving after Esc", async () => {
    const { user } = await edit();
    neverFinishLeaving();
    const menu = "Ações do card Saldo";
    await user.click(button(menu));
    const remove = within(await screen.findByRole("dialog", { name: menu })).getByRole("button", { name: "Remover" });
    act(() => remove.focus());

    await giveUpAndPress(remove, "{Enter}");

    expect(card("Saldo")).toBeInTheDocument();
    expect(button("Salvar")).toBeDisabled();
  });

  it("moves a card that this version doesn't know and keeps the rest of it", async () => {
    const { fake, user } = await edit();
    await hold(user, UNKNOWN, "{ArrowUp}{Enter}");
    await user.click(button("Salvar"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    const sent = (fake.callsTo("save")[0].body as LayoutInput).cards.find(({ id }) => id === cardId(3));
    expect(sent).toEqual({ ...anUnsupportedCard(3), grid: sent?.grid });
  });

  it.each([
    ["a chart", { ...aChartCard("money_in_and_out"), id: cardId(3), title: "Novo", width: 1 }, { w: 4, h: 3 }],
    ["a function it doesn't know", { ...aCard(3, { title: "Novo" }), formula: { fn: "median", args: [BALANCE] } }, { w: 3, h: 2 }],
  ])("saves %s without a place inside the limits of its kind", async (_, unknown, smallest) => {
    const { fake, user } = await edit([aCard(1, { title: "Saldo" }), unknown as LayoutCard]);
    await hold(user, "Novo", "{Shift>}{ArrowLeft}{ArrowLeft}{ArrowUp}{ArrowUp}{/Shift}{ArrowRight}{Enter}");
    await user.click(button("Salvar"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    const sent = (fake.callsTo("save")[0].body as LayoutInput).cards.find(({ id }) => id === cardId(3));
    expect(sent).toEqual({ ...unknown, grid: { x: 5, y: 0, ...smallest } });
  });

  it("drops the card when the focus leaves its handle", async () => {
    const { user } = await edit();
    await hold(user, "Saldo", "{ArrowDown}");
    await user.tab();
    expect(handle("Saldo")).toHaveAttribute("aria-pressed", "false");
    handle("Saldo").focus();
    await user.keyboard("{Escape}");
    expect(button("Salvar")).toBeEnabled();
    await user.click(button("Desfazer"));
    expect(screen.getByText("Saldo, coluna 1, linha 1, 4 por 2")).toBeInTheDocument();
  });

  it("shows the page without permission when the API refuses the save", async () => {
    const { fake, user } = await edit();
    await hold(user, "Saldo", "{ArrowDown}{Enter}");
    fake.fail("save", { status: 403, code: "forbidden", message: "Sem permissão." });
    await user.click(button("Salvar"));
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("asks before the changes are lost", async () => {
    const { fake, user } = await edit();
    await hold(user, "Saldo", "{ArrowDown}{Enter}");
    await user.click(button("Cancelar"));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    await user.click(within(dialog).getByRole("button", { name: "Voltar" }));
    expect(button("Salvar")).toBeEnabled();
    await user.click(button("Cancelar"));
    await user.click(await screen.findByRole("button", { name: "Descartar" }));
    expect(await screen.findByRole("button", { name: "Editar" })).toBeInTheDocument();
    expect(titles()).toEqual(["Saldo", "A receber", UNKNOWN]);
    expect(fake.callsTo("save")).toHaveLength(0);
  });

  it("asks before a link leaves the page, only with changes", async () => {
    const { user } = await edit();
    const leaves = () => !window.dispatchEvent(new Event("beforeunload", { cancelable: true }));
    expect(leaves()).toBe(false);
    await hold(user, "Saldo", "{ArrowDown}{Enter}");
    expect(leaves()).toBe(true);
    await user.click(screen.getByRole("link", { name: "Contratos" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(router.push).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole("button", { name: "Descartar" }));
    expect(router.push).toHaveBeenCalledWith("/contratos");
  });

  it("says that it is still saving, not that the changes will be lost, and saves them all the same", async () => {
    const { fake, user } = await edit();
    await hold(user, "Saldo", "{ArrowDown}{Enter}");
    const release = fake.hold("save");
    await user.click(button("Salvar"));
    await user.click(screen.getByRole("link", { name: "Contratos" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Sair antes de terminar de salvar?" });
    expect(dialog).not.toHaveTextContent("não será salvo");
    await user.click(within(dialog).getByRole("button", { name: "Sair" }));
    expect(router.push).toHaveBeenCalledWith("/contratos");
    release();
    expect(await screen.findByRole("button", { name: "Editar" })).toBeInTheDocument();
    expect(fake.callsTo("save")).toHaveLength(1);
  });

  it("asks before the browser's Back leaves the page, only with changes", async () => {
    const navigation = fakeNavigation();
    const { user } = await edit();
    expect(navigation.back("before").defaultPrevented).toBe(false);
    await hold(user, "Saldo", "{ArrowDown}{Enter}");
    let held: Event | undefined;
    act(() => {
      held = navigation.back("before");
    });
    expect(held?.defaultPrevented).toBe(true);
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(navigation.traverseTo).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole("button", { name: "Descartar" }));
    expect(navigation.traverseTo).toHaveBeenCalledExactlyOnceWith("before");
  });

  it("asks before the company is switched, only with changes", async () => {
    fakeDashboard(OLD());
    const [active, other] = [aCompany(), aCompany({ id: "c2", name: "Outra companhia" })];
    const onChoose = vi.fn();
    renderInCompany(
      <>
        <CompanySwitcher companies={[active, other]} active={active} onChoose={onChoose} />
        <DashboardPage />
      </>,
    );
    const user = userEvent.setup();
    const choose = async () => {
      await user.click(screen.getByTitle(active.name));
      await user.click(await screen.findByRole("button", { name: /Outra companhia/ }));
    };
    await user.click(await screen.findByRole("button", { name: "Editar" }));
    await screen.findByRole("button", { name: "Salvar" });
    await hold(user, "Saldo", "{ArrowDown}{Enter}");
    await choose();
    let dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(onChoose).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole("button", { name: "Voltar" }));
    expect(button("Salvar")).toBeEnabled();
    await choose();
    dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    await user.click(within(dialog).getByRole("button", { name: "Descartar" }));
    expect(onChoose).toHaveBeenCalledExactlyOnceWith(other);

    await user.click(button("Cancelar"));
    await user.click(await screen.findByRole("button", { name: "Descartar" }));
    await screen.findByRole("button", { name: "Editar" });
    await choose();
    expect(onChoose).toHaveBeenCalledTimes(2);
  });

  it.each([
    ["Criar companhia", CREATE_COMPANY_PATH],
    ["Companhias removidas", REMOVED_COMPANIES_PATH],
  ])("asks before %s leaves the page", async (name, path) => {
    fakeDashboard(OLD());
    renderInCompany(
      <>
        <CompanySwitcher companies={[aCompany()]} active={aCompany()} onChoose={vi.fn()} showRemoved />
        <DashboardPage />
      </>,
    );
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Editar" }));
    await screen.findByRole("button", { name: "Salvar" });
    await hold(user, "Saldo", "{ArrowDown}{Enter}");
    await user.click(screen.getByTitle(aCompany().name));
    await user.click(await screen.findByRole("button", { name }));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(router.push).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole("button", { name: "Descartar" }));
    expect(router.push).toHaveBeenCalledExactlyOnceWith(path);
  });

  it("overwrites nothing when another tab saved first, and keeps the edit to be consulted", async () => {
    const { fake, user } = await edit();
    await hold(user, "Saldo", "{ArrowDown}{Enter}");
    const other = [aCard(9, { title: "De outra aba" })];
    fake.dashboard = { version: 8, cards: other };
    await user.click(button("Salvar"));
    const dialog = await screen.findByRole("alertdialog", { name: "O dashboard foi alterado em outra tela" });
    expect(dialog).toHaveTextContent("Se você recarregar, esta edição será perdida.");
    await user.click(within(dialog).getByRole("button", { name: "Voltar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(titles()).toContain("Saldo");
    await waitFor(() => expect(button("Salvar")).toHaveFocus());
    expect(fake.dashboard.cards).toEqual(other);

    await user.click(button("Salvar"));
    await user.click(await screen.findByRole("button", { name: "Recarregar" }));
    await waitFor(() => expect(titles()).toEqual(["De outra aba"]));
    expect(button("Editar")).toBeInTheDocument();
    expect(fake.dashboard.cards).toEqual(other);
  });

  it("keeps the edit when the save fails, and tries again", async () => {
    const { fake, user } = await edit();
    await hold(user, "Saldo", "{ArrowDown}{Enter}");
    fake.fail("save", { status: 500, code: "internal", message: "Erro interno.", times: 1 });
    await user.click(button("Salvar"));
    await user.click(await screen.findByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("button", { name: "Editar" })).toBeInTheDocument();
    const [first, second] = fake.callsTo("save");
    expect(gridOf(second.body)).toEqual(gridOf(first.body));
  });

  it("shows why the server refused, without a new try", async () => {
    const { fake, user } = await edit();
    await hold(user, "Saldo", "{ArrowDown}{Enter}");
    fake.fail("save", { status: 422, code: "invalid", message: HEAVY_TEXT });
    await user.click(button("Salvar"));
    expect(await screen.findByRole("alert")).toHaveTextContent(HEAVY_TEXT);
    expect(screen.queryByRole("button", { name: "Tentar de novo" })).not.toBeInTheDocument();
    expect(button("Salvar")).toBeEnabled();
  });
});
