import { describe, expect, it } from "vitest";

import type { Formula, MetricLeaf } from "../../api/types";
import { aCatalog, BALANCE, IDS, PAYABLE, RECEIVABLE } from "../../test/dashboard-factories";
import { findFigure, MAX_DEPTH, parseFormula, type NamedFigure } from "./parse";
import type { FormulaText } from "./tokens";

const SOY: MetricLeaf = { metric: "inventory.stock", params: { product_id: IDS.soy, owner: "company", harvest: "current" } };
const SOY_FIRST: MetricLeaf = { ...SOY, params: { ...SOY.params, season: "first" } };
const FIGURES: NamedFigure[] = [
  { name: "Saldo das contas", leaf: BALANCE as MetricLeaf },
  { name: "A receber em aberto", leaf: RECEIVABLE as MetricLeaf },
  { name: "A pagar em aberto", leaf: PAYABLE as MetricLeaf },
  { name: "Estoque · Soja · safra atual, 1ª safra", leaf: SOY_FIRST },
];
const OPTIONS = { figures: FIGURES, catalog: aCatalog() };

const n = (value: string): Formula => ({ const: value });
const op = (name: "add" | "sub" | "mul" | "div", ...args: Formula[]): Formula => ({ op: name, args });
const parse = (text: FormulaText) => parseFormula(text, OPTIONS);
const read = (text: FormulaText) => {
  const parsed = parse(text);
  if (!parsed.ok) throw new Error(parsed.error.message);
  return parsed.formula;
};
const errorOf = (text: FormulaText) => {
  const parsed = parse(text);
  return parsed.ok ? null : parsed.error;
};

const NOT_YET = "Ainda não dá para usar funções. Faça a conta com + - * / e parênteses.";
const notHere = (symbol: string) => `Não dá para usar "${symbol}" aqui. Faça a conta com + - * / e parênteses.`;
const DOT = "Use vírgula para as casas decimais e não use ponto.";
const TOO_MANY = "A conta tem números demais. O máximo é 12.";
const TOO_LONG = "Use até 13 dígitos antes da vírgula e até 6 depois.";
const NOT_A_NUMBER = "Digite um número, por exemplo 0,10.";

