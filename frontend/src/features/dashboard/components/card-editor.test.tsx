import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { toast, Toaster } from "sonner";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { fakeNavigation } from "@/test/browser-navigation";
import { resetNavigation, router } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import type { Card, Formula, MetricLeaf } from "../api/types";
import { takeCardFocus } from "../lib/focus-card";
import {
  aCard,
  aCatalog,
  anUnsupportedCard,
  BALANCE,
  cardId,
  IDS,
  PAYABLE,
  RECEIVABLE,
  UNKNOWN_VALUES,
} from "../test/dashboard-factories";
import { CONFLICT_TEXT, fakeDashboard, HEAVY_TEXT } from "../test/dashboard-server";
import { randomTrees } from "../test/random-trees";
import { CardEditor } from "./card-editor";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

type User = ReturnType<typeof userEvent.setup>;

const USER_ID = "01960000-0000-7000-8000-000000000001";
const STOCK: Formula = {
  metric: "inventory.stock",
  params: { product_id: IDS.soy, harvest: "current", owner: "company", unit: "sc" },
};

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

const button = (name: string | RegExp) => screen.getByRole("button", { name });
const title = () => screen.getByRole("textbox", { name: "Título" });
const formula = () => screen.getByRole("textbox", { name: "Fórmula" });
const findFormula = () => screen.findByRole("textbox", { name: "Fórmula" });
const preview = () => screen.getByRole("region", { name: "Prévia do card" });
const paste = (text: string) =>
  fireEvent.paste(formula(), {
    clipboardData: { getData: (type: string) => (type === "text/plain" ? text : ""), types: ["text/plain"], files: [], items: [] },
  });
const undo = () => fireEvent.keyDown(formula(), { key: "z", ctrlKey: true });

async function pick(user: User, control: HTMLElement, option: string | RegExp) {
  await user.click(control);
  await user.click(await screen.findByRole("option", { name: option }));
}

const savedCards = (fake: ReturnType<typeof fakeDashboard>, call = 0) =>
  (fake.callsTo("save")[call].body as { version: number; cards: Card[] }).cards;

beforeAll(() => {
  Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => new DOMRect();
});

beforeEach(() => {
  toast.dismiss();
  resetNavigation();
  takeCardFocus();
});

describe("a new card", () => {
  it("is made with one choice, previewed and saved at the end", async () => {
    const fake = fakeDashboard([aCard(1)]);
    const { user } = open();
    await waitFor(() => expect(formula()).toHaveFocus());
    expect(preview()).toHaveTextContent("Preencha o que falta para ver o resultado.");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);

    await pick(user, button("Número"), "Saldo das contas R$");
    expect(title()).toHaveValue("Saldo das contas");
    expect(await within(preview()).findByText("R$ 182.340,55")).toBeInTheDocument();
    expect(await screen.findByText("Prévia: R$ 182.340,55")).toHaveAttribute("role", "status");
    expect(screen.getByText("Há alterações não salvas")).toBeInTheDocument();
    expect(fake.callsTo("preview")).toHaveLength(1);
    expect(fake.callsTo("values")).toHaveLength(0);

    await user.click(screen.getByRole("radio", { name: "Médio" }));
    await user.click(button("Salvar card"));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/painel"));
    const cards = savedCards(fake);
    expect(cards).toHaveLength(2);
    expect(cards[1]).toMatchObject({ kind: "number", title: "Saldo das contas", width: 2, format: "auto", formula: BALANCE });
    expect(takeCardFocus()).toBe(cards[1].id);
    expect(await screen.findByText("Card salvo.")).toBeInTheDocument();
    expect(window.sessionStorage).toHaveLength(0);
  });

  it("asks for the product and the harvest, and names the card after them", async () => {
    fakeDashboard();
    const { user } = open();
    await findFormula();
    await pick(user, button("Número"), /^Estoque/);
    await user.click(await screen.findByRole("option", { name: /^Milho/ }));
    await user.click(await screen.findByRole("option", { name: /^Milho 2026\/27/ }));
    expect(title()).toHaveValue("Estoque · Milho · Milho 2026/27");
  });

  it("is not saved without a formula, and says so at the bar", async () => {
    const fake = fakeDashboard();
    const { user } = open();
    await user.type(await screen.findByRole("textbox", { name: "Título" }), "Caixa");
    await user.click(button("Salvar card"));
    expect(await screen.findByText("Falta um número depois de =.")).toBeInTheDocument();
    await waitFor(() => expect(formula()).toHaveFocus());
    expect(screen.getByText("Corrija os campos marcados.")).toHaveAttribute("role", "status");
    expect(fake.callsTo("save")).toHaveLength(0);
  });

  it("does not pass the limit of cards", async () => {
    const fake = fakeDashboard(Array.from({ length: 24 }, (_, index) => aCard(index + 1)));
    const { user } = open();
    await findFormula();
    await pick(user, button("Número"), "Saldo das contas R$");
    await user.click(button("Salvar card"));
    expect(await screen.findByText(/O dashboard tem o máximo de 24 cards/)).toBeInTheDocument();
    expect(fake.callsTo("save")).toHaveLength(0);
  });
});

