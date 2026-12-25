import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";

import type { Card, LayoutCard, LayoutInput } from "../api/types";
import { aCard, anUnsupportedCard, cardId } from "../test/dashboard-factories";
import { fakeDashboard } from "../test/dashboard-server";
import { DashboardPage } from "./dashboard-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const UNKNOWN = "Vendas por mês";
const PLACED = (): LayoutCard[] => [
  aCard(1, { title: "Saldo", grid: { x: 0, y: 0, w: 4, h: 2 } }),
  aCard(2, { title: "A pagar", grid: { x: 4, y: 0, w: 8, h: 3 } }),
  { ...anUnsupportedCard(3), grid: { x: 0, y: 3, w: 12, h: 2 } },
];

const button = (name: string | RegExp) => screen.getByRole("button", { name });
const titles = () =>
  screen.getAllByRole("region").flatMap(({ dataset }) => (dataset.cardId ? [dataset.cardId.slice(-2)] : []));
const saved = (fake: ReturnType<typeof fakeDashboard>, index = 0) => fake.callsTo("save")[index].body as LayoutInput;
const places = (cards: readonly { id: string; grid?: unknown }[]) => Object.fromEntries(cards.map(({ id, grid }) => [id, grid]));

function open(cards = PLACED(), width = 390) {
  setViewportWidth(width);
  const fake = fakeDashboard(cards);
  const view = renderInCompany(<DashboardPage />);
  return { fake, user: userEvent.setup(), view };
}

async function edit(cards = PLACED()) {
  const opened = open(cards);
  await opened.user.click(await screen.findByRole("button", { name: "Editar" }));
  await screen.findByRole("button", { name: "Salvar" });
  return opened;
}

function widen(width: number) {
  act(() => {
    setViewportWidth(width);
    window.dispatchEvent(new Event("resize"));
  });
}

async function remove(user: ReturnType<typeof userEvent.setup>, title: string) {
  await user.click(button(`Ações do card ${title}`));
  await user.click(await screen.findByRole("button", { name: "Remover" }));
}

beforeEach(() => resetNavigation());
afterEach(() => {
  vi.restoreAllMocks();
  setViewportWidth(1024);
});