describe("parseFormula", () => {
  it.each<[string, Formula]>([
    ["=2+3*4", op("add", n("2"), op("mul", n("3"), n("4")))],
    ["=(2+3)*4", op("mul", op("add", n("2"), n("3")), n("4"))],
    ["=100/10/2", op("div", op("div", n("100"), n("10")), n("2"))],
    ["=100/(10/2)", op("div", n("100"), op("div", n("10"), n("2")))],
    ["=2/3*4", op("mul", op("div", n("2"), n("3")), n("4"))],
    ["=5-2-1", op("sub", op("sub", n("5"), n("2")), n("1"))],
    ["=1+2+3-4+5+6", op("add", op("sub", op("add", n("1"), n("2"), n("3")), n("4")), n("5"), n("6"))],
    ["=1+(2+3)", op("add", n("1"), op("add", n("2"), n("3")))],
    ["2+3", op("add", n("2"), n("3"))],
    [" = 2\u00a0+\n3 ", op("add", n("2"), n("3"))],
    ["=6×2÷3−1", op("sub", op("div", op("mul", n("6"), n("2")), n("3")), n("1"))],
    ["=0,10", n("0.10")],
    ["=1234567890123,123456", n("1234567890123.123456")],
    ["=-5", n("-5")],
    ["=2*-5", op("mul", n("2"), n("-5"))],
    ["=-[Saldo das contas]", op("mul", n("-1"), BALANCE)],
    ["=-(2+3)*4", op("mul", op("mul", n("-1"), op("add", n("2"), n("3"))), n("4"))],
    [
      "=[Saldo das contas]+[A receber em aberto]-[A pagar em aberto]",
      op("sub", op("add", BALANCE, RECEIVABLE), PAYABLE),
    ],
    ["=[ESTOQUE · Soja · safra atual, 1ª safra]", SOY_FIRST],
    ["=saldo das contas/2", op("div", BALANCE, n("2"))],
  ])("reads %s", (text, formula) => {
    expect(read(text)).toEqual(formula);
  });

  it("keeps a run of up to 8 numbers in one operation and nests the rest", () => {
    const numbers = Array.from({ length: 10 }, (_, index) => n(String(index + 1)));
    expect(read("=1+2+3+4+5+6+7+8+9+10")).toEqual(op("add", op("add", ...numbers.slice(0, 8)), ...numbers.slice(8)));
  });

  it("reads a figure as one token with its metric and ids", () => {
    expect(read(["=", SOY_FIRST, "*2"])).toEqual(op("mul", SOY_FIRST, n("2")));
    expect(errorOf(["=", SOY_FIRST, "*2+"])).toEqual({ message: "Falta um número depois de +.", start: 4, end: 5 });
  });

  it.each<[string, FormulaText, string, number, number]>([
    ["nothing after an operation", "=[Saldo das contas]+", "Falta um número depois de +.", 19, 20],
    ["two operations", "=2+*3", "Falta um número depois de +.", 2, 3],
    ["an open parenthesis", "=(2+3", "Falta fechar um parêntese.", 1, 2],
    ["the inner open parenthesis", "=((2+3", "Falta fechar um parêntese.", 2, 3],
    ["one parenthesis too many", "=2+3)", "Há um parêntese fechado a mais.", 4, 5],
    ["only a closed parenthesis", "=)", "Há um parêntese fechado a mais.", 1, 2],
    ["empty parentheses", "=()", "Falta um número depois de (.", 1, 2],
    ["an unknown name", "=saldo+10", 'Não conheço "saldo". Escolha um nome da lista.', 1, 6],
    ["an unknown name in brackets", "=2*[Caixa]", 'Não conheço "Caixa". Escolha um nome da lista.', 3, 10],
    ["an unfinished figure", "=[Saldo das contas", 'Não conheço "Saldo das contas". Escolha um nome da lista.', 1, 18],
    ["a figure not yet named", "=2+[", "Falta um número depois de +.", 2, 3],
    ["a cell", "=A1:A9", 'Não conheço "A1". Escolha um nome da lista.', 1, 3],
    ["a power", "=2^3", 'Não conheço "^". Escolha um nome da lista.', 2, 3],
    ["a function", "=SOMA(1;2)", NOT_YET, 1, 5],
    ["a function with an accent", "=2+média (1;2)", NOT_YET, 3, 8],
    ["a comparison", "=2>=3", notHere(">="), 2, 4],
    ["a separator", "=(1;2)", notHere(";"), 3, 4],
    ["a second equals sign", "=2=3", notHere("="), 2, 3],
    ["an invalid due date", ["=2*", { ...RECEIVABLE, params: { due_until: "31/02/2026" } } as MetricLeaf], "Data inválida. Use dd/mm/aaaa.", 3, 4],
    ["another card", "=[Card: Caixa projetado]/2", NOT_YET, 1, 24],
    ["a thousands dot", "=1.000+2", DOT, 1, 6],
    ["a thousands dot and a comma", "=1.000,50", DOT, 1, 9],
    ["a decimal dot", "=0.10*2", DOT, 1, 5],
    ["another decimal dot", "=1.5", DOT, 1, 4],
    ["a comma without decimals", "=1,", NOT_A_NUMBER, 1, 3],
    ["a comma without a whole part", "=,5", NOT_A_NUMBER, 1, 3],
    ["two commas", "=1,2,3", NOT_A_NUMBER, 1, 6],
    ["14 whole digits", "=12345678901234", TOO_LONG, 1, 15],
    ["7 decimals", "=0,1234567", TOO_LONG, 1, 10],
    ["two figures together", "=[Saldo das contas][A pagar em aberto]", "Falta uma operação entre os dois números.", 19, 38],
    ["two numbers together", "=2 3", "Falta uma operação entre os dois números.", 3, 4],
    ["a number before a parenthesis", "=2(3)", "Falta uma operação entre os dois números.", 2, 3],
    ["a percentage", "=10%*2", "Escreva 0,10 no lugar de 10%.", 1, 4],
    ["a small percentage", "=2,5 %", "Escreva 0,025 no lugar de 2,5%.", 1, 6],
    ["a large percentage", "=150%", "Escreva 1,50 no lugar de 150%.", 1, 5],
    ["only the equals sign", "=", "Falta um número depois de =.", 0, 1],
    ["two equals signs", "==", "Falta um número depois de =.", 0, 1],
    ["nothing", "", "Falta um número depois de =.", 0, 0],
    ["the 13th number", "=1+1+1+1+1+1+1+1+1+1+1+1+7", TOO_MANY, 25, 26],
    ["the 13th number, with a sign that counts", `=${"-".repeat(13)}(1)`, TOO_MANY, 13, 14],
    ["a current harvest without its type", ["=2*", SOY], "Escolha o tipo de safra para Soja.", 3, 4],
  ])("refuses %s, at its place", (_, text, message, start, end) => {
    expect(errorOf(text)).toEqual({ message, start, end });
  });

  it("takes 12 numbers, and a current harvest without its type when it is alone", () => {
    expect(parse(`=${Array(12).fill("1").join("+")}`).ok).toBe(true);
    expect(read(["=(", SOY, ")"])).toEqual(SOY);
  });

  it("limits the parentheses inside parentheses", () => {
    const nested = (levels: number) => `=${"(".repeat(levels)}1${")".repeat(levels)}`;
    expect(read(nested(MAX_DEPTH))).toEqual(n("1"));
    expect(errorOf(nested(MAX_DEPTH + 1))).toEqual({
      message: "A conta tem parênteses ou funções demais, uns dentro dos outros. Simplifique a conta para salvar.",
      start: 13,
      end: 14,
    });
  });

  it("knows a name only when one figure has it", () => {
    expect(findFigure("SALDO das contas", FIGURES)).toBe(BALANCE);
    expect(findFigure("Saldo das contas", [...FIGURES, { name: "saldo das contas", leaf: SOY }])).toBeNull();
  });
});