const stockOf = (product_id: string): MetricLeaf => ({
  metric: "inventory.stock",
  params: { product_id, harvest: "current", owner: "company", unit: "sc" },
});
const byHarvest = (metric: string): MetricLeaf => ({ metric, params: { product_id: IDS.soy, harvest: "current" } });
const READY_MADE: [string, Formula][] = [
  ["Saldo das contas", BALANCE],
  ["A receber em aberto", RECEIVABLE],
  ["A pagar em aberto", PAYABLE],
  ["Caixa projetado", { op: "sub", args: [{ op: "add", args: [BALANCE, RECEIVABLE] }, PAYABLE] }],
  ["Estoque", stockOf(IDS.corn)],
  ["Contratos: a entregar", byHarvest("finance.contracts_to_deliver")],
  ["Contratos: a receber", byHarvest("finance.contracts_to_receive")],
  ["Capacidade de recebimento", { metric: "finance.receiving_capacity", params: { product_id: IDS.soy } }],
  ["Preço médio de compra", byHarvest("finance.average_purchase_price")],
  ["Saldos negativos", { metric: "inventory.negative_count" }],
];
const FIGURES: Formula[] = [BALANCE, RECEIVABLE, PAYABLE, { ...stockOf(IDS.gone), params: { product_id: IDS.gone, season: "none" } }];

