import { describe, expect, it } from "vitest";

import type { Formula, MetricLeaf } from "../../api/types";
import { aCatalog, BALANCE, IDS, PAYABLE, RECEIVABLE } from "../../test/dashboard-factories";
import { MAX_DEPTH } from "../limits";
import { findFigure, parseFormula, type NamedFigure } from "./parse";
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

const COMMA = "Dentro de uma função, separe os números com ponto e vírgula, como em SOMA(1;2).";
const SEPARATOR = "Use “;” só entre as partes de uma função, como em SOMA(1;2).";
const COMPARISON = "Uma comparação só pode ser a primeira parte de SE, como em SE(5>3;1;0).";
const CONDITION = "SE começa com uma comparação entre dois números, como 5>3.";
const PLACES = "ARRED precisa de um número fixo de 0 a 6 para as casas decimais.";
const twoNumbers = (name: string) => `${name} precisa de pelo menos dois números, separados por ponto e vírgula.`;
const noFunction = (name: string) =>
  `A função ${name} não existe aqui. Funções que você pode usar: SOMA, MÉDIA, MÍNIMO, MÁXIMO, SE, SEERRO, ABS, ARRED.`;
const DOT = "Use vírgula para as casas decimais e não use ponto.";
const TOO_MANY = "A fórmula tem números demais. O máximo é 12.";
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
    ["=5–3", op("sub", n("5"), n("3"))],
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
    ["an unknown name", "=saldo+10", 'Não conheço “saldo”. Escolha um nome da lista.', 1, 6],
    ["an unknown name in brackets", "=2*[Caixa]", 'Não conheço “Caixa”. Escolha um nome da lista.', 3, 10],
    ["an unfinished figure", "=[Saldo das contas", 'Não conheço “Saldo das contas”. Escolha um nome da lista.', 1, 18],
    ["a figure not yet named", "=2+[", "Falta um número depois de +.", 2, 3],
    ["a cell", "=A1:A9", 'Não conheço “A1”. Escolha um nome da lista.', 1, 3],
    ["a power", "=2^3", 'Não conheço “^”. Escolha um nome da lista.', 2, 3],
    ["a function that does not exist", "=2+SOMAR(1;2)", noFunction("SOMAR"), 3, 8],
    ["a function without its parenthesis", "=media+1", "Falta abrir um parêntese depois de MÉDIA.", 1, 6],
    ["a decimal comma as a separator", "=SOMA(1,2)", twoNumbers("SOMA"), 1, 5],
    ["a comma and a space as a separator", "=SOMA(1, 2)", COMMA, 6, 8],
    ["commas as separators", "=SOMA(1,2,3)", COMMA, 6, 11],
    ["a comma after a figure", ["=SOMA(", BALANCE, ", ", BALANCE, ")"], COMMA, 7, 8],
    ["a comma before a function", "=SE(5>3;1, ABS(2);0)", COMMA, 8, 10],
    ["a decimal still being typed in a function", "=SOMA(1,", "Digite um número, por exemplo 0,10.", 6, 8],
    ["one number in a list", "=2*maximo(1)", twoNumbers("MÁXIMO"), 3, 9],
    ["no number in a function", "=SOMA()", "Falta um número depois de (.", 5, 6],
    ["an empty argument", "=SOMA(1;;2)", "Falta um número depois de ;.", 7, 8],
    ["an empty last argument", "=SOMA(1;2;)", "Falta um número depois de ;.", 9, 10],
    ["an open function", "=SOMA(1;ABS(2)", "Falta fechar um parêntese.", 5, 6],
    ["an open condition", "=SE(1", "Falta fechar um parêntese.", 3, 4],
    ["a number too many in ABS", "=ABS(1;2)", "Escreva ABS assim: ABS(número).", 1, 4],
    ["SEERRO with one part", "=SEERRO(1)", "Escreva SEERRO assim: SEERRO(valor;valor se houver divisão por zero).", 1, 7],
    ["SE with two parts", "=SE(5>3;1)", "Escreva SE assim: SE(comparação;se for verdade;se não for).", 1, 3],
    ["SE without a comparison", "=SE(5+1;1;0)", CONDITION, 4, 7],
    ["SE with a comparison in parentheses", "=SE((5>3);1;0)", COMPARISON, 6, 7],
    ["a second comparison", "=SE(5>3>1;1;0)", COMPARISON, 7, 8],
    ["a comparison in a side of SE", "=SE(5>3;1>2;0)", COMPARISON, 9, 10],
    ["a comparison in another function", "=SOMA(1>2;3)", COMPARISON, 7, 8],
    ["a comparison inside the condition's function", "=SE(ABS(1>2)>3;1;0)", COMPARISON, 9, 10],
    ["half a comparison", "=SE(5>;1;0)", "Falta um número depois de >.", 5, 6],
    ["7 decimal places", "=ARRED(2,345;7)", PLACES, 13, 14],
    ["decimal places that are not one digit", "=ARRED(2;02)", PLACES, 9, 11],
    ["decimal places from a calculation", "=ARRED(2;1+1)", PLACES, 9, 12],
    ["ARRED without its places", "=ARRED(2)", "Escreva ARRED assim: ARRED(número;casas decimais, de 0 a 6).", 1, 6],
    ["a separator in parentheses inside a function", "=SOMA((1;2);3)", SEPARATOR, 8, 9],
    ["a function in a longer name", "=x soma(1;2)", 'Não conheço “x soma”. Escolha um nome da lista.', 1, 7],
    ["a figure of the current harvest without its type in a function", ["=ABS(", SOY, ")"], "Escolha o tipo de safra para Soja.", 5, 6],
    ["the 13th number, the places included", `=ARRED(${Array(12).fill("1").join("+")};2)`, TOO_MANY, 31, 32],
    ["a comparison", "=2>=3", COMPARISON, 2, 4],
    ["a separator", "=(1;2)", SEPARATOR, 3, 4],
    ["a second equals sign", "=2=3", COMPARISON, 2, 3],
    ["an invalid due date", ["=2*", { ...RECEIVABLE, params: { due_until: "31/02/2026" } } as MetricLeaf], "Data inválida. Use dd/mm/aaaa.", 3, 4],
    ["another card", "=[Card: Caixa projetado]/2", 'Não conheço “Card: Caixa projetado”. Escolha um nome da lista.', 1, 24],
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
      message: "A fórmula tem parênteses ou funções demais, uns dentro dos outros. Simplifique a fórmula para salvar.",
      start: 25,
      end: 26,
    });
  });

  it("refuses a tree deeper than the server takes, at the innermost parenthesis", () => {
    const nested = (levels: number) => `=${"ABS(".repeat(levels)}1${")".repeat(levels)}`;
    expect(parse(nested(MAX_DEPTH - 1)).ok).toBe(true);
    expect(errorOf(nested(MAX_DEPTH))).toMatchObject({ start: MAX_DEPTH * 4, end: MAX_DEPTH * 4 + 1 });
  });

  it.each<[string, Formula]>([
    ["=SOMA(1;2;3)", { fn: "sum", args: [n("1"), n("2"), n("3")] }],
    ["=media(2;4)", { fn: "avg", args: [n("2"), n("4")] }],
    ["=Mínimo ( 2 ; 4 )", { fn: "min", args: [n("2"), n("4")] }],
    ["=MAXIMO([Saldo das contas];0)", { fn: "max", args: [BALANCE, n("0")] }],
    ["=SE(5>3;10;20)", { fn: "if", args: [{ cmp: "gt", args: [n("5"), n("3")] }, n("10"), n("20")] }],
    ["=se(1+2<>-3;1;0)", { fn: "if", args: [{ cmp: "ne", args: [op("add", n("1"), n("2")), n("-3")] }, n("1"), n("0")] }],
    ["=SEERRO(1/0;0)", { fn: "if_error", args: [op("div", n("1"), n("0")), n("0")] }],
    ["=ABS(-7)", { fn: "abs", args: [n("-7")] }],
    ["=ARRED(2,345;2)", { fn: "round", args: [n("2.345"), n("2")] }],
    ["=-SOMA(1;ABS(2))*3", op("mul", op("mul", n("-1"), { fn: "sum", args: [n("1"), { fn: "abs", args: [n("2")] }] }), n("3"))],
    [
      "=SE(SE(1=1;2;3)<=(4);SOMA(5;6);7)",
      {
        fn: "if",
        args: [
          { cmp: "le", args: [{ fn: "if", args: [{ cmp: "eq", args: [n("1"), n("1")] }, n("2"), n("3")] }, n("4")] },
          { fn: "sum", args: [n("5"), n("6")] },
          n("7"),
        ],
      },
    ],
  ])("reads the function in %s", (text, formula) => {
    expect(read(text)).toEqual(formula);
  });

  it("knows a name only when one figure has it", () => {
    expect(findFigure("SALDO das contas", FIGURES)).toBe(BALANCE);
    expect(findFigure("Saldo das contas", [...FIGURES, { name: "saldo das contas", leaf: SOY }])).toBeNull();
  });
});
