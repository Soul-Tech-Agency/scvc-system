import { describe, expect, it } from "vitest";

import type { Card, Formula, LayoutCard } from "../api/types";
import { aCard, aCatalog, anUnsupportedCard, aValue, BALANCE, cardId, IDS } from "../test/dashboard-factories";
import { figureInfo, namedFigures } from "./formula-text/figure-words";
import { parseFormula } from "./formula-text/parse";
import { formulaPlainText, printFormula } from "./formula-text/print";
import { suggestionsFor } from "./formula-text/suggestions";
import { readFormula } from "./readout";
import { cardsUsing, unsavedFor, usableCards, usesRemovedCard, type Board } from "./references";

const READABLE = { accounts: true, products: true, harvests: true };
const catalog = aCatalog();
const one: Formula = { const: "1" };
const use = (position: number): Formula => ({ card: cardId(position) });
const sum = (...args: Formula[]): Formula => ({ fn: "sum", args });
const many = (count: number) => sum(...Array.from({ length: count }, () => one));
const deep = (levels: number): Formula => (levels === 1 ? one : { fn: "abs", args: [deep(levels - 1)] });
const card = (position: number, title: string, formula: Formula = BALANCE): Card => aCard(position, { title, formula });
const byHarvest: Formula = { metric: "inventory.stock", params: { product_id: IDS.soy, harvest: "current" } };
const chart = { ...anUnsupportedCard(8), kind: "chart", title: "Vendas" } as unknown as LayoutCard;

const board = (cards: LayoutCard[], change: Partial<Board> = {}): Board => ({ cardId: cardId(9), cards, ...change });
const parse = (text: string, on: Board) =>
  parseFormula(text, { catalog, board: on, figures: namedFigures([], catalog, READABLE, on.cards) });
const errorOf = (text: string, on: Board) => {
  const read = parse(text, on);
  if (read.ok) throw new Error(`"${text}" was read`);
  return read.error;
};