describe("a formula saved before", () => {
  async function saveAgain(stored: Formula, change: () => void) {
    const fake = fakeDashboard([aCard(1, { title: "Caixa", formula: stored })]);
    const { user, unmount } = open(cardId(1));
    await findFormula();
    change();
    fireEvent.change(title(), { target: { value: "Caixa novo" } });
    await user.click(button("Salvar card"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    const [saved] = savedCards(fake);
    unmount();
    return saved;
  }

  it.each(READY_MADE)("opens in the bar and is saved as it was: %s", async (_, stored) => {
    const expected = { ...aCard(1, { title: "Caixa novo" }), formula: stored };
    expect(await saveAgain(stored, () => {})).toEqual(expected);
    const changedAndBack = () => {
      paste("+1");
      undo();
    };
    expect(await saveAgain(stored, changedAndBack)).toEqual(expected);
  });

  it.each(randomTrees(80, 25, FIGURES).map((tree, index) => [index + 1, tree] as const))(
    "is saved as it was: generated formula %i",
    async (_, stored) => {
      expect((await saveAgain(stored, () => {})).formula).toEqual(stored);
    },
  );
});

describe("a formula with functions and other cards", () => {
  const CASH = aCard(1, { title: "Caixa" });
  const half: Formula = { op: "div", args: [{ card: CASH.id }, { const: "2" }] };

  it("is written, previewed and saved", async () => {
    const fake = fakeDashboard([CASH]);
    const { user } = open();
    await findFormula();
    paste("MÁXIMO([Card: Caixa];0)");
    expect(title()).toHaveValue("");
    expect(await within(preview()).findByText("R$ 182.340,55")).toBeInTheDocument();
    expect(preview()).toHaveTextContent("=MÁXIMO([Card: Caixa];0)");
    await user.type(title(), "Caixa ou zero");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(savedCards(fake)).toEqual([CASH, expect.objectContaining({ formula: { fn: "max", args: [{ card: CASH.id }, { const: "0" }] } })]);
  });

  it("does not leave the bar while the account would go in circles", async () => {
    const fake = fakeDashboard([CASH, aCard(2, { title: "Metade", formula: half })]);
    const { user } = open(cardId(1));
    await findFormula();
    paste("+[Card: Metade]");
    await user.click(button("Salvar card"));
    expect(await screen.findByText("Este card já usa Metade. Um não pode depender do outro.")).toBeInTheDocument();
    await waitFor(() => expect(formula()).toHaveFocus());
    expect(fake.callsTo("save")).toHaveLength(0);
  });

  it("tells two cards of the same title apart by their value", async () => {
    fakeDashboard([CASH, aCard(2, { title: "Caixa", formula: PAYABLE })], { [cardId(2)]: { value: "10.00" } });
    const { user } = open();
    await findFormula();
    await user.click(button("Número"));
    expect(await screen.findByRole("option", { name: /^Card: Caixa \(posição 2\) R\$\s10,00$/ })).toBeInTheDocument();
  });

  it("says that the card used was removed, also when it was removed while the form was open", async () => {
    const fake = fakeDashboard([CASH, aCard(2, { title: "Metade", formula: half })]);
    const { user } = open(cardId(2));
    expect(await within(await screen.findByRole("region", { name: "Prévia do card" })).findByText("R$ 182.340,55")).toBeInTheDocument();
    fake.dashboard = { version: 9, cards: [fake.dashboard.cards[1]] };
    await user.type(title(), " novo");
    await user.click(button("Salvar card"));
    await user.click(await screen.findByRole("button", { name: "Recarregar dashboard" }));
    expect(await within(await screen.findByRole("region", { name: "Prévia do card" })).findByText("O card usado nesta fórmula foi removido.")).toBeInTheDocument();
    expect(within(formula()).getByRole("img", { name: "Card: não encontrado" })).toBeInTheDocument();
    await user.click(button("Salvar card"));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/painel"));
    expect(savedCards(fake, 1)[0]).toMatchObject({ title: "Metade novo", formula: half });
  });
});

describe("the preview", () => {
  it("asks for what is missing while the formula can't be read, and comes back with it", async () => {
    fakeDashboard([aCard(1)]);
    open(cardId(1));
    await findFormula();
    expect(await within(preview()).findByText("R$ 182.340,55")).toBeInTheDocument();
    paste("+");
    expect(preview()).toHaveTextContent("Preencha o que falta para ver o resultado.");
    expect(preview()).not.toHaveTextContent("182.340,55");
    expect(preview()).not.toHaveAttribute("aria-busy");
    undo();
    expect(await within(preview()).findByText("R$ 182.340,55")).toBeInTheDocument();
  });

  it("ignores an answer that arrives after a newer question", async () => {
    const fake = fakeDashboard();
    fake.preview = (card) => ({ value: JSON.stringify(card?.formula) === JSON.stringify(BALANCE) ? "1.00" : "2.00" });
    open();
    await findFormula();
    const releaseFirst = fake.hold("preview");
    paste("[Saldo das contas]");
    await waitFor(() => expect(fake.callsTo("preview")).toHaveLength(1));
    const releaseSecond = fake.hold("preview");
    paste("*2");
    await waitFor(() => expect(fake.callsTo("preview")).toHaveLength(2));
    releaseSecond();
    expect(await within(preview()).findByText("R$ 2,00")).toBeInTheDocument();
    releaseFirst();
    await new Promise((resolve) => setTimeout(resolve, 100));
    expect(within(preview()).getByText("R$ 2,00")).toBeInTheDocument();
    expect(within(preview()).queryByText("R$ 1,00")).not.toBeInTheDocument();
  });
});

describe("the title", () => {
  it("stops following the card once it is typed, and can follow again", async () => {
    fakeDashboard();
    const { user } = open();
    await findFormula();
    paste("[Saldo das contas]");
    await user.clear(title());
    await user.type(title(), "Meu caixa");
    expect(screen.getByText("9/60")).toBeInTheDocument();
    undo();
    paste("[A pagar em aberto]");
    expect(title()).toHaveValue("Meu caixa");
    await user.click(button("Usar o título sugerido"));
    expect(title()).toHaveValue("A pagar em aberto");
    paste("+");
    expect(title()).toHaveValue("A pagar em aberto");
    paste("1");
    expect(title()).toHaveValue("");
  });

  it("loses its error when the suggestion fills it", async () => {
    fakeDashboard();
    const { user } = open();
    await findFormula();
    await user.click(button("Salvar card"));
    expect(await screen.findByText("Dê um título ao card.")).toBeInTheDocument();
    paste("[Saldo das contas]");
    expect(title()).toHaveValue("Saldo das contas");
    await waitFor(() => expect(screen.queryByText("Dê um título ao card.")).not.toBeInTheDocument());
    expect(title()).toBeValid();
  });

  it("refuses more than sixty characters", async () => {
    const fake = fakeDashboard([aCard(1)]);
    const { user } = open(cardId(1));
    await user.click(await screen.findByRole("textbox", { name: "Título" }));
    await user.paste("a".repeat(60));
    await user.click(button("Salvar card"));
    expect(await screen.findByText("O título pode ter até 60 caracteres.")).toBeInTheDocument();
    expect(fake.callsTo("save")).toHaveLength(0);
  });
});

describe("editing a card", () => {
  const cards = () => [aCard(1, { title: "Caixa" }), aCard(2, { title: "Outro", formula: PAYABLE })];

  it("opens filled, previews at once and keeps the place of the card", async () => {
    const fake = fakeDashboard(cards());
    const { user } = open(cardId(1));
    await waitFor(() => expect(title()).toHaveFocus());
    expect(title()).toHaveValue("Caixa");
    expect(await within(preview()).findByText("R$ 182.340,55")).toBeInTheDocument();
    await user.type(title(), " do mês");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(fake.callsTo("save")[0].body).toEqual({
      version: 3,
      cards: [{ ...cards()[0], title: "Caixa do mês" }, cards()[1]],
    });
  });

  it("says when the card does not exist", async () => {
    fakeDashboard(cards());
    open(cardId(9));
    expect(await screen.findByText("Card não encontrado")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar ao dashboard" })).toHaveAttribute("href", "/painel");
  });

  it("does not open a card of a newer version", async () => {
    fakeDashboard([...cards(), anUnsupportedCard(9)]);
    open(cardId(9));
    expect(await screen.findByText("Vendas por mês")).toBeInTheDocument();
    expect(screen.getByText(/Esta versão do sistema não mostra este card/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar card" })).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar ao dashboard" })).toHaveAttribute("href", "/painel");
  });

  it("saves beside a card of a newer version without changing it", async () => {
    const unsupported = anUnsupportedCard(9);
    const fake = fakeDashboard([unsupported, ...cards()]);
    const { user } = open(cardId(1));
    await user.type(await screen.findByRole("textbox", { name: "Título" }), " novo");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(savedCards(fake)).toEqual([unsupported, { ...cards()[0], title: "Caixa novo" }, cards()[1]]);
  });

  it("never saves over a card that a newer version changed elsewhere", async () => {
    const fake = fakeDashboard(cards());
    const { user } = open(cardId(1));
    await user.type(await screen.findByRole("textbox", { name: "Título" }), " novo");
    fake.dashboard = { version: 9, cards: [anUnsupportedCard(1), cards()[1]] };
    await user.click(button("Salvar card"));
    await user.click(await screen.findByRole("button", { name: "Recarregar dashboard" }));
    expect(await screen.findByText(/Esta versão do sistema não mostra este card/)).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar card" })).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Vendas por mês" })).toHaveFocus());
    expect(fake.callsTo("save")).toHaveLength(1);
  });

  it.each(UNKNOWN_VALUES)("keeps the form when the preview answers with %s", async (_, change) => {
    fakeDashboard(cards()).preview = () => change;
    open(cardId(1));
    const text = /Esta versão do sistema não mostra este card/;
    const shown = await within(await screen.findByRole("region", { name: "Prévia do card" })).findAllByText(text);
    expect(shown).toHaveLength(2);
    expect(title()).toHaveValue("Caixa");
    expect(button("Salvar card")).toBeEnabled();
  });

  it("keeps a measure the member lost and a product that is gone, marked in the bar", async () => {
    const lost: Formula = { metric: "finance.position_bought", params: { product_id: IDS.soy, harvest: "current" } };
    fakeDashboard([aCard(1, { formula: lost }), aCard(2, { formula: stockOf(IDS.gone) })]);
    const first = open(cardId(1));
    expect(within(await findFormula()).getByRole("img", { name: /^Comprado .* sem permissão$/ })).toBeInTheDocument();
    first.unmount();
    open(cardId(2));
    expect(within(await findFormula()).getByRole("img", { name: /^Estoque · não encontrado/ })).toBeInTheDocument();
  });

  it("asks before it throws away what was typed", async () => {
    fakeDashboard(cards());
    const { user } = open(cardId(1));
    await user.type(await screen.findByRole("textbox", { name: "Título" }), " novo");
    await user.keyboard("{Escape}");
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    await user.click(within(dialog).getByRole("button", { name: "Continuar editando" }));
    expect(router.push).not.toHaveBeenCalled();
    expect(title()).toHaveValue("Caixa novo");
    await user.click(button("Cancelar"));
    await user.click(await screen.findByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/painel"));
    expect(window.sessionStorage).toHaveLength(0);
  });

  it("asks before the browser's Back leaves, only with changes", async () => {
    const navigation = fakeNavigation();
    fakeDashboard(cards());
    const { user } = open(cardId(1));
    await screen.findByRole("textbox", { name: "Título" });
    expect(navigation.back("before").defaultPrevented).toBe(false);
    await user.type(title(), " novo");
    const pressBack = () => act(async () => void navigation.back("before"));
    await pressBack();
    await user.click(await screen.findByRole("button", { name: "Continuar editando" }));
    expect(title()).toHaveValue("Caixa novo");
    expect(navigation.traverseTo).not.toHaveBeenCalled();
    await pressBack();
    await user.click(await screen.findByRole("button", { name: "Descartar" }));
    expect(navigation.traverseTo).toHaveBeenCalledExactlyOnceWith("before");
    expect(router.push).not.toHaveBeenCalled();
    expect(window.sessionStorage).toHaveLength(0);
  });

  it("gives back what was typed after a reload", async () => {
    fakeDashboard(cards());
    const first = open(cardId(1));
    await first.user.type(await screen.findByRole("textbox", { name: "Título" }), " novo");
    first.unmount();
    open(cardId(1));
    expect(await screen.findByText("Recuperamos o que você digitou.")).toBeInTheDocument();
    expect(title()).toHaveValue("Caixa novo");
    expect(screen.getByText("Há alterações não salvas")).toBeInTheDocument();
  });

  it("gives back a formula that was not finished", async () => {
    const fake = fakeDashboard(cards());
    const first = open(cardId(1));
    await findFormula();
    paste("+[A receber em aberto]*");
    first.unmount();
    const { user } = open(cardId(1));
    expect(await screen.findByText("Recuperamos o que você digitou.")).toBeInTheDocument();
    expect(formula()).toHaveTextContent("=Saldo das contas+A receber em aberto*");
    await user.click(button("Salvar card"));
    expect(await screen.findByText("Falta um número depois de *.")).toBeInTheDocument();
    paste("2");
    expect(await within(preview()).findByText("R$ 182.340,55")).toBeInTheDocument();
    await user.click(button("Salvar card"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(1));
    expect(savedCards(fake)[0].formula).toEqual({ op: "add", args: [BALANCE, { op: "mul", args: [RECEIVABLE, { const: "2" }] }] });
  });

  it("reads the restored formula again, and never saves what it meant before", async () => {
    const used = aCard(2, { title: "Outro" });
    const fake = fakeDashboard([aCard(1, { title: "Caixa" }), used]);
    const first = open(cardId(1));
    await findFormula();
    paste("+[Card: Outro]");
    fireEvent.change(title(), { target: { value: "Caixa novo" } });
    first.unmount();
    const key = window.sessionStorage.key(0) ?? "";
    const stored = JSON.parse(window.sessionStorage.getItem(key) ?? "");
    expect(stored.values.formula.tree).toEqual({ op: "add", args: [BALANCE, { card: used.id }] });
    stored.values.formula.text = ["=[Saldo das contas]+[Card: Outro]"];
    window.sessionStorage.setItem(key, JSON.stringify(stored));
    fake.dashboard = { version: 4, cards: [aCard(1, { title: "Caixa" }), { ...used, title: "Renomeado" }] };
    const { user } = open(cardId(1));
    expect(await screen.findByText("Recuperamos o que você digitou.")).toBeInTheDocument();
    expect(title()).toHaveValue("Caixa novo");
    expect(preview()).toHaveTextContent("Preencha o que falta para ver o resultado.");
    await user.click(button("Salvar card"));
    expect(await screen.findByText(/^Não conheço “Card: Outro”/)).toBeInTheDocument();
    await waitFor(() => expect(formula()).toHaveFocus());
    expect(fake.callsTo("save")).toHaveLength(0);
  });

  it("keeps what was typed over a change made elsewhere", async () => {
    const fake = fakeDashboard(cards());
    const { user } = open(cardId(1));
    await user.type(await screen.findByRole("textbox", { name: "Título" }), " novo");
    const elsewhere = [aCard(5), ...cards()];
    fake.dashboard = { version: 9, cards: elsewhere };
    await user.click(button("Salvar card"));
    const dialog = await screen.findByRole("alertdialog", { name: "O dashboard foi alterado em outra tela" });
    expect(dialog).toHaveTextContent(CONFLICT_TEXT);
    await user.click(within(dialog).getByRole("button", { name: "Recarregar dashboard" }));
    const notice = await screen.findByText(/O que você digitou foi mantido/);
    await waitFor(() => expect(notice.closest("[role='status']")).toHaveFocus());
    expect(title()).toHaveValue("Caixa novo");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/painel"));
    expect(fake.callsTo("save")[1].body).toEqual({
      version: 9,
      cards: [elsewhere[0], { ...elsewhere[1], title: "Caixa novo" }, elsewhere[2]],
    });
  });

  it("keeps the form when the reload after a conflict fails", async () => {
    const fake = fakeDashboard(cards());
    const { user } = open(cardId(1));
    await user.type(await screen.findByRole("textbox", { name: "Título" }), " novo");
    fake.dashboard = { version: 9, cards: cards() };
    await user.click(button("Salvar card"));
    fake.fail("layout", { status: 500, code: "internal", message: "Erro interno.", times: 1 });
    await user.click(await screen.findByRole("button", { name: "Recarregar dashboard" }));
    expect(await screen.findByText("Não foi possível carregar o seu dashboard.")).toBeInTheDocument();
    expect(screen.getByDisplayValue("Caixa novo")).toBeInTheDocument();
    await user.click(await screen.findByRole("button", { name: "Recarregar dashboard" }));
    expect(await screen.findByText(/O que você digitou foi mantido/)).toBeInTheDocument();
    await user.click(button("Salvar card"));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/painel"));
  });

  it("puts back at the end a card that was removed elsewhere", async () => {
    const fake = fakeDashboard(cards());
    const { user } = open(cardId(1));
    await user.type(await screen.findByRole("textbox", { name: "Título" }), " novo");
    fake.dashboard = { version: 9, cards: [cards()[1]] };
    await user.click(button("Salvar card"));
    await user.click(await screen.findByRole("button", { name: "Recarregar dashboard" }));
    expect(await screen.findByText(/Este card foi removido em outra tela/)).toBeInTheDocument();
    await user.click(button("Salvar card"));
    await waitFor(() => expect(fake.callsTo("save")).toHaveLength(2));
    expect(savedCards(fake, 1).map((card) => card.id)).toEqual([cardId(2), cardId(1)]);
  });
});

