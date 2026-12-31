import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { formatCalendarDate, formatCount } from "@/lib/formatters";
import { todayInBrasilia } from "@/lib/period";
import { defaultDueKey } from "@/lib/records/finance-keys";
import { isCalendarDate } from "@/lib/validators";

type DefaultTerm = components["schemas"]["DefaultTermData"];

export type TitleWord = "pagar" | "receber";

export const DUE_DATE_TEXTS = {
  label: "Vencimento",
  reading: "Calculando o vencimento…",
  unread: "Não foi possível ver o prazo padrão. Sem uma data aqui, o vencimento é calculado ao salvar.",
  retry: "Tentar de novo",
  past: "Essa data já passou: a conta nasce vencida. Confira.",
  standard: "Usar o padrão",
  change: "Mudar o prazo padrão",
  define: "Definir um prazo padrão",
};

export function spotDueSentence(date: string, word: TitleWord): string {
  return `A conta a ${word} vence em ${formatCalendarDate(date)}.`;
}

export function defaultDueSentence(term: DefaultTerm, word: TitleWord, fromToday = false): string {
  const days = term.business_days === 1 ? "1 dia útil" : `${formatCount(term.business_days)} dias úteis`;
  const start = fromToday ? "de hoje" : word === "pagar" ? "da compra" : "da venda";
  return `A conta a ${word} vence em ${formatCalendarDate(term.due_on)}: ${days} depois ${start}, o prazo padrão da companhia.`;
}

export function keptDueSentence(date: string, word: TitleWord): string {
  return `A conta a ${word} vence em ${formatCalendarDate(date)}, como já estava.`;
}

export function typedDueSentence(due: string, standard: string | null, word: TitleWord, kept = false): string {
  const sentence = spotDueSentence(due, word);
  if (standard === null) return sentence;
  return `${sentence} ${kept ? "Antes, vencia em" : "O padrão seria"} ${formatCalendarDate(standard)}.`;
}

function useDefaultDue(on: string | null) {
  return useQuery({
    queryKey: [...defaultDueKey, on] as const,
    queryFn: async ({ signal }) =>
      dataOf(await api.GET("/finance/default-due", { params: { query: { on: on ?? "" } }, signal })).data,
    enabled: on !== null,
    staleTime: 0,
  });
}

export type DueDate = {
  date: string | null;
  standard: string | null;
  kept: string | null;
  hasTerm: boolean;
  changed: boolean;
  failed: boolean;
  sentence: string | null;
  past: boolean;
  spoken: string;
  readAgain: () => void;
};

export function useDueDate({
  word,
  date,
  typed = null,
  pricedLater = false,
  kept = null,
}: {
  word: TitleWord;
  date: string | null;
  typed?: string | null;
  pricedLater?: boolean;
  kept?: string | null;
}): DueDate {
  const today = todayInBrasilia();
  const fromToday = pricedLater && date !== null && date < today;
  const read = useDefaultDue(kept !== null ? null : fromToday ? today : date);
  const term = (word === "pagar" ? read.data?.purchase : read.data?.sale) ?? null;
  const standard = (date === null ? null : kept) ?? (read.data ? (term?.due_on ?? date) : null);
  const failed = read.isError && standard === null;
  const changed = typed !== null && typed !== standard;
  const valid = typed !== null && date !== null && isCalendarDate(typed) && typed >= date;
  const due = changed ? (valid ? typed : null) : standard;
  const past = due !== null && due < today;
  let sentence: string | null = null;
  if (changed) sentence = due === null ? null : typedDueSentence(due, standard, word, kept !== null);
  else if (standard !== null) {
    if (kept !== null) sentence = keptDueSentence(standard, word);
    else sentence = term ? defaultDueSentence(term, word, fromToday) : spotDueSentence(standard, word);
  } else if (date !== null) sentence = failed ? DUE_DATE_TEXTS.unread : DUE_DATE_TEXTS.reading;
  return {
    date: due,
    standard,
    kept,
    hasTerm: term !== null,
    changed,
    failed,
    sentence,
    past,
    spoken: [sentence === DUE_DATE_TEXTS.reading ? null : sentence, past ? DUE_DATE_TEXTS.past : null]
      .filter(Boolean)
      .join(" "),
    readAgain: () => void read.refetch(),
  };
}