describe("Editar on the phone", () => {
  it("changes only the phone's order, and leaves every place of the computer as it was", async () => {
    const { fake, user, view } = await edit();
    expect(screen.getByText("O tamanho se muda no computador.")).toBeInTheDocument();
    expect(button("Subir o card Saldo")).toBeDisabled();
    expect(button(`Descer o card ${UNKNOWN}`)).toBeDisabled();
    const scrolled = vi.spyOn(Element.prototype, "scrollIntoView");
    await user.click(button(`Subir o card ${UNKNOWN}`));
    expect(button(`Subir o card ${UNKNOWN}`)).toHaveFocus();
    expect(scrolled.mock.contexts.at(-1)).toBe(screen.getByRole("region", { name: UNKNOWN }));
    expect(screen.getByText(`${UNKNOWN} movido para a posição 2 de 3.`)).toHaveAttribute("role", "status");
    await user.keyboard("{Enter}");
    expect(button(`Descer o card ${UNKNOWN}`)).toHaveFocus();
    expect(titles()).toEqual(["03", "01", "02"]);
    expect(await seriousAxeViolations()).toEqual([]);
    expect(fake.callsTo("save")).toHaveLength(0);

    await user.click(button("Salvar"));
    await waitFor(() => expect(button("Editar")).toHaveFocus());
    const [one, two, three] = PLACED();
    expect(saved(fake)).toEqual({
      version: 3,
      cards: [{ ...one, phone: 1 }, { ...two, phone: 2 }, { ...three, phone: 0 }],
    });
    expect(titles()).toEqual(["03", "01", "02"]);
    expect(fake.callsTo("values")).toHaveLength(1);

    view.unmount();
    setViewportWidth(1440);
    renderInCompany(<DashboardPage />);
    await screen.findByRole("region", { name: "Saldo" });
    expect(titles()).toEqual(["01", "02", "03"]);
  });

  it("keeps on the grid the places that cards of release 1 already have on the screen", async () => {
    const { fake, user } = await edit([aCard(1, { title: "Saldo" }), aCard(2, { title: "Largo", width: 3 })]);
    await user.click(button("Descer o card Saldo"));
    await user.click(button("Salvar"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(places(saved(fake).cards)).toEqual({
      [cardId(1)]: { x: 0, y: 0, w: 4, h: 2 },
      [cardId(2)]: { x: 0, y: 2, w: 12, h: 2 },
    });
  });

  it("leaves nothing to save, and no order of its own, when a card goes back to its position", async () => {
    const { user } = await edit();
    await user.click(button("Descer o card Saldo"));
    expect(button("Salvar")).toBeEnabled();
    await user.click(button("Subir o card Saldo"));
    expect(button("Salvar")).toBeDisabled();
    expect(button("Desfazer")).toBeDisabled();
  });

  it("follows the grid until the order is changed on the phone, and then no longer", async () => {
    const [one, two, three] = PLACED();
    const { fake, user, view } = await edit([{ ...one, grid: { x: 0, y: 5, w: 4, h: 2 } } as LayoutCard, two, three]);
    expect(titles()).toEqual(["02", "03", "01"]);
    await user.click(button("Subir o card Saldo"));
    await user.click(button("Salvar"));
    await waitFor(() => expect(button("Editar")).toHaveFocus());
    expect(saved(fake).cards.map(({ id, phone }) => [id, phone])).toEqual([
      [cardId(2), 0],
      [cardId(3), 2],
      [cardId(1), 1],
    ]);
    view.unmount();
    const phones: Record<string, number> = { [cardId(1)]: 1, [cardId(2)]: 0, [cardId(3)]: 2 };
    open(PLACED().map((card) => ({ ...card, phone: phones[card.id] })));
    await screen.findByRole("region", { name: "Saldo" });
    expect(titles()).toEqual(["02", "01", "03"]);
  });

  it("undoes the order one step at a time", async () => {
    const { user } = await edit();
    await user.click(button("Descer o card Saldo"));
    await user.click(button("Descer o card Saldo"));
    expect(titles()).toEqual(["02", "03", "01"]);
    await user.click(button("Desfazer"));
    expect(titles()).toEqual(["02", "01", "03"]);
    await user.click(button("Desfazer"));
    expect(titles()).toEqual(["01", "02", "03"]);
    expect(button("Salvar")).toBeDisabled();
  });

  it("keeps the edit when the window crosses 1024 px, with the order of each width", async () => {
    const { fake, user } = await edit();
    await user.click(button("Descer o card Saldo"));
    widen(1440);
    expect(titles()).toEqual(["01", "02", "03"]);
    expect(screen.queryByRole("button", { name: "Descer o card Saldo" })).not.toBeInTheDocument();
    button("Mover: A pagar").focus();
    await user.keyboard("{Enter}{ArrowDown}{Enter}");
    widen(390);
    expect(titles()).toEqual(["02", "01", "03"]);
    await user.click(button("Salvar"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    const { cards } = saved(fake);
    expect(Object.fromEntries(cards.map(({ id, phone }) => [id, phone]))).toEqual({
      [cardId(1)]: 1,
      [cardId(2)]: 0,
      [cardId(3)]: 2,
    });
    expect(places(cards)[cardId(2)]).not.toEqual({ x: 4, y: 0, w: 8, h: 3 });
  });

  it("keeps last a card added after the phone got an order of its own", async () => {
    const phones = [1, 2, 0];
    const { fake, user } = await edit(PLACED().map((card, index) => ({ ...card, phone: phones[index] })));
    await user.click(button("Adicionar"));
    await user.click(await screen.findByRole("button", { name: /^A receber em aberto/ }));
    expect(titles().slice(0, 3)).toEqual(["03", "01", "02"]);
    expect(screen.getByText("A receber em aberto, 4 de 4")).toHaveAttribute("role", "status");
    await user.click(button("Salvar"));
    await waitFor(() => expect(button("Editar")).toHaveFocus());
    expect(saved(fake).cards.map(({ phone }) => phone)).toEqual([1, 2, 0, undefined]);
    expect(titles().slice(0, 3)).toEqual(["03", "01", "02"]);
  });

  it("keeps the order left by a removal when only some cards have one", async () => {
    const [one, two, three] = PLACED();
    const { fake, user } = await edit([one, { ...two, phone: 1 }, { ...three, phone: 0 }]);
    expect(titles()).toEqual(["03", "02", "01"]);
    await remove(user, UNKNOWN);
    await user.click(button("Salvar"));
    await waitFor(() => expect(button("Editar")).toHaveFocus());
    expect(saved(fake).cards).toEqual([one, { ...two, phone: 1 }]);
    expect(titles()).toEqual(["02", "01"]);
  });

  it("puts last a card that the computer added on top", async () => {
    const [one, two, three] = PLACED();
    open([
      aCard(4, { title: "Novo", grid: { x: 0, y: 0, w: 12, h: 2 } }),
      { ...one, phone: 2, grid: { x: 0, y: 2, w: 4, h: 2 } } as LayoutCard,
      { ...two, phone: 1, grid: { x: 4, y: 2, w: 8, h: 3 } } as LayoutCard,
      { ...three, phone: 0, grid: { x: 0, y: 5, w: 12, h: 2 } } as LayoutCard,
    ]);
    await screen.findByRole("region", { name: "Novo" });
    expect(titles()).toEqual(["03", "02", "01", "04"]);
  });

  it("adds at the end of the grid without an order of its own, and says the position", async () => {
    const { fake, user } = await edit();
    await user.click(button("Adicionar"));
    await user.click(await screen.findByRole("button", { name: /^A receber em aberto/ }));
    expect(screen.getByText("A receber em aberto, 4 de 4")).toHaveAttribute("role", "status");
    await user.click(button("Salvar"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    const { cards } = saved(fake);
    expect(places(cards.slice(0, 3))).toEqual(places(PLACED()));
    expect(cards[3]).toMatchObject({ title: "A receber em aberto", grid: { x: 0, y: 5, w: 4, h: 2 } });
    expect(cards.filter((card) => "phone" in card)).toEqual([]);
  });

  it("changes a card in its panel, and gives the focus back to its menu", async () => {
    const { fake, user } = await edit();
    await user.click(button("Ações do card Saldo"));
    await user.click(await screen.findByRole("button", { name: "Detalhes do número" }));
    const title = await screen.findByRole("textbox", { name: "Título" });
    await user.type(title, " geral");
    await user.click(button("Fechar"));
    await waitFor(() => expect(button("Ações do card Saldo geral")).toHaveFocus());
    await user.click(button("Salvar"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(saved(fake).cards[0].title).toBe("Saldo geral");
  });

  it("removes a card, also of a newer version, only when the edit is saved", async () => {
    const { fake, user } = await edit();
    await remove(user, "Saldo");
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    await waitFor(() => expect(button("Ações do card A pagar")).toHaveFocus());
    expect(screen.getByText("2 de 24 cards")).toHaveAttribute("role", "status");
    await user.click(button("Desfazer"));
    expect(titles()).toEqual(["01", "02", "03"]);
    await remove(user, UNKNOWN);
    await waitFor(() => expect(button("Adicionar")).toHaveFocus());
    expect(fake.callsTo("save")).toHaveLength(0);

    await user.click(button("Salvar"));
    await screen.findByRole("button", { name: "Editar" });
    expect(saved(fake)).toEqual({ version: 3, cards: PLACED().slice(0, 2), remove_unsupported: [cardId(3)] });
    expect(titles()).toEqual(["01", "02"]);
  });

  it("names who uses a card before removing it, and shows there that it was removed", async () => {
    const user2 = aCard(4, { title: "Dobro", formula: { op: "mul", args: [{ card: cardId(1) }, { const: "2" }] } });
    const { fake, user } = await edit([...PLACED(), user2]);
    await remove(user, "Saldo");
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o card Saldo?" });
    expect(dialog).toHaveTextContent("Ele sai do seu dashboard. 1 card usa este na fórmula e vai parar de mostrar o valor: Dobro.");
    expect(dialog).not.toHaveTextContent("Esta ação não pode ser desfeita.");
    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(button("Ações do card Saldo")).toHaveFocus());
    await remove(user, "Saldo");
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(button("Ações do card A pagar")).toHaveFocus());
    expect(screen.getByRole("region", { name: "Dobro" })).toHaveTextContent("O card usado nesta fórmula foi removido.");
    expect(fake.callsTo("preview")).toHaveLength(0);
    await user.click(button("Salvar"));
    await waitFor(() => expect(fake.callsTo("values")).toHaveLength(2));
  });

  it("says that the ready-made dashboard comes back before the last card is removed", async () => {
    const { fake, user } = await edit([aCard(1, { title: "Saldo" })]);
    await remove(user, "Saldo");
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o card Saldo?" });
    expect(dialog).toHaveTextContent("Este é o último card. Na próxima vez que você abrir, o dashboard pronto volta.");
    await user.click(within(dialog).getByRole("button", { name: "Remover" }));
    await user.click(button("Salvar"));
    const empty = await screen.findByRole("heading", { name: "Na próxima vez que você abrir, o dashboard pronto volta." });
    await waitFor(() => expect(empty).toHaveFocus());
    expect((saved(fake).cards as Card[]).length).toBe(0);
    expect(fake.callsTo("suggest")).toHaveLength(0);
  });

  it("asks to reload when the server kept a card that was removed", async () => {
    const chart = { id: cardId(3), kind: "chart", title: UNKNOWN, width: 2 } as unknown as LayoutCard;
    const { fake, user } = await edit([aCard(1, { title: "Saldo" }), chart]);
    fake.dashboard = { version: 3, cards: [aCard(1, { title: "Saldo" }), anUnsupportedCard(3)] };
    await remove(user, UNKNOWN);
    await user.click(button("Salvar"));
    expect(await screen.findByRole("alertdialog", { name: "O dashboard foi alterado em outra tela" })).toBeInTheDocument();
  });

  it("offers the size and the drag only on the computer, and the order only on the phone", async () => {
    const { user } = await edit();
    expect(button("Mover: Saldo")).toHaveClass("max-lg:hidden");
    await user.click(button("Ações do card Saldo"));
    expect(await screen.findByRole("group", { name: "Tamanho" })).toHaveClass("max-lg:hidden");
    expect(screen.getByRole("group", { name: "Mover" })).toHaveClass("max-lg:hidden");
    await user.keyboard("{Escape}");
    expect(button("Descer o card Saldo")).toBeInTheDocument();
    widen(1024);
    expect(screen.queryByRole("button", { name: /^(Subir|Descer) o card/ })).not.toBeInTheDocument();
  });
});
