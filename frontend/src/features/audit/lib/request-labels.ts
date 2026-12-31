import { CheckCircle2, Info, TriangleAlert, XCircle, type LucideIcon } from "lucide-react";

import type { StatusBadgeVariant } from "@/components/shared/status-badge";
import { EMPTY_VALUE } from "@/lib/formatters";

import { ANONYMIZED_VALUE } from "./audit-fields";
import type { LabelOption } from "./audit-labels";

export const METHODS = ["GET", "POST", "PATCH", "PUT", "DELETE"] as const;

export type Method = (typeof METHODS)[number];

export const METHOD_WORDS: Readonly<Record<Method, string>> = {
  GET: "Consulta",
  POST: "Envio",
  PATCH: "Alteração",
  PUT: "Substituição",
  DELETE: "Remoção",
};

export const STATUS_WORDS: Readonly<Record<number, string>> = {
  200: "Concluída",
  201: "Criada",
  202: "Aceita",
  204: "Concluída sem retorno",
  400: "Pedido inválido",
  401: "Sem login",
  403: "Sem permissão",
  404: "Não encontrada",
  409: "Conflito",
  422: "Dados recusados",
  429: "Muitas tentativas",
  500: "Erro interno",
  502: "Serviço externo",
  503: "Sistema ocupado",
};

export const PARAM_LABELS: Readonly<Record<string, string>> = {
  page: "Página",
  per_page: "Linhas por página",
  search: "Busca",
  document: "Documento",
  type: "Tipo",
  id: "Registro",
};

export const NOT_KEPT_TEXT = "não guardado";

export function isMethod(value: string): value is Method {
  return (METHODS as readonly string[]).includes(value);
}

export function methodWord(method: string): string {
  const verb = method.toUpperCase();
  return isMethod(verb) ? METHOD_WORDS[verb] : method;
}

export function methodType(method: string): string {
  const verb = method.toUpperCase();
  return isMethod(verb) ? `${METHOD_WORDS[verb]} (${verb})` : method;
}

export function requestTitle(method: string, route: string): string {
  return `${methodWord(method)} de ${route}`;
}

export const METHOD_OPTIONS: readonly LabelOption[] = METHODS.map((method) => ({
  value: method,
  label: methodType(method),
}));

export type StatusLook = { variant: StatusBadgeVariant; icon: LucideIcon; label: string };

export function statusLook(status: number): StatusLook {
  if (status >= 200 && status < 300) {
    return { variant: "success", icon: CheckCircle2, label: `Concluída ${status}` };
  }
  if (status >= 400 && status < 500) {
    return { variant: "warning", icon: TriangleAlert, label: `Recusada ${status}` };
  }
  if (status >= 500 && status < 600) {
    return { variant: "destructive", icon: XCircle, label: `Com erro ${status}` };
  }
  return { variant: "outline", icon: Info, label: `Código ${status}` };
}

function statusWord(status: number): string | null {
  if (Object.hasOwn(STATUS_WORDS, status)) return STATUS_WORDS[status];
  if (status >= 200 && status < 300) return "Concluída";
  if (status >= 400 && status < 500) return "Recusada";
  if (status >= 500 && status < 600) return "Com erro";
  return null;
}

export function statusText(status: number): string {
  const word = statusWord(status);
  return word ? `${word} (${status})` : `Código ${status}`;
}

export const STATUS_OPTIONS: readonly LabelOption[] = Object.keys(STATUS_WORDS).map((code) => ({
  value: code,
  label: statusText(Number(code)),
}));

export type ParamPair = { key: string; label: string; value: string; known: boolean };

function paramValue(value: unknown): string {
  if (value === ANONYMIZED_VALUE) return NOT_KEPT_TEXT;
  if (value === null || value === undefined) return EMPTY_VALUE;
  if (typeof value === "string") return value;
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  if (Array.isArray(value)) return value.map(paramValue).join(", ");
  return JSON.stringify(value);
}

export function paramPairs(params: unknown): ParamPair[] {
  if (typeof params !== "object" || params === null || Array.isArray(params)) return [];
  return Object.entries(params).map(([key, value]) => {
    const known = Object.hasOwn(PARAM_LABELS, key);
    return { key, label: known ? PARAM_LABELS[key] : key, value: paramValue(value), known };
  });
}