describe("what the API refuses", () => {
  async function saveWith(failure: { status: number; code: string; message: string; field?: string }) {
    const fake = fakeDashboard([aCard(7), aCard(1, { title: "Caixa" })]);
    const { user } = open(cardId(1));
    await user.type(await screen.findByRole("textbox", { name: "Título" }), " novo");
    fake.fail("save", failure);
    await user.click(button("Salvar card"));
    return user;
  }

  it("shows a refused title at the title", async () => {
    await saveWith({ status: 422, code: "invalid", message: "Título recusado.", field: "cards/1/title" });
    expect(await screen.findByText("Título recusado.")).toBeInTheDocument();
    expect(title()).toBeInvalid();
    expect(screen.getByText("Há alterações não salvas")).toBeInTheDocument();
  });

  it.each([
    ["of this card", "cards/1/formula"],
    ["of a card that uses it", "cards/0/formula"],
    ["of a card that uses it, by its format", "cards/0/format"],
  ])("shows a refused formula %s at the bar", async (_, field) => {
    await saveWith({ status: 422, code: "invalid", message: "Este produto não tem safra.", field });
    expect(await screen.findByText("Este produto não tem safra.")).toBeInTheDocument();
    await waitFor(() => expect(formula()).toHaveFocus());
    expect(formula()).toHaveAccessibleDescription("Este produto não tem safra.");
    paste("+1");
    await waitFor(() => expect(screen.queryByText("Este produto não tem safra.")).not.toBeInTheDocument());
  });

  it("shows a refused format at the format", async () => {
    await saveWith({ status: 422, code: "invalid", message: "Use porcentagem só em divisão.", field: "cards/1/format" });
    expect(await screen.findByText("Use porcentagem só em divisão.")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Formato" })).toBeInvalid();
    expect(formula()).not.toHaveAttribute("aria-invalid");
  });

  it("never hides a refusal without a place in the form", async () => {
    await saveWith({ status: 422, code: "invalid", message: "Tamanho recusado.", field: "cards/1/width" });
    expect(await screen.findByText("Tamanho recusado.")).toBeInTheDocument();
  });

  it("sends the member back to the panel when it is too heavy", async () => {
    await saveWith({ status: 422, code: "invalid", message: HEAVY_TEXT, field: "cards" });
    expect(await screen.findByText(HEAVY_TEXT)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar ao dashboard" })).toHaveAttribute("href", "/painel");
  });

  it("keeps the form when the server fails", async () => {
    await saveWith({ status: 500, code: "internal", message: "Erro interno." });
    expect(await screen.findByText("Não foi possível salvar o card. Tente de novo.")).toBeInTheDocument();
    expect(title()).toHaveValue("Caixa novo");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows the page without permission", async () => {
    await saveWith({ status: 403, code: "forbidden", message: "Sem permissão." });
    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("shows a format the preview refused beside the format", async () => {
    const fake = fakeDashboard([aCard(1)]);
    const { user } = open(cardId(1));
    await within(await screen.findByRole("region", { name: "Prévia do card" })).findByText("R$ 182.340,55");
    fake.fail("preview", { status: 422, code: "invalid", message: "Use porcentagem só em divisão.", field: "card/format" });
    await pick(user, screen.getByRole("combobox", { name: "Formato" }), "Porcentagem");
    expect(await screen.findByText("Use porcentagem só em divisão.")).toBeInTheDocument();
  });

  it("saves even when the preview is busy", async () => {
    const fake = fakeDashboard([aCard(1)]);
    fake.fail("preview", { status: 503, code: "busy", message: "Ocupado." });
    const { user } = open(cardId(1));
    expect(
      await screen.findByText("O dashboard está ocupado. Tente de novo em instantes.", {}, { timeout: 5_000 }),
    ).toBeInTheDocument();
    await user.type(title(), " novo");
    await user.click(button("Salvar card"));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/painel"));
  });
});

describe("before the form", () => {
  it("offers a retry when the catalog fails", async () => {
    fakeDashboard().fail("catalog", { status: 500, code: "internal", message: "Erro.", times: 1 });
    const { user } = open();
    expect(await screen.findByText("Não foi possível carregar os dados do dashboard.")).toBeInTheDocument();
    await user.click(button("Tentar de novo"));
    expect(await findFormula()).toBeInTheDocument();
  });

  it("sends back a member who may read nothing", async () => {
    fakeDashboard().catalog = aCatalog({ metrics: [] });
    open();
    expect(await screen.findByText("Você ainda não pode ver dados no dashboard.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar ao dashboard" })).toBeInTheDocument();
  });
});