describe("a formula that uses another card", () => {
  it.each(["=[Card: Caixa projetado]/2", "=[card:caixa projetado]/2", "=[ CARD : Caixa  Projetado ]/2"])("reads %s (AC-105)", (text) => {
    const formula = { op: "div", args: [use(1), { const: "2" }] };
    expect(parse(text, board([card(1, "Caixa projetado")]))).toEqual({ ok: true, formula });
  });

  it.each(["Caixa [2026]; 50% = R$ 1.000,50", "[", "Card: Card: x", "a\u00a0  b", "ção + (x) \"y\" <b>", "x".repeat(60)])(
    "writes and reads back the title %s",
    (title) => {
      const cards = [card(1, title), card(2, "Outro")];
      const text = formulaPlainText(printFormula(use(1)), (leaf) => figureInfo(leaf, catalog, READABLE, cards).text);
      expect(parse(text, board(cards))).toEqual({ ok: true, formula: use(1) });
    },
  );

  it("never guesses between two cards of the same title", () => {
    const cards = [card(1, "Caixa"), card(2, "Folga"), card(3, "CAIXA")];
    const text = (position: number) => figureInfo({ card: cardId(position) }, catalog, READABLE, cards).text;
    expect([text(1), text(2), text(3)]).toEqual(["Card: Caixa (posição 1)", "Card: Folga", "Card: CAIXA (posição 3)"]);
    expect(errorOf("=2*[Card: Caixa]", board(cards))).toEqual({
      message: "Há mais de um card com este título. Escolha o card na lista.",
      start: 3,
      end: 16,
    });
    const repeated = "Há mais de um card com este título. Escolha o card na lista.";
    expect(errorOf(`=[${text(1)}]`, board(cards)).message).toBe(repeated);

    const same = [...cards, card(4, "Caixa (posição 1)")];
    expect(errorOf("=[Card: Caixa (posição 1)]", board(same)).message).toBe(repeated);
    expect(figureInfo({ card: cardId(4) }, catalog, READABLE, same).text).toBe("Card: Caixa (posição 1) (posição 4)");
    expect(errorOf("=[Card: Folga", board(same)).message).toMatch(/^Não conheço/);
  });

  it("knows when a card used, directly or through another, is gone", () => {
    const half = card(2, "Metade", sum(use(1), one));
    expect(usesRemovedCard(use(2), [card(1, "Caixa"), half])).toBe(false);
    expect(usesRemovedCard(use(2), [half])).toBe(true);
    expect(usesRemovedCard(use(2), [])).toBe(true);
    expect(usesRemovedCard(BALANCE, [])).toBe(false);
  });

  it("follows a new title and says when the card was removed", () => {
    expect(figureInfo({ card: cardId(1) }, catalog, READABLE, [card(1, "Novo nome")])).toEqual({ text: "Card: Novo nome", problem: null });
    expect(figureInfo({ card: cardId(1) }, catalog, READABLE, [])).toEqual({ text: "Card: não encontrado", problem: "gone" });
    expect(parseFormula(["=", { card: cardId(1) }], { board: board([]) })).toEqual({ ok: true, formula: use(1) });
    expect(readFormula(sum(use(1), one), catalog, [card(1, "Caixa")])).toBe("=SOMA([Card: Caixa];1)");
  });

  const circle = (title: string) => `Este card já usa ${title}. Um não pode depender do outro.`;
  const several = (title: string) => `${title} mostra mais de um valor. Escolha um card com um valor só.`;
  const TOO_MANY = "A fórmula tem números demais. O máximo é 12.";
  const TOO_DEEP = "A fórmula tem parênteses ou funções demais, uns dentro dos outros. Simplifique a fórmula para salvar.";
  it.each<[string, string, LayoutCard[], string, number, number]>([
    ["itself", "=1+[Card: Este]", [card(9, "Este")], circle("Este"), 3, 15],
    ["a card that uses it", "=[Card: A]", [card(9, "Este"), card(1, "A", use(9))], circle("A"), 1, 10],
    ["a card that uses it through others", "=[Card: A]", [card(9, "Este"), card(1, "A", use(2)), card(2, "B", sum(one, use(9)))], circle("A"), 1, 10],
    ["a circle of others", "=[Card: A]", [card(1, "A", use(2)), card(2, "B", use(1))], circle("A"), 1, 10],
    ["a card that uses itself", "=[Card: A]", [card(1, "A", use(1))], circle("A"), 1, 10],
    ["a card by harvest", "=[Card: A]*2", [card(1, "A", byHarvest)], several("A"), 1, 10],
    ["a card that uses one by harvest", "=[Card: A]", [card(1, "A", use(2)), card(2, "B", byHarvest)], several("B"), 1, 10],
    ["a chart", "=[Card: Vendas]", [chart], several("Vendas"), 1, 15],
    ["numbers over the limit through the card", "=1+1+[Card: A]", [card(1, "A", many(11))], TOO_MANY, 5, 14],
    ["a card over the limit", "=[Card: A]", [card(1, "A", sum(use(2), use(2))), card(2, "B", many(7))], TOO_MANY, 1, 10],
    ["levels over the limit through the card", "=ABS([Card: A])", [card(1, "A", deep(24))], TOO_DEEP, 5, 14],
  ])("refuses %s, at its place (AC-106, AC-107)", (_, text, cards, message, start, end) => {
    expect(errorOf(text, board(cards))).toEqual({ message, start, end });
  });

  it("takes a card at the limits, one used twice, and one of another version", () => {
    expect(parse("=1+[Card: A]", board([card(1, "A", many(11))])).ok).toBe(true);
    expect(parse("=ABS([Card: A])", board([card(1, "A", deep(23))])).ok).toBe(true);
    expect(parse("=[Card: A]+[Card: B]", board([card(1, "A"), card(2, "B", use(1))])).ok).toBe(true);
    expect(parse("=[Card: Vendas por mês]", board([anUnsupportedCard(1)])).ok).toBe(true);
  });

  it("measures a chain that doubles at every card without opening it", () => {
    const cards = Array.from({ length: 23 }, (_, index) =>
      card(index + 1, `C${index + 1}`, sum(...Array.from({ length: 8 }, () => (index === 0 ? one : use(index))))),
    );
    expect(errorOf("=[Card: C23]", board(cards, { cardId: cardId(30) })).message).toBe(TOO_MANY);
  });

  it("refuses an edit that breaks a card that uses this one, and only what the edit breaks", () => {
    const cards = [card(9, "Este"), card(1, "A", sum(many(8), use(9)))];
    expect(parse("=1+2+3+4", board(cards)).ok).toBe(true);
    expect(errorOf("=1+2+3+4+5", board(cards))).toEqual({
      message: "Com esta mudança, a fórmula do card A passa de 12 números. Use menos números neste card ou no card A.",
      start: 0,
      end: 10,
    });
    const alone = parseFormula(["=", byHarvest as never], { catalog, board: board(cards) });
    expect(alone).toMatchObject({ error: { message: "O card A usa este card, que precisa ter um valor só. Escolha o tipo de safra." } });
    const broken = [card(9, "Este"), card(1, "A", sum(many(12), use(9)))];
    expect(parse("=1+2+3", board(broken)).ok).toBe(true);
  });
});

