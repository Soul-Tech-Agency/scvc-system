import type { Quote } from "../api/purchase-requests";

export type ComparedQuote = { quote: Quote; mark: "lowest" | "lowest_of_model" | null; more: number };

export function modelKey(quote: Pick<Quote, "model">): string {
  return (quote.model ?? "").trim().toLocaleLowerCase("pt-BR");
}

export function modelsOf(quotes: readonly Quote[]): { key: string; label: string }[] {
  const models = new Map<string, string>();
  for (const quote of quotes) {
    if (quote.model && !models.has(modelKey(quote))) models.set(modelKey(quote), quote.model);
  }
  return [...models].map(([key, label]) => ({ key, label }));
}

export function hasSeveralModels(quotes: readonly Quote[]): boolean {
  return new Set(quotes.map(modelKey)).size > 1;
}

export function compareQuotes(quotes: readonly Quote[], model: string | null): ComparedQuote[] {
  const shown = model === null ? quotes : quotes.filter((quote) => modelKey(quote) === model);
  const several = hasSeveralModels(shown);
  return [...shown]
    .sort((one, other) => one.total - other.total)
    .map((quote) => {
      const peers = shown.filter((other) => modelKey(other) === modelKey(quote));
      const more = quote.total - Math.min(...peers.map((other) => other.total));
      const lowest = several ? "lowest_of_model" : "lowest";
      return { quote, more, mark: peers.length > 1 && more === 0 ? lowest : null };
    });
}
