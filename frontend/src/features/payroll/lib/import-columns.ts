import type { ProblemData } from "../api/types";

export type TemplateField = { name: string; label: string; required: boolean };

export const TEMPLATE_FIELDS: readonly TemplateField[] = [
  { name: "competencia", label: "Competência", required: true },
  { name: "tipo_folha", label: "Tipo da folha", required: true },
  { name: "cpf", label: "CPF", required: true },
  { name: "nome", label: "Nome", required: false },
  { name: "cargo", label: "Cargo", required: true },
  { name: "salario_base", label: "Salário base", required: true },
  { name: "horas_mes", label: "Horas/mês", required: true },
  { name: "codigo_rubrica", label: "Código da rubrica", required: true },
  { name: "referencia", label: "Referência", required: false },
  { name: "valor", label: "Valor", required: true },
  { name: "base_inss", label: "Base INSS", required: true },
  { name: "base_fgts", label: "Base FGTS", required: true },
  { name: "valor_fgts", label: "Valor FGTS", required: true },
  { name: "base_irrf", label: "Base IRRF", required: true },
];

export const PREVIEW_ROWS = 5;
const HEAD_BYTES = 64 * 1024;
const SEPARATORS = [";", "\t", ","] as const;

export type FileHead = { header: string[]; rows: string[][] };

export function normalizeHeader(text: string): string {
  return text
    .normalize("NFD")
    .replace(/\p{Diacritic}/gu, "")
    .toLocaleLowerCase("pt-BR")
    .replace(/[\s_]+/g, " ")
    .trim();
}

function separatorOf(line: string): string {
  let best: string = SEPARATORS[0];
  let most = -1;
  for (const separator of SEPARATORS) {
    const count = line.split(separator).length - 1;
    if (count > most) {
      most = count;
      best = separator;
    }
  }
  return best;
}

function cells(line: string, separator: string): string[] {
  return line.split(separator).map((cell) => cell.trim().replace(/^"(.*)"$/, "$1").trim());
}

export function readHead(text: string): FileHead {
  const lines = text
    .replace(/^﻿/, "")
    .split(/\r?\n/)
    .filter((line) => line.trim() !== "");
  if (lines.length === 0) return { header: [], rows: [] };
  const separator = separatorOf(lines[0]);
  return {
    header: cells(lines[0], separator),
    rows: lines.slice(1, PREVIEW_ROWS + 1).map((line) => cells(line, separator)),
  };
}

export function decodeLikeTheServer(bytes: Uint8Array): string {
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(bytes, { stream: true });
  } catch {
    return new TextDecoder("windows-1252").decode(bytes);
  }
}

export async function readFileHead(file: File): Promise<FileHead> {
  const bytes = new Uint8Array(await file.slice(0, HEAD_BYTES).arrayBuffer());
  return readHead(decodeLikeTheServer(bytes));
}

export function suggestMapping(header: readonly string[]): Record<string, string | null> {
  const byName = new Map(header.map((column) => [normalizeHeader(column), column]));
  return Object.fromEntries(
    TEMPLATE_FIELDS.map((field) => [field.name, byName.get(normalizeHeader(field.name)) ?? null]),
  );
}

export function mappingProblems(mapping: Record<string, string | null>): Record<string, string> {
  const problems: Record<string, string> = {};
  const usedBy = new Map<string, string>();
  for (const field of TEMPLATE_FIELDS) {
    const column = mapping[field.name];
    if (!column) {
      if (field.required) problems[field.name] = "Escolha a coluna.";
      continue;
    }
    const other = usedBy.get(column);
    if (other) {
      problems[field.name] = `Esta coluna já foi usada em “${other}”.`;
    } else {
      usedBy.set(column, field.label);
    }
  }
  return problems;
}

export function columnsOf(mapping: Record<string, string | null>): Record<string, string> {
  return Object.fromEntries(
    Object.entries(mapping).filter((entry): entry is [string, string] => entry[1] !== null),
  );
}

function neutralCell(value: string): string {
  const safe = /^[=+\-@\t\r]/.test(value) ? `'${value}` : value;
  return `"${safe.replace(/"/g, '""')}"`;
}

export function problemsCsv(problems: readonly ProblemData[]): string {
  const header = ["Linha", "Campo", "Tipo", "Problema"];
  const lines = problems.map((problem) => [
    problem.row === null ? "" : String(problem.row),
    problem.column ?? "",
    problem.severity === "error" ? "Erro" : "Aviso",
    problem.message,
  ]);
  return [header, ...lines].map((line) => line.map(neutralCell).join(";")).join("\r\n");
}