describe("the cards of the list", () => {
  const cards = [
    card(9, "Este"),
    card(1, "Caixa"),
    card(2, "Caixa"),
    card(3, "Volta", use(9)),
    card(4, "Por safra", byHarvest),
    card(5, "Sem o card", use(20)),
    chart,
    anUnsupportedCard(7),
  ];

  it("has only those that can be used, told apart by value and position (AC-105, AC-106)", () => {
    expect(usableCards(board(cards), catalog).map(({ id }) => id)).toEqual([cardId(1), cardId(2)]);
    const values = [aValue({ id: cardId(1), value: "10.00" }), aValue({ id: cardId(2), value: "20.00" })];
    const options = suggestionsFor({ kind: "metric" }, "caixa", catalog, true, board(cards, { values, unsaved: [cardId(2)] }));
    expect(options.map(({ label, detail, next }) => [label, detail, next])).toEqual([
      ["Card: Caixa (posição 2)", expect.stringMatching(/^R\$\s10,00$/), use(1)],
      ["Card: Caixa (posição 3)", undefined, use(2)],
    ]);
  });

  it("leaves out a card that is over the limits by itself", () => {
    const over = [card(1, "Limite", many(12)), card(2, "Números", many(13)), card(3, "Fundo", deep(24)), card(4, "Níveis", deep(25))];
    expect(usableCards(board(over), catalog).map(({ title }) => title)).toEqual(["Limite", "Fundo"]);
  });

  it("shows no value for a saved card that uses an unsaved one", () => {
    const chain = [card(1, "Mudado"), card(2, "Usa", use(1)), card(3, "Outro")];
    const values = [1, 2, 3].map((position) => aValue({ id: cardId(position), value: "10.00" }));
    const options = suggestionsFor({ kind: "metric" }, "card", catalog, true, board(chain, { values, unsaved: [cardId(1)] }));
    expect(options.map(({ detail }) => detail)).toEqual([undefined, undefined, expect.stringContaining("10,00")]);
  });

  it("finds who uses a card, and the unsaved cards that a formula needs", () => {
    const chain = [card(1, "A"), card(2, "B", use(1)), card(3, "C", sum(use(2), one)), card(4, "D")];
    expect(cardsUsing(cardId(1), chain).map(({ title }) => title)).toEqual(["B", "C"]);
    const unsaved = [cardId(1), cardId(3), cardId(4)];
    expect(unsavedFor(use(2), board(chain, { unsaved })).map(({ title }) => title)).toEqual(["A"]);
  });
});
