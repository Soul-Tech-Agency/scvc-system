import { normalizeSearch } from "@/lib/normalize-search";

import type { Comparator, FunctionName } from "../../api/types";
import { tokenize, type FormulaText } from "./tokens";

export type FunctionInfo = { fn: FunctionName; name: string; help: string; args: readonly string[]; repeats?: boolean };

const NUMBERS = { args: ["número 1", "número 2"], repeats: true } as const;

export const FUNCTIONS: readonly FunctionInfo[] = [
  { fn: "sum", name: "SOMA", help: "Soma os números.", ...NUMBERS },
  { fn: "avg", name: "MÉDIA", help: "Soma os números e divide por quantos são.", ...NUMBERS },
  { fn: "min", name: "MÍNIMO", help: "Mostra o menor dos números.", ...NUMBERS },
  { fn: "max", name: "MÁXIMO", help: "Mostra o maior dos números.", ...NUMBERS },
  {
    fn: "if",
    name: "SE",
    help: "Compara dois números e mostra um valor ou outro.",
    args: ["comparação", "se for verdade", "se não for"],
  },
  {
    fn: "if_error",
    name: "SEERRO",
    help: "Troca o valor quando ele é uma divisão por zero.",
    args: ["valor", "valor se houver divisão por zero"],
  },
  { fn: "abs", name: "ABS", help: "Mostra o número sem o sinal de menos.", args: ["número"] },
  { fn: "round", name: "ARRED", help: "Arredonda o número.", args: ["número", "casas decimais, de 0 a 6"] },
];

export const COMPARISON_SYMBOLS: Record<Comparator, string> = { eq: "=", ne: "<>", lt: "<", le: "<=", gt: ">", ge: ">=" };

export function argumentNames({ args, repeats }: FunctionInfo): readonly string[] {
  return repeats ? [...args, "…"] : args;
}

export function signatureOf(info: FunctionInfo): string {
  return `${info.name}(${argumentNames(info).join(";")})`;
}

export function findFunction(name: string): FunctionInfo | null {
  const wanted = normalizeSearch(name);
  return FUNCTIONS.find((info) => normalizeSearch(info.name) === wanted) ?? null;
}

export function functionName(fn: FunctionName): string {
  return FUNCTIONS.find((info) => info.fn === fn)?.name ?? fn;
}

export type Call = { info: FunctionInfo; argument: number };

export function callAt(text: FormulaText, cursor: number): Call | null {
  const opened: { info: FunctionInfo | null; argument: number }[] = [];
  const tokens = tokenize(text);
  tokens.forEach((token, index) => {
    if (token.end > cursor) return;
    const before = tokens[index - 1];
    const current = opened.at(-1);
    if (token.kind === "open") {
      opened.push({ info: before?.kind === "word" ? findFunction(before.text) : null, argument: 0 });
    } else if (token.kind === "close") opened.pop();
    else if (token.kind === "separator" && current) current.argument += 1;
  });
  const call = opened.findLast(({ info }) => info !== null);
  return call?.info ? { info: call.info, argument: call.argument } : null;
}

export function spokenArgument({ info, argument }: Call): string {
  const name = info.repeats ? `número ${argument + 1}` : info.args[Math.min(argument, info.args.length - 1)];
  return `${info.name}: ${name}`;
}
