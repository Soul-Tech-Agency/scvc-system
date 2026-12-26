import { createParser, parseAsString } from "nuqs";

import { toCalendarDate } from "@/lib/formatters";
import { addDays } from "@/lib/period";

import { isMethod, type Method } from "./request-labels";

export const CHANGE_RECORDS_PATH = "/auditoria/alteracoes";
export const REQUEST_RECORDS_PATH = "/auditoria/requisicoes";
export const CHANGE_RECORDS_TITLE = "Registro de alterações";
export const REQUEST_RECORDS_TITLE = "Registro de requisições";

export const ROUTE_MAX_LENGTH = 200;

export const parseAsMethod = createParser<Method>({
  parse: (value: string) => {
    const verb = value.toUpperCase();
    return isMethod(verb) ? verb : null;
  },
  serialize: (value: Method) => value,
});

export const parseAsStatus = createParser<number>({
  parse: (value: string) => {
    if (!/^\d{3}$/.test(value)) return null;
    const status = Number(value);
    return status >= 100 && status <= 599 ? status : null;
  },
  serialize: (value: number) => String(value),
});

const CONTROL_CHARACTERS = /\p{Cc}/u;

export const parseAsRoute = createParser<string>({
  parse: (value: string) => {
    const route = value.trim();
    if (route === "" || route.length > ROUTE_MAX_LENGTH || CONTROL_CHARACTERS.test(route)) return null;
    return route;
  },
  serialize: (value: string) => value,
});

export const changeRecordFilters = {
  quem: parseAsString,
  assistente: parseAsString,
  entidade: parseAsString,
  acao: parseAsString,
  registro: parseAsString,
  requisicao: parseAsString,
};

export const requestRecordFilters = {
  quem: parseAsString,
  assistente: parseAsString,
  metodo: parseAsMethod,
  resultado: parseAsStatus,
  rota: parseAsRoute,
};

export const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

export function changeRecordsHref(params: Record<string, string>): string {
  return `${CHANGE_RECORDS_PATH}?${new URLSearchParams(params).toString()}`;
}

const REQUEST_CHANGES_DAYS = 7;

export function requestChangesHref(requestId: string, occurredAt: string): string {
  const day = toCalendarDate(new Date(occurredAt));
  return changeRecordsHref({
    requisicao: requestId,
    periodo: "personalizado",
    de: addDays(day, -REQUEST_CHANGES_DAYS),
    ate: addDays(day, REQUEST_CHANGES_DAYS),
  });
}
